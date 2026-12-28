//! The source hub (recording data-model.md "Source hub", research R1): one open capture session
//! per device, shared by its consumers (the preview, the recording, the live: direct link FR-008,
//! research R12). A session closes when its last consumer leaves; while the recording or the live
//! holds a device the preview released, the session keeps running without presenting. A session that lost its device is opened again, with the
//! same mode, range and taps, when the device monitor lists the device again (FR-013a), or when a
//! try finds it still lost (reliability FR-007): whoever asks, one opening at a time.
//!
//! The core is generic over [`Backend`], so it is tested without GStreamer; the app's backend
//! opens [`capture::Session`]s.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use capture::{ColorChoice, Device, Matrix, Mode, PixelFormat, Range, RangeChoice, SessionEvent};

/// Who holds a device's session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Consumer {
    Preview,
    Recording,
    Live,
}

/// What opens, closes and taps sessions.
pub trait Backend {
    type Session;
    type Tap;
    /// A tap's buffer callback, kept to tap a reopened session again.
    type OnBuffer: Clone;
    /// Opens `device`; the session's frames and events carry `number`.
    fn open(&mut self, device: &Device, mode: &Mode, range: RangeChoice, number: u64) -> Self::Session;
    fn close(&mut self, session: Self::Session);
    fn set_presenting(&mut self, session: &Self::Session, presenting: bool);
    fn set_range(&mut self, session: &Self::Session, range: RangeChoice);
    fn tap(&mut self, session: &Self::Session, depth: u32, on_buffer: Self::OnBuffer) -> Self::Tap;
    /// The buffers a tap's queue dropped.
    fn dropped(&self, tap: &Self::Tap) -> u64;
}

/// What a session reported so far, handed to a consumer that joins it while it plays.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub playing: Option<(PixelFormat, Matrix)>,
    pub range: Option<Range>,
    pub first_frame: bool,
}

/// What [`Hub::acquire`] did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Acquired {
    /// A new session, numbered `number`.
    Opened { number: u64 },
    /// The device's open session, with what it reported so far.
    Joined { number: u64, seen: Seen },
}

impl Acquired {
    pub fn number(&self) -> u64 {
        match self {
            Self::Opened { number } | Self::Joined { number, .. } => *number,
        }
    }
}

struct TapEntry<B: Backend> {
    consumer: Consumer,
    depth: u32,
    on_buffer: B::OnBuffer,
    tap: Option<B::Tap>,
    /// Drops counted by the taps of sessions closed since (a reopen).
    before: u64,
}

struct Entry<B: Backend> {
    /// The device as last listed, to open it again.
    device: Device,
    mode: Mode,
    range: RangeChoice,
    number: u64,
    session: Option<B::Session>,
    consumers: BTreeSet<Consumer>,
    taps: Vec<TapEntry<B>>,
    /// The session reported an error: it is opened again when the device is listed again, or by
    /// a try ([`Hub::reopen_lost`]).
    lost: bool,
    /// The error was No signal: [`Hub::retry_signal`] opens it again (hardening FR-002).
    signal: bool,
    seen: Seen,
    /// **View in preview** shows it (recording FR-015): it presents without the preview.
    viewed: bool,
}

impl<B: Backend> Entry<B> {
    /// The session hands frames over: the preview holds it or it is viewed.
    fn presenting(&self) -> bool {
        self.viewed || self.consumers.contains(&Consumer::Preview)
    }
}

/// The app's session numbers, shared by the source hub, the screen hub (direct link T045) and
/// the sessions outside them, so no two sessions share one. The test video is 0.
#[derive(Debug, Clone, Default)]
pub struct Numbers(Arc<AtomicU64>);

impl Numbers {
    pub fn next(&self) -> u64 {
        self.0.fetch_add(1, Ordering::Relaxed) + 1
    }
}

pub struct Hub<B: Backend> {
    backend: B,
    open: HashMap<String, Entry<B>>,
    numbers: Numbers,
}

impl<B: Backend> Hub<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            open: HashMap::new(),
            numbers: Numbers::default(),
        }
    }

    /// A new session number, also for sessions outside the hubs (the portal's screen sessions,
    /// recording T040).
    pub fn next_number(&mut self) -> u64 {
        self.numbers.next()
    }

    /// The counter [`Self::next_number`] reads, shared with the screen hub's backend.
    pub fn numbers(&self) -> Numbers {
        self.numbers.clone()
    }

    /// Adds `consumer` to the device's session, opening one if the device has none. Mode and
    /// range are the same for every consumer (FR-024 locks them); a different one asked for an
    /// open session is logged and the session's are kept.
    pub fn acquire(&mut self, device: &Device, mode: &Mode, range: RangeChoice, consumer: Consumer) -> Acquired {
        if let Some(entry) = self.open.get_mut(&device.id).filter(|e| e.lost) {
            // A dead session is not joined: it opens again with this consumer.
            entry.consumers.insert(consumer);
            if let Some(number) = self.reopen(&device.id, device) {
                log::info!("sources: {consumer:?} reopened {} as {number}", device.id);
                return Acquired::Opened { number };
            }
        }
        if let Some(entry) = self.open.get_mut(&device.id) {
            if entry.mode != *mode || entry.range != range {
                log::warn!(
                    "sources: {consumer:?} asked {} for {} {range:?}, open in {} {:?}: kept",
                    device.id,
                    mode.text(),
                    entry.mode.text(),
                    entry.range
                );
            }
            let before = entry.presenting();
            let added = entry.consumers.insert(consumer);
            if added
                && !before
                && entry.presenting()
                && let Some(session) = &entry.session
            {
                self.backend.set_presenting(session, true);
            }
            log::info!("sources: {consumer:?} joined session {} of {}", entry.number, device.id);
            return Acquired::Joined {
                number: entry.number,
                seen: entry.seen,
            };
        }
        let number = self.next_number();
        let session = self.backend.open(device, mode, range, number);
        if consumer != Consumer::Preview {
            self.backend.set_presenting(&session, false);
        }
        self.open.insert(
            device.id.clone(),
            Entry {
                device: device.clone(),
                mode: mode.clone(),
                range,
                number,
                session: Some(session),
                consumers: BTreeSet::from([consumer]),
                taps: Vec::new(),
                lost: false,
                signal: false,
                seen: Seen::default(),
                viewed: false,
            },
        );
        Acquired::Opened { number }
    }

    /// Removes `consumer` and its taps; the session closes when no consumer is left, and stops
    /// presenting when the preview leaves a session the recording keeps.
    pub fn release(&mut self, device: &str, consumer: Consumer) {
        let Some(entry) = self.open.get_mut(device) else {
            return;
        };
        if !entry.consumers.remove(&consumer) {
            return;
        }
        entry.taps.retain(|t| t.consumer != consumer);
        if entry.consumers.is_empty() {
            self.close_entry(device);
            return;
        }
        if consumer == Consumer::Preview
            && !entry.presenting()
            && let Some(session) = &entry.session
        {
            self.backend.set_presenting(session, false);
        }
        log::info!(
            "sources: {consumer:?} left session {} of {device}, kept for {:?}",
            entry.number,
            entry.consumers
        );
    }

    fn close_entry(&mut self, device: &str) {
        if let Some(mut entry) = self.open.remove(device) {
            // Taps go before their session.
            entry.taps.clear();
            if let Some(session) = entry.session.take() {
                self.backend.close(session);
            }
        }
    }

    /// Closes every session (quit).
    pub fn close_all(&mut self) {
        let devices: Vec<String> = self.open.keys().cloned().collect();
        for device in devices {
            self.close_entry(&device);
        }
    }

    /// Adds a tap for `consumer` on the device's session (research R1); `false` when the
    /// consumer does not hold the device. One tap per consumer: a second replaces the first.
    /// Its queue is as deep as the consumer needs at the session's rate, also after a reopen.
    pub fn tap(&mut self, device: &str, consumer: Consumer, on_buffer: B::OnBuffer) -> bool {
        let Some(entry) = self.open.get_mut(device).filter(|e| e.consumers.contains(&consumer)) else {
            return false;
        };
        entry.taps.retain(|t| t.consumer != consumer);
        let depth = match consumer {
            Consumer::Recording => file_tap_depth(entry.mode.fps_f64()),
            Consumer::Preview | Consumer::Live => LIVE_TAP_DEPTH,
        };
        let tap = entry
            .session
            .as_ref()
            .map(|session| self.backend.tap(session, depth, on_buffer.clone()));
        entry.taps.push(TapEntry {
            consumer,
            depth,
            on_buffer,
            tap,
            before: 0,
        });
        true
    }

    /// The buffers the consumer's tap dropped, across reopens.
    pub fn tap_dropped(&self, device: &str, consumer: Consumer) -> u64 {
        self.open
            .get(device)
            .and_then(|e| e.taps.iter().find(|t| t.consumer == consumer))
            .map_or(0, |t| {
                t.before + t.tap.as_ref().map_or(0, |tap| self.backend.dropped(tap))
            })
    }

    /// Whether **View in preview** shows the device's session (recording FR-015): viewed, it
    /// hands frames over without the preview, also after a reopen; the mark goes with the
    /// session.
    pub fn set_viewed(&mut self, device: &str, viewed: bool) {
        let Some(entry) = self.open.get_mut(device) else {
            return;
        };
        if entry.viewed == viewed {
            return;
        }
        let before = entry.presenting();
        entry.viewed = viewed;
        if entry.presenting() != before
            && let Some(session) = &entry.session
        {
            self.backend.set_presenting(session, !before);
        }
        log::info!("sources: session {} of {device} viewed {viewed}", entry.number);
    }

    /// Changes the color range of the device's session (FR-010), kept for a reopen.
    pub fn set_range(&mut self, device: &str, range: RangeChoice) {
        if let Some(entry) = self.open.get_mut(device) {
            entry.range = range;
            if let Some(session) = &entry.session {
                self.backend.set_range(session, range);
            }
        }
    }

    /// The device's session number, if it is open.
    pub fn number(&self, device: &str) -> Option<u64> {
        self.open.get(device).map(|e| e.number)
    }

    /// The mode and range the device's open session runs in: a consumer joining asks for them.
    pub fn opened_in(&self, device: &str) -> Option<(Mode, RangeChoice)> {
        self.open.get(device).map(|e| (e.mode.clone(), e.range))
    }

    /// Whether `consumer` holds the device.
    pub fn holds(&self, device: &str, consumer: Consumer) -> bool {
        self.open.get(device).is_some_and(|e| e.consumers.contains(&consumer))
    }

    /// Whether `consumer` is the device's only consumer: only then may it open the device in
    /// another mode (direct link FR-006).
    pub fn alone(&self, device: &str, consumer: Consumer) -> bool {
        self.open
            .get(device)
            .is_some_and(|e| e.consumers.len() == 1 && e.consumers.contains(&consumer))
    }

    /// Removes the consumer's tap; it keeps the device.
    pub fn untap(&mut self, device: &str, consumer: Consumer) {
        if let Some(entry) = self.open.get_mut(device) {
            entry.taps.retain(|t| t.consumer != consumer);
        }
    }

    /// The device's session while it plays: its mode, what it plays and the range in use; none
    /// before its `Playing` and range, or once it reported an error.
    pub fn playing(&self, device: &str) -> Option<(&Mode, (PixelFormat, Matrix), Range)> {
        let entry = self.open.get(device).filter(|e| !e.lost)?;
        Some((&entry.mode, entry.seen.playing?, entry.seen.range?))
    }

    /// A session event: what it reported is kept for consumers that join later, and an error
    /// marks the session lost. Returns the device whose session it is, `None` for a session
    /// not open any more.
    pub fn event(&mut self, number: u64, event: &SessionEvent) -> Option<&str> {
        let (device, entry) = self.open.iter_mut().find(|(_, e)| e.number == number)?;
        match event {
            SessionEvent::Playing { format, matrix } => entry.seen.playing = Some((*format, *matrix)),
            SessionEvent::FirstFrame => entry.seen.first_frame = true,
            SessionEvent::Range(range) => entry.seen.range = Some(*range),
            SessionEvent::Matrix(matrix) => {
                if let Some((_, playing)) = &mut entry.seen.playing {
                    *playing = *matrix;
                }
            }
            SessionEvent::Error(failure) => {
                entry.lost = true;
                entry.signal = failure.error == capture::DeviceError::NoSignal;
            }
        }
        Some(device)
    }

    /// After every consumer saw a session's error: a session still lost to No signal (no
    /// preview opened it again) opens again with its taps (hardening FR-002, research R2); each
    /// attempt lasts the session's first-frame wait. Returns the new number.
    pub fn retry_signal(&mut self, device: &str) -> Option<u64> {
        let entry = self.open.get(device).filter(|e| e.lost && e.signal)?;
        let listed = entry.device.clone();
        log::info!("sources: no signal from {device}; opening it again");
        self.reopen(device, &listed)
    }

    /// Whether the device has a session that reported an error and was not opened again since.
    pub fn is_lost(&self, device: &str) -> bool {
        self.open.get(device).is_some_and(|e| e.lost)
    }

    /// One try of a lost device, after the preview had its turn: opens it again with its taps only
    /// if it is still lost (reliability FR-007). One lost to No signal is left to
    /// [`Self::retry_signal`]. Returns the new number.
    pub fn reopen_lost(&mut self, device: &str) -> Option<u64> {
        let entry = self.open.get(device).filter(|e| e.lost && !e.signal)?;
        let listed = entry.device.clone();
        self.reopen(device, &listed)
    }

    /// The device monitor listed `device`: a session that lost it opens again, with a new
    /// number, the same mode and range, its taps and its presenting state (FR-013a). Returns the
    /// new number.
    pub fn added(&mut self, device: &Device) -> Option<u64> {
        if !self.is_lost(&device.id) {
            return None;
        }
        self.reopen(&device.id, device)
    }

    /// Opens the entry of `id` again as `device`: a new number, the same mode and range, its
    /// taps and its presenting state (FR-013a).
    fn reopen(&mut self, id: &str, device: &Device) -> Option<u64> {
        let number = self.next_number();
        let entry = self.open.get_mut(id)?;
        for t in &mut entry.taps {
            if let Some(tap) = t.tap.take() {
                t.before += self.backend.dropped(&tap);
            }
        }
        if let Some(session) = entry.session.take() {
            self.backend.close(session);
        }
        let session = self.backend.open(device, &entry.mode, entry.range, number);
        if !entry.presenting() {
            self.backend.set_presenting(&session, false);
        }
        for t in &mut entry.taps {
            t.tap = Some(self.backend.tap(&session, t.depth, t.on_buffer.clone()));
        }
        log::info!(
            "sources: {id} session {} reopened as {number} for {:?}",
            entry.number,
            entry.consumers
        );
        entry.device = device.clone();
        entry.session = Some(session);
        entry.number = number;
        entry.lost = false;
        entry.signal = false;
        entry.seen = Seen::default();
        Some(number)
    }
}

/// A live's tap queue, on a device or a screen: a frame waiting while the next comes; older ones
/// are dropped (recording research R1).
pub const LIVE_TAP_DEPTH: u32 = 2;

/// The deepest tap queue, whatever the rate: each frame waiting keeps its memory.
const MAX_TAP_DEPTH: u32 = 32;

/// A file recording's tap queue on a source giving `fps` frames a second: as many frames as come
/// within the time a late one is waited for, so a burst after a stall is not lost here
/// (reliability FR-008, research R4).
pub fn file_tap_depth(fps: f64) -> u32 {
    let frames = fps * record::feeder::FILE_TOLERANCE.as_millis() as f64 / 1000.0;
    (frames.ceil() as u32).clamp(LIVE_TAP_DEPTH, MAX_TAP_DEPTH)
}

/// A tap's buffer callback in the app:the buffer and its capture time (research R1, R2).
pub type OnBuffer = Arc<dyn Fn(gst::Buffer, Instant) + Send + Sync>;

/// The app's backend: [`capture::Session`]s whose frames go to `on_frame` and whose events go to
/// `on_event` with their number.
pub struct Sessions {
    pub context: Box<dyn Fn() -> capture::ErrorContext>,
    pub on_frame: Arc<dyn Fn(capture::Frame) + Send + Sync>,
    pub on_event: Arc<dyn Fn(u64, SessionEvent) + Send + Sync>,
}

/// The color choice of a device with no standard chosen: the setting reaches the sessions with
/// its control (compatibility T030).
fn range_only(range: RangeChoice) -> ColorChoice {
    ColorChoice {
        range,
        ..ColorChoice::default()
    }
}

impl Backend for Sessions {
    type Session = capture::Session;
    type Tap = capture::Tap;
    type OnBuffer = OnBuffer;

    fn open(&mut self, device: &Device, mode: &Mode, range: RangeChoice, number: u64) -> capture::Session {
        let on_frame = Arc::clone(&self.on_frame);
        let on_event = Arc::clone(&self.on_event);
        capture::Session::open(
            device,
            mode,
            range_only(range),
            number,
            (self.context)(),
            move |frame| on_frame(frame),
            move |event| on_event(number, event),
        )
    }

    fn close(&mut self, session: capture::Session) {
        session.close();
    }

    fn set_presenting(&mut self, session: &capture::Session, presenting: bool) {
        session.set_presenting(presenting);
    }

    fn set_range(&mut self, session: &capture::Session, range: RangeChoice) {
        session.set_color(range_only(range));
    }

    fn tap(&mut self, session: &capture::Session, depth: u32, on_buffer: OnBuffer) -> capture::Tap {
        session.tap(depth, move |buffer, captured| on_buffer(buffer, captured))
    }

    fn dropped(&self, tap: &capture::Tap) -> u64 {
        tap.dropped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Open {
            device: String,
            number: u64,
            range: RangeChoice,
        },
        Close(u64),
        Presenting(u64, bool),
        Range(u64, RangeChoice),
        Tap(u64, u32, u8),
        Untap(u64, u8),
    }

    type Log = Rc<RefCell<Vec<Call>>>;

    struct Fake {
        log: Log,
    }

    struct FakeTap {
        session: u64,
        tag: u8,
        dropped: u64,
        log: Log,
    }

    impl Drop for FakeTap {
        fn drop(&mut self) {
            self.log.borrow_mut().push(Call::Untap(self.session, self.tag));
        }
    }

    impl Backend for Fake {
        type Session = u64;
        type Tap = FakeTap;
        type OnBuffer = u8;

        fn open(&mut self, device: &Device, _mode: &Mode, range: RangeChoice, number: u64) -> u64 {
            self.log.borrow_mut().push(Call::Open {
                device: device.id.clone(),
                number,
                range,
            });
            number
        }
        fn close(&mut self, session: u64) {
            self.log.borrow_mut().push(Call::Close(session));
        }
        fn set_presenting(&mut self, session: &u64, presenting: bool) {
            self.log.borrow_mut().push(Call::Presenting(*session, presenting));
        }
        fn set_range(&mut self, session: &u64, range: RangeChoice) {
            self.log.borrow_mut().push(Call::Range(*session, range));
        }
        fn tap(&mut self, session: &u64, depth: u32, on_buffer: u8) -> FakeTap {
            self.log.borrow_mut().push(Call::Tap(*session, depth, on_buffer));
            FakeTap {
                session: *session,
                tag: on_buffer,
                dropped: 3,
                log: Rc::clone(&self.log),
            }
        }
        fn dropped(&self, tap: &FakeTap) -> u64 {
            tap.dropped
        }
    }

    fn hub() -> (Hub<Fake>, Log) {
        let log = Log::default();
        (Hub::new(Fake { log: Rc::clone(&log) }), log)
    }

    fn take(log: &Log) -> Vec<Call> {
        std::mem::take(&mut *log.borrow_mut())
    }

    fn mode() -> Mode {
        Mode {
            width: 1920,
            height: 1080,
            fps: (60, 1),
            format: capture::mode::Format::Nv12,
            manual_only: false,
        }
    }

    fn card() -> Device {
        Device::described("card", "ezcap Live GAMER ULTRA", vec![mode()])
    }

    use Consumer::{Live, Preview, Recording};

    #[test]
    fn the_preview_alone_opens_and_closes_as_before() {
        let (mut hub, log) = hub();
        let got = hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        assert_eq!(got, Acquired::Opened { number: 1 });
        assert_eq!(
            take(&log),
            [Call::Open {
                device: "card".into(),
                number: 1,
                range: RangeChoice::Auto
            }]
        );
        hub.release("card", Preview);
        assert_eq!(take(&log), [Call::Close(1)]);
        assert_eq!(hub.number("card"), None);
        // A new open gets a new number.
        assert_eq!(hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview).number(), 2);
    }

    #[test]
    fn the_recording_keeps_the_session_the_preview_leaves() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        let got = hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        assert!(matches!(got, Acquired::Joined { number: 1, .. }));
        take(&log);
        hub.release("card", Preview);
        assert_eq!(take(&log), [Call::Presenting(1, false)]);
        assert!(hub.holds("card", Recording));
        // The preview comes back to the running session.
        let got = hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        assert!(matches!(got, Acquired::Joined { number: 1, .. }));
        assert_eq!(take(&log), [Call::Presenting(1, true)]);
        hub.release("card", Recording);
        assert!(take(&log).is_empty());
        hub.release("card", Preview);
        assert_eq!(take(&log), [Call::Close(1)]);
    }

    #[test]
    fn a_session_opened_for_the_recording_does_not_present() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Full, Recording);
        assert_eq!(
            take(&log),
            [
                Call::Open {
                    device: "card".into(),
                    number: 1,
                    range: RangeChoice::Full
                },
                Call::Presenting(1, false)
            ]
        );
        hub.release("card", Recording);
        assert_eq!(take(&log), [Call::Close(1)]);
    }

    #[test]
    fn a_viewed_recording_session_presents_until_the_view_ends() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        take(&log);
        hub.set_viewed("card", true);
        assert_eq!(take(&log), [Call::Presenting(1, true)]);
        hub.set_viewed("card", true);
        assert!(take(&log).is_empty());
        // Reopened when the device comes back: still viewed, so it presents.
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::Gone, true)),
        );
        assert_eq!(hub.added(&card()), Some(2));
        assert!(!take(&log).contains(&Call::Presenting(2, false)));
        // The preview joining and leaving leaves it presenting while viewed.
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        hub.release("card", Preview);
        assert!(take(&log).is_empty());
        hub.set_viewed("card", false);
        assert_eq!(take(&log), [Call::Presenting(2, false)]);
        // An unknown device is left alone.
        hub.set_viewed("other", true);
        assert!(take(&log).is_empty());
    }

    #[test]
    fn playing_needs_the_format_and_the_range_and_ends_with_an_error() {
        let (mut hub, _log) = hub();
        let number = hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording).number();
        assert!(hub.playing("card").is_none());
        let playing = SessionEvent::Playing {
            format: PixelFormat::Nv12,
            matrix: Matrix::Bt709,
        };
        hub.event(number, &playing);
        assert!(hub.playing("card").is_none());
        hub.event(number, &SessionEvent::Range(Range::Full));
        let (mode, format, range) = hub.playing("card").unwrap();
        assert_eq!(
            (mode.height, format, range),
            (1080, (PixelFormat::Nv12, Matrix::Bt709), Range::Full)
        );
        hub.event(
            number,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::Gone, true)),
        );
        assert!(hub.playing("card").is_none());
        // Reopened, it plays again once it reports.
        let number = hub.added(&card()).unwrap();
        assert!(hub.playing("card").is_none());
        hub.event(number, &playing);
        hub.event(number, &SessionEvent::Range(Range::Limited));
        assert_eq!(hub.playing("card").unwrap().2, Range::Limited);
    }

    #[test]
    fn a_changed_matrix_is_what_a_joining_consumer_sees() {
        let (mut hub, _log) = hub();
        let number = hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview).number();
        hub.event(
            number,
            &SessionEvent::Playing {
                format: PixelFormat::Nv12,
                matrix: Matrix::Bt709,
            },
        );
        hub.event(number, &SessionEvent::Matrix(Matrix::Bt601));
        let Acquired::Joined { seen, .. } = hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording) else {
            panic!("the open session is joined");
        };
        assert_eq!(seen.playing, Some((PixelFormat::Nv12, Matrix::Bt601)));
    }

    #[test]
    fn a_joining_consumer_gets_what_the_session_reported() {
        let (mut hub, _log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        let playing = SessionEvent::Playing {
            format: PixelFormat::Nv12,
            matrix: Matrix::Bt709,
        };
        assert_eq!(hub.event(1, &playing), Some("card"));
        hub.event(1, &SessionEvent::Range(Range::Limited));
        hub.event(1, &SessionEvent::FirstFrame);
        assert_eq!(hub.event(7, &SessionEvent::FirstFrame), None);
        let got = hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        assert_eq!(
            got,
            Acquired::Joined {
                number: 1,
                seen: Seen {
                    playing: Some((PixelFormat::Nv12, Matrix::Bt709)),
                    range: Some(Range::Limited),
                    first_frame: true,
                }
            }
        );
    }

    #[test]
    fn releasing_removes_the_consumers_tap_and_closing_drops_taps_first() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        assert!(!hub.tap("card", Recording, 9), "not held by the recording");
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        assert!(hub.tap("card", Recording, 9));
        assert_eq!(hub.tap_dropped("card", Recording), 3);
        take(&log);
        hub.release("card", Recording);
        assert_eq!(take(&log), [Call::Untap(1, 9)]);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.tap("card", Recording, 9);
        take(&log);
        hub.close_all();
        assert_eq!(take(&log), [Call::Untap(1, 9), Call::Close(1)]);
    }

    #[test]
    fn a_lost_session_reopens_with_its_mode_range_and_taps() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.tap("card", Recording, 9);
        hub.set_range("card", RangeChoice::Limited);
        assert_eq!(hub.opened_in("card"), Some((mode(), RangeChoice::Limited)));
        assert_eq!(hub.opened_in("other"), None);
        hub.event(1, &SessionEvent::FirstFrame);
        // Not lost: nothing to do.
        assert_eq!(hub.added(&card()), None);
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::Gone, true)),
        );
        // The preview closes on its error.
        hub.release("card", Preview);
        take(&log);
        assert_eq!(hub.added(&card()), Some(2));
        assert_eq!(
            take(&log),
            [
                Call::Untap(1, 9),
                Call::Close(1),
                Call::Open {
                    device: "card".into(),
                    number: 2,
                    range: RangeChoice::Limited
                },
                Call::Presenting(2, false),
                Call::Tap(2, 6, 9),
            ]
        );
        // The drops of the closed tap are kept.
        assert_eq!(hub.tap_dropped("card", Recording), 6);
        // What the old session reported is forgotten; its late events are not the device's.
        assert_eq!(hub.event(1, &SessionEvent::FirstFrame), None);
        assert!(matches!(
            hub.acquire(&card(), &mode(), RangeChoice::Limited, Preview),
            Acquired::Joined { number: 2, seen } if seen == Seen::default()
        ));
        assert_eq!(hub.added(&card()), None);
    }

    #[test]
    fn a_session_lost_to_no_signal_reopens_for_the_recording() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.tap("card", Recording, 9);
        hub.event(1, &SessionEvent::FirstFrame);
        // Another error waits for the device to be listed again.
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::Failed("x".into()), true)),
        );
        take(&log);
        assert_eq!(hub.retry_signal("card"), None);
        assert!(take(&log).is_empty());
        // No signal opens again at once, with the tap.
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::NoSignal, true)),
        );
        assert_eq!(hub.retry_signal("card"), Some(2));
        assert_eq!(
            take(&log),
            [
                Call::Untap(1, 9),
                Call::Close(1),
                Call::Open {
                    device: "card".into(),
                    number: 2,
                    range: RangeChoice::Auto
                },
                Call::Presenting(2, false),
                Call::Tap(2, 6, 9),
            ]
        );
        // Not lost any more: nothing to retry; its own No signal retries again.
        assert_eq!(hub.retry_signal("card"), None);
        hub.event(
            2,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::NoSignal, true)),
        );
        assert_eq!(hub.retry_signal("card"), Some(3));
        assert_eq!(hub.retry_signal("other"), None);
    }

    #[test]
    fn the_preview_reopens_a_lost_session_instead_of_joining_it() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.event(1, &SessionEvent::FirstFrame);
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::NoSignal, true)),
        );
        hub.release("card", Preview);
        take(&log);
        // The preview opens it again: a new session that presents.
        assert_eq!(
            hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview),
            Acquired::Opened { number: 2 }
        );
        assert_eq!(
            take(&log),
            [
                Call::Close(1),
                Call::Open {
                    device: "card".into(),
                    number: 2,
                    range: RangeChoice::Auto
                },
            ]
        );
        // The app's retry after the error then has nothing to do.
        assert_eq!(hub.retry_signal("card"), None);
    }

    fn failed(hub: &mut Hub<Fake>, number: u64, error: capture::DeviceError) {
        hub.event(number, &SessionEvent::Error(capture::Failure::now(error, true)));
    }

    #[test]
    fn a_try_reopens_a_device_still_lost_with_all_its_taps() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Live);
        hub.tap("card", Recording, 1);
        hub.tap("card", Live, 2);
        assert!(!hub.is_lost("card"));
        assert_eq!(hub.reopen_lost("card"), None);
        failed(&mut hub, 1, capture::DeviceError::Failed("x".into()));
        assert!(hub.is_lost("card"));
        take(&log);
        assert_eq!(hub.reopen_lost("card"), Some(2));
        assert!(!hub.is_lost("card"));
        assert_eq!(
            take(&log),
            [
                Call::Untap(1, 1),
                Call::Untap(1, 2),
                Call::Close(1),
                Call::Open {
                    device: "card".into(),
                    number: 2,
                    range: RangeChoice::Auto
                },
                Call::Presenting(2, false),
                Call::Tap(2, 6, 1),
                Call::Tap(2, 2, 2),
            ]
        );
        // It is opening: a second try does nothing.
        assert_eq!(hub.reopen_lost("card"), None);
        assert!(take(&log).is_empty());
        assert_eq!(hub.reopen_lost("other"), None);
        assert!(!hub.is_lost("other"));
    }

    #[test]
    fn a_try_does_nothing_after_the_preview_reopened_the_device() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.tap("card", Recording, 9);
        failed(&mut hub, 1, capture::DeviceError::Failed("x".into()));
        hub.release("card", Preview);
        assert_eq!(
            hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview),
            Acquired::Opened { number: 2 }
        );
        assert!(take(&log).contains(&Call::Tap(2, 6, 9)));
        assert_eq!(hub.reopen_lost("card"), None);
        assert!(take(&log).is_empty());
    }

    #[test]
    fn a_try_leaves_a_device_lost_to_no_signal_to_its_own_retry() {
        let (mut hub, _log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        failed(&mut hub, 1, capture::DeviceError::NoSignal);
        assert!(hub.is_lost("card"));
        assert_eq!(hub.reopen_lost("card"), None);
        assert_eq!(hub.retry_signal("card"), Some(2));
    }

    // Reconnection rule 7 (reliability FR-007): whatever the order of the events, a device has at
    // most one session open, and it feeds every tap.
    #[test]
    fn no_sequence_of_events_opens_a_device_twice_at_once() {
        // A fixed xorshift: the same sequences on every run.
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut pick = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) % n
        };
        let mut tries = 0;
        for _ in 0..500 {
            let (mut hub, log) = hub();
            let mut sessions: Vec<u64> = Vec::new();
            let mut taps: Vec<(u64, u8)> = Vec::new();
            let mut steps = Vec::new();
            for _ in 0..40 {
                let consumer = [Preview, Recording, Live][pick(3) as usize];
                let was_lost = hub.is_lost("card");
                let step = pick(10);
                steps.push((step, consumer));
                match step {
                    0 | 1 => {
                        hub.acquire(&card(), &mode(), RangeChoice::Auto, consumer);
                    }
                    2 => hub.release("card", consumer),
                    3 => {
                        hub.tap("card", consumer, consumer as u8);
                    }
                    4..=6 => {
                        // The current session's error, or a late one of the session before.
                        let number = hub.number("card").unwrap_or(1).saturating_sub(pick(4) / 3);
                        let error = match pick(3) {
                            0 => capture::DeviceError::NoSignal,
                            1 => capture::DeviceError::Gone,
                            _ => capture::DeviceError::Failed("x".into()),
                        };
                        failed(&mut hub, number, error);
                    }
                    7 => {
                        hub.added(&card());
                    }
                    8 => {
                        hub.retry_signal("card");
                    }
                    _ => {
                        // One try: the preview first when it waits, then the hub.
                        if was_lost && consumer == Preview {
                            hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
                        }
                        tries += u32::from(hub.reopen_lost("card").is_some());
                    }
                }
                let mut opened = 0;
                for call in take(&log) {
                    match call {
                        Call::Open { number, .. } => {
                            opened += 1;
                            sessions.push(number);
                        }
                        Call::Close(number) => sessions.retain(|s| *s != number),
                        Call::Tap(number, _, tag) => taps.push((number, tag)),
                        Call::Untap(number, tag) => {
                            let at = taps.iter().position(|t| *t == (number, tag)).unwrap();
                            taps.remove(at);
                        }
                        Call::Presenting(..) | Call::Range(..) => {}
                    }
                    assert!(sessions.len() <= 1, "two sessions open: {steps:?}");
                }
                assert!(opened <= 1, "opened twice in one step: {steps:?}");
                assert_eq!(sessions.first().copied(), hub.number("card"), "{steps:?}");
                assert!(taps.iter().all(|t| Some(t.0) == hub.number("card")), "{steps:?}");
                let kept = hub.open.get("card").map_or(0, |e| e.taps.len());
                assert_eq!(taps.len(), kept, "a tap was left out: {steps:?}");
            }
        }
        assert!(tries > 100, "the sequences reach the tries: {tries}");
    }

    #[test]
    fn a_file_tap_holds_a_tenth_of_a_second_of_frames() {
        for (fps, depth) in [(60.0, 6), (60_000.0 / 1001.0, 6), (30.0, 3), (25.0, 3), (144.0, 15)] {
            assert_eq!(file_tap_depth(fps), depth, "{fps}");
        }
        assert_eq!(file_tap_depth(5.0), 2, "never below the live's");
        assert_eq!(file_tap_depth(0.0), 2, "an unknown rate");
        assert_eq!(file_tap_depth(1000.0), 32, "never more memory than this");
    }

    #[test]
    fn the_preview_the_recording_and_the_live_share_one_session_with_two_taps() {
        let (mut hub, log) = hub();
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Preview);
        // The live joins in the preview's mode; another one asked is kept as it is.
        let other = Mode { fps: (30, 1), ..mode() };
        assert!(matches!(
            hub.acquire(&card(), &other, RangeChoice::Full, Live),
            Acquired::Joined { number: 1, .. }
        ));
        assert!(matches!(
            hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording),
            Acquired::Joined { number: 1, .. }
        ));
        take(&log);
        assert!(hub.tap("card", Recording, 1));
        assert!(hub.tap("card", Live, 2));
        assert_eq!(take(&log), [Call::Tap(1, 6, 1), Call::Tap(1, 2, 2)]);
        assert_eq!(hub.tap_dropped("card", Live), 3);

        // Lost and back: both taps on the new session, not presenting without the preview.
        hub.event(
            1,
            &SessionEvent::Error(capture::Failure::now(capture::DeviceError::Gone, true)),
        );
        hub.release("card", Preview);
        take(&log);
        assert_eq!(hub.added(&card()), Some(2));
        let calls = take(&log);
        assert!(calls.contains(&Call::Presenting(2, false)));
        assert!(calls.ends_with(&[Call::Tap(2, 6, 1), Call::Tap(2, 2, 2)]));

        // The recording ends: the live keeps the session and its own tap.
        hub.release("card", Recording);
        assert_eq!(take(&log), [Call::Untap(2, 1)]);
        assert!(hub.holds("card", Live));
        hub.release("card", Live);
        assert_eq!(take(&log), [Call::Untap(2, 2), Call::Close(2)]);
    }

    #[test]
    fn the_live_alone_is_known_and_its_tap_goes_without_the_device() {
        let (mut hub, _log) = hub();
        assert!(!hub.alone("card", Consumer::Live));
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Consumer::Live);
        assert!(hub.alone("card", Consumer::Live));
        assert!(hub.tap("card", Consumer::Live, 1));
        hub.untap("card", Consumer::Live);
        assert!(hub.holds("card", Consumer::Live));
        assert_eq!(hub.tap_dropped("card", Consumer::Live), 0);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Consumer::Preview);
        assert!(!hub.alone("card", Consumer::Live));
        hub.release("card", Consumer::Live);
        assert!(!hub.alone("card", Consumer::Live));
        assert!(hub.alone("card", Consumer::Preview));
    }

    #[test]
    fn a_session_opened_for_the_live_does_not_present() {
        let (mut hub, log) = hub();
        assert_eq!(
            hub.acquire(&card(), &mode(), RangeChoice::Limited, Live),
            Acquired::Opened { number: 1 }
        );
        assert_eq!(
            take(&log),
            [
                Call::Open {
                    device: "card".into(),
                    number: 1,
                    range: RangeChoice::Limited
                },
                Call::Presenting(1, false)
            ]
        );
        // The preview joins and leaves: the live keeps it, presenting only meanwhile.
        hub.acquire(&card(), &mode(), RangeChoice::Limited, Preview);
        hub.release("card", Preview);
        assert_eq!(take(&log), [Call::Presenting(1, true), Call::Presenting(1, false)]);
        hub.release("card", Live);
        assert_eq!(take(&log), [Call::Close(1)]);
    }

    #[test]
    fn other_devices_are_independent() {
        let (mut hub, log) = hub();
        let webcam = Device::described("webcam", "HD Pro Webcam C920", vec![mode()]);
        hub.acquire(&card(), &mode(), RangeChoice::Auto, Recording);
        hub.acquire(&webcam, &webcam.modes[0], RangeChoice::Auto, Preview);
        assert_eq!(hub.number("card"), Some(1));
        assert_eq!(hub.number("webcam"), Some(2));
        take(&log);
        hub.release("webcam", Preview);
        hub.release("card", Preview);
        assert_eq!(take(&log), [Call::Close(2)]);
        assert!(hub.holds("card", Recording));
    }
}
