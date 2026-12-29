//! The screen hub (direct link research R12, data-model.md "Screen hub"): one screen or window
//! capture session per monitor path or window handle, shared by the recording and the live. The
//! session runs at the size and rate of the consumer that opened it; another consumer gets that
//! size as its source and scales in its own pipeline. It captures on the graphics card of that first
//! consumer's encoder, also when it opens again (compatibility FR-004, research R3). It closes when
//! its last consumer leaves.
//!
//! The hub also watches what every consumer needs to know: a window is checked every
//! [`WINDOW_POLL`] (minimized, restored, gone), and a screen whose session was lost is missing
//! until the screen list shows its path again; it then opens again, with the same size and taps,
//! and its first frame is the screen back. A window whose session was lost while the window
//! still exists (the graphics device was lost) is missing the same way and opens again every
//! [`SCREEN_POLL`] (hardening FR-006); a screen whose session failed before its first frame opens
//! again at once the backend's other way, once (compatibility FR-005).
//!
//! The core is generic over [`Backend`], so it is tested without GStreamer or Windows; the app's
//! backend opens [`capture::ScreenSession`]s. Linux portal casts are not shared (R12): they stay
//! outside the hub.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use super::sources::{LIVE_TAP_DEPTH, file_tap_depth};

/// How often a window is checked (contracts/platform.md `window_state`).
pub const WINDOW_POLL: Duration = Duration::from_millis(250);
/// How often the screen list is read while a screen is missing.
pub const SCREEN_POLL: Duration = Duration::from_secs(1);
/// A screen whose session gives nothing for this long did not start: the backend's other way, before
/// the consumer's own 5 s are over (compatibility FR-005).
pub const SILENT: Duration = Duration::from_secs(4);

/// Who holds a screen or window session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Consumer {
    Recording,
    Live,
}

impl Consumer {
    /// The consumer's name in the log.
    pub fn name(self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::Live => "live",
        }
    }
}

/// What identifies a session: a screen by its device path (its handle changes when it comes
/// back, recording FR-014), a window by its handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Monitor(String),
    Window(u64),
}

/// What a session captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A screen by its device path and its current `HMONITOR`.
    Monitor {
        path: String,
        handle: u64,
    },
    Window {
        handle: u64,
        title_bar: bool,
    },
}

impl Source {
    pub fn key(&self) -> Key {
        match self {
            Source::Monitor { path, .. } => Key::Monitor(path.clone()),
            Source::Window { handle, .. } => Key::Window(*handle),
        }
    }
}

/// A size and rate: what a session hands over, what it reported playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// A window's state as the hub last saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Minimized,
    Gone,
}

/// A tap's place: one per consumer for its pipeline, one for **View in preview** (FR-004,
/// recording FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Feed,
    View,
}

/// The depth of `consumer`'s feed tap on a session opened at `fps`: a file holds the frames of a
/// late burst, a live the next one. A screen may give up to twice the rate asked: Windows Graphics
/// Capture is asked for at most a picture every half frame, and the portal keeps its own rate
/// (reliability research R4).
pub fn feed_depth(consumer: Consumer, fps: u32) -> u32 {
    match consumer {
        Consumer::Recording => file_tap_depth(2.0 * f64::from(fps)),
        Consumer::Live => LIVE_TAP_DEPTH,
    }
}

/// A graphics card in the log.
fn card_name(card: Option<i64>) -> String {
    card.map_or("the default card".to_owned(), |luid| format!("card {luid:#x}"))
}

/// What opens, closes and taps sessions, and reads the system's windows and screens.
pub trait Backend {
    type Session;
    type Tap;
    /// What a tap does with its frames, kept to tap a reopened session.
    type OnBuffer: Clone;
    /// A new session number, unique among every session of the app.
    fn number(&mut self) -> u64;
    /// Opens `source` on the graphics card `card` (none: the default one) handing frames over at
    /// `size`; its events and frames carry `number`.
    fn open(&mut self, source: &Source, size: Size, card: Option<i64>, number: u64) -> Self::Session;
    fn close(&mut self, session: Self::Session);
    /// `depth` is a feed tap's ([`feed_depth`]); the view has its own.
    fn tap(&mut self, session: &Self::Session, depth: u32, on_buffer: Self::OnBuffer) -> Self::Tap;
    /// The buffers a tap's queue dropped.
    fn dropped(&self, tap: &Self::Tap) -> u64;
    /// The window's state; `None` once it is gone.
    fn window_state(&self, handle: u64) -> Option<platform::capture::WindowState>;
    /// The current handle of the screen at `path`, if the screen list shows it.
    fn monitor(&self, path: &str) -> Option<u64>;
    /// Whether `source`, opened the usual way or the other (`fallback`), gives about 60 frames a second
    /// at most, whatever is asked (compatibility FR-005a).
    fn capped(&self, source: &Source, fallback: bool) -> bool {
        let _ = (source, fallback);
        false
    }
    /// Whether [`Self::open_fallback`] has another way for `source`.
    fn has_fallback(&self, source: &Source) -> bool {
        let _ = source;
        false
    }
    /// Opens `source` another way after the usual way failed to start, on the card that way gives;
    /// `None` when there is no other way.
    fn open_fallback(&mut self, source: &Source, size: Size, number: u64) -> Option<Self::Session> {
        let _ = (source, size, number);
        None
    }
}

/// What a session reported so far, handed to a consumer that joins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The source's own size and rate (`ScreenEvent::Playing`).
    pub playing: Option<Size>,
    pub first_frame: bool,
    /// A window's state; always `Normal` for a screen.
    pub window: WindowState,
    /// A screen left and has not given a frame since.
    pub missing: bool,
    /// It gives about 60 frames a second at most ([`Backend::capped`]).
    pub capped: bool,
}

/// What [`Hub::acquire`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquired {
    /// A new session at the asked size, numbered `number`.
    Opened { number: u64 },
    /// The open session: its size (the consumer's source, research R12) and what it reported.
    Joined { number: u64, size: Size, seen: Seen },
}

impl Acquired {
    #[cfg(test)]
    pub fn number(&self) -> u64 {
        match self {
            Self::Opened { number } | Self::Joined { number, .. } => *number,
        }
    }
}

/// What happened to a session, for each of its consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Minimized,
    Restored,
    /// The window closed.
    Gone,
    /// The screen left (recording FR-013a); its session is closed until the screen is listed
    /// again.
    Missing,
    /// The screen's session opened again as `number`, with its taps.
    Reopened {
        number: u64,
    },
    /// The missing screen gave a frame again.
    Back,
}

/// A change and the consumers it reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub key: Key,
    pub consumers: Vec<Consumer>,
    pub what: What,
}

struct TapEntry<B: Backend> {
    consumer: Consumer,
    slot: Slot,
    on_buffer: B::OnBuffer,
    tap: Option<B::Tap>,
    /// Drops counted by the taps of sessions closed since (a reopen).
    before: u64,
}

struct Entry<B: Backend> {
    source: Source,
    size: Size,
    /// The graphics card it is captured on: the encoder's of the consumer that opened it.
    card: Option<i64>,
    number: u64,
    session: Option<B::Session>,
    consumers: BTreeSet<Consumer>,
    taps: Vec<TapEntry<B>>,
    seen: Seen,
    /// When the window is checked, or the screen list read while the screen is missing.
    poll_at: Instant,
    /// When a missing window opens again.
    retry_at: Instant,
    /// When a screen's first session that gave nothing goes the backend's other way.
    silent_at: Option<Instant>,
    /// Opened the backend's other way (the usual one failed to start).
    fallback: bool,
    /// A session of the entry gave a frame once: a later failure is not a start failure.
    framed: bool,
}

impl<B: Backend> Entry<B> {
    fn change(&self, what: What) -> Change {
        Change {
            key: self.source.key(),
            consumers: self.consumers.iter().copied().collect(),
            what,
        }
    }

    /// Closes the session after its taps, keeping their drops for the next one.
    fn close_session(&mut self, backend: &mut B) {
        for t in &mut self.taps {
            if let Some(tap) = t.tap.take() {
                t.before += backend.dropped(&tap);
            }
        }
        if let Some(session) = self.session.take() {
            backend.close(session);
        }
    }

    /// Opens the session again with a new number, its size and its taps, the way it was opened.
    fn reopen(&mut self, backend: &mut B) -> u64 {
        self.close_session(backend);
        let number = backend.number();
        let session = match self.fallback {
            true => backend
                .open_fallback(&self.source, self.size, number)
                .unwrap_or_else(|| backend.open(&self.source, self.size, self.card, number)),
            false => backend.open(&self.source, self.size, self.card, number),
        };
        self.install(backend, session, number);
        number
    }

    /// Makes `session`, numbered `number`, the entry's, with its taps.
    fn install(&mut self, backend: &mut B, session: B::Session, number: u64) {
        for t in &mut self.taps {
            let depth = feed_depth(t.consumer, self.size.fps);
            t.tap = Some(backend.tap(&session, depth, t.on_buffer.clone()));
        }
        self.session = Some(session);
        self.number = number;
        self.seen.playing = None;
        self.seen.first_frame = false;
    }

    /// Whether [`Hub::tick`] has something to do for it.
    fn polls(&self) -> bool {
        match self.source {
            Source::Window { .. } => self.seen.window != WindowState::Gone,
            Source::Monitor { .. } => self.seen.missing && self.session.is_none(),
        }
    }
}

pub struct Hub<B: Backend> {
    backend: B,
    open: HashMap<Key, Entry<B>>,
}

impl<B: Backend> Hub<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            open: HashMap::new(),
        }
    }

    /// Adds `consumer` to the source's session, opening one at `size` on `card` if it has none. A
    /// joining consumer gets the session's size (its source: nothing above it, research R12) and its
    /// card (its own pipeline copies when its encoder is on another); a window
    /// joined with another title bar choice is logged and the session's kept.
    pub fn acquire(
        &mut self,
        source: &Source,
        size: Size,
        card: Option<i64>,
        consumer: Consumer,
        now: Instant,
    ) -> Acquired {
        let key = source.key();
        if let Some(entry) = self.open.get_mut(&key) {
            if entry.source != *source && matches!(source, Source::Window { .. }) {
                log::warn!(
                    "screens: {consumer:?} asked {source:?}, open as {:?}: kept",
                    entry.source
                );
            }
            if entry.card != card {
                log::info!(
                    "screens: {consumer:?} encodes on {}, session {} stays on {}",
                    card_name(card),
                    entry.number,
                    card_name(entry.card)
                );
            }
            entry.consumers.insert(consumer);
            log::info!(
                "screens: {consumer:?} joined session {} of {key:?} at {}x{}@{}",
                entry.number,
                entry.size.width,
                entry.size.height,
                entry.size.fps
            );
            return Acquired::Joined {
                number: entry.number,
                size: entry.size,
                seen: entry.seen,
            };
        }
        let number = self.backend.number();
        let window = match source {
            Source::Window { handle, .. } => self.read_window(*handle),
            Source::Monitor { .. } => WindowState::Normal,
        };
        let session = self.backend.open(source, size, card, number);
        let capped = self.backend.capped(source, false);
        let silent_at =
            (matches!(source, Source::Monitor { .. }) && self.backend.has_fallback(source)).then_some(now + SILENT);
        log::info!(
            "screens: {consumer:?} opened {source:?} at {}x{}@{} on {} as session {number}",
            size.width,
            size.height,
            size.fps,
            card_name(card)
        );
        self.open.insert(
            key,
            Entry {
                source: source.clone(),
                size,
                card,
                number,
                session: Some(session),
                consumers: BTreeSet::from([consumer]),
                taps: Vec::new(),
                seen: Seen {
                    playing: None,
                    first_frame: false,
                    window,
                    missing: false,
                    capped,
                },
                poll_at: now + WINDOW_POLL,
                retry_at: now,
                silent_at,
                fallback: false,
                framed: false,
            },
        );
        Acquired::Opened { number }
    }

    fn read_window(&self, handle: u64) -> WindowState {
        match self.backend.window_state(handle) {
            None => WindowState::Gone,
            Some(platform::capture::WindowState::Minimized) => WindowState::Minimized,
            Some(platform::capture::WindowState::Normal) => WindowState::Normal,
        }
    }

    /// Removes `consumer` and its taps; the session closes when no consumer is left.
    pub fn release(&mut self, key: &Key, consumer: Consumer) {
        let Some(entry) = self.open.get_mut(key) else {
            return;
        };
        if !entry.consumers.remove(&consumer) {
            return;
        }
        entry.taps.retain(|t| t.consumer != consumer);
        if entry.consumers.is_empty() {
            self.close_entry(key);
            return;
        }
        log::info!(
            "screens: {consumer:?} left session {} of {key:?}, kept for {:?}",
            entry.number,
            entry.consumers
        );
    }

    fn close_entry(&mut self, key: &Key) {
        if let Some(mut entry) = self.open.remove(key) {
            // Taps go before their session.
            entry.taps.clear();
            if let Some(session) = entry.session.take() {
                self.backend.close(session);
            }
            log::info!("screens: session {} of {key:?} closed", entry.number);
        }
    }

    /// Closes every session (quit).
    pub fn close_all(&mut self) {
        let keys: Vec<Key> = self.open.keys().cloned().collect();
        for key in keys {
            self.close_entry(&key);
        }
    }

    /// Adds a tap for `consumer` in `slot` on the source's session, also on the sessions a
    /// reopen makes; `false` when the consumer does not hold it. A second tap in a slot replaces
    /// the first.
    pub fn tap(&mut self, key: &Key, consumer: Consumer, slot: Slot, on_buffer: B::OnBuffer) -> bool {
        let Some(entry) = self.open.get_mut(key).filter(|e| e.consumers.contains(&consumer)) else {
            return false;
        };
        entry.taps.retain(|t| (t.consumer, t.slot) != (consumer, slot));
        let depth = feed_depth(consumer, entry.size.fps);
        let tap = entry
            .session
            .as_ref()
            .map(|session| self.backend.tap(session, depth, on_buffer.clone()));
        entry.taps.push(TapEntry {
            consumer,
            slot,
            on_buffer,
            tap,
            before: 0,
        });
        true
    }

    /// Removes the consumer's tap in `slot` (**View in preview** ends).
    pub fn untap(&mut self, key: &Key, consumer: Consumer, slot: Slot) {
        if let Some(entry) = self.open.get_mut(key) {
            entry.taps.retain(|t| (t.consumer, t.slot) != (consumer, slot));
        }
    }

    /// The buffers the consumer's tap in `slot` dropped, across reopens.
    pub fn tap_dropped(&self, key: &Key, consumer: Consumer, slot: Slot) -> u64 {
        self.open
            .get(key)
            .and_then(|e| e.taps.iter().find(|t| (t.consumer, t.slot) == (consumer, slot)))
            .map_or(0, |t| {
                t.before + t.tap.as_ref().map_or(0, |tap| self.backend.dropped(tap))
            })
    }

    /// Whether `consumer` is the session's only consumer: only then may it [`resize`](Self::resize)
    /// it (another consumer's pipeline was planned at the session's size).
    pub fn alone(&self, key: &Key, consumer: Consumer) -> bool {
        self.open
            .get(key)
            .is_some_and(|e| e.consumers.len() == 1 && e.consumers.contains(&consumer))
    }

    /// Opens the session again at `size`, with its taps (its only consumer's source turned out to
    /// be another size when it played, see [`alone`](Self::alone)). Returns the new number.
    pub fn resize(&mut self, key: &Key, size: Size) -> Option<u64> {
        let entry = self.open.get_mut(key)?;
        log::info!(
            "screens: session {} of {key:?} opening again at {}x{}@{}",
            entry.number,
            size.width,
            size.height,
            size.fps
        );
        entry.size = size;
        Some(entry.reopen(&mut self.backend))
    }

    /// The session's number, if it is open.
    #[cfg(test)]
    pub fn number(&self, key: &Key) -> Option<u64> {
        self.open.get(key).map(|e| e.number)
    }

    /// The size the session hands over.
    #[cfg(test)]
    pub fn size(&self, key: &Key) -> Option<Size> {
        self.open.get(key).map(|e| e.size)
    }

    /// What the session reported so far.
    pub fn seen(&self, key: &Key) -> Option<Seen> {
        self.open.get(key).map(|e| e.seen)
    }

    /// Whether `consumer` holds the source.
    #[cfg(test)]
    pub fn holds(&self, key: &Key, consumer: Consumer) -> bool {
        self.open.get(key).is_some_and(|e| e.consumers.contains(&consumer))
    }

    /// The source whose session is numbered `number`.
    pub fn key_of(&self, number: u64) -> Option<&Key> {
        self.open.iter().find(|(_, e)| e.number == number).map(|(key, _)| key)
    }

    /// The session plays at the source's own `size` (`ScreenEvent::Playing`).
    pub fn playing(&mut self, number: u64, size: Size) -> Option<&Key> {
        let (key, entry) = self.open.iter_mut().find(|(_, e)| e.number == number)?;
        entry.seen.playing = Some(size);
        entry.silent_at = None;
        Some(key)
    }

    /// The session gives about 60 frames a second at most (`ScreenEvent::Limited`), also where the
    /// backend's ways usually do not (source fixes FR-009).
    pub fn limited(&mut self, number: u64) {
        if let Some(entry) = self.open.values_mut().find(|e| e.number == number) {
            entry.seen.capped = true;
        }
    }

    /// The session's first frame; a missing screen is back.
    pub fn first_frame(&mut self, number: u64) -> Option<Change> {
        let entry = self.open.values_mut().find(|e| e.number == number)?;
        entry.seen.first_frame = true;
        entry.silent_at = None;
        entry.framed = true;
        if !entry.seen.missing {
            return None;
        }
        entry.seen.missing = false;
        log::info!("screens: {:?} back", entry.source.key());
        Some(entry.change(What::Back))
    }

    /// The session failed (`ScreenEvent::Error`, or silence). A window that no longer
    /// exists is gone; one that still does (the graphics device was lost) is missing, its session
    /// closed and opened again every [`SCREEN_POLL`]. A source whose session failed before its
    /// first frame opens again the backend's other way, once; else a screen is missing, its session
    /// closed and the screen list read every [`SCREEN_POLL`]. A source already missing whose
    /// reopen failed (listed before it can be captured) tries again later, with no change.
    pub fn lost(&mut self, number: u64, now: Instant) -> Option<Change> {
        self.close_lost(number, true, now)
    }

    /// The session's pictures ended (`ScreenEvent::Lost`): as [`Hub::lost`], but a window's capture had
    /// started, so it opens again the same way (source fixes FR-010). A window that gave nothing yet is
    /// minimized or still, not failed.
    pub fn ended(&mut self, number: u64, now: Instant) -> Option<Change> {
        self.close_lost(number, false, now)
    }

    fn close_lost(&mut self, number: u64, failed: bool, now: Instant) -> Option<Change> {
        let (key, entry) = self.open.iter().find(|(_, e)| e.number == number)?;
        let key = key.clone();
        let exists = match entry.source {
            Source::Window { handle, .. } => self.backend.window_state(handle).is_some(),
            Source::Monitor { .. } => true,
        };
        let entry = self.open.get_mut(&key)?;
        if let Source::Window { .. } = entry.source
            && (entry.seen.window == WindowState::Gone || !exists)
        {
            if entry.seen.window == WindowState::Gone {
                return None;
            }
            entry.seen.window = WindowState::Gone;
            log::info!("screens: window {key:?} gone");
            return Some(entry.change(What::Gone));
        }
        entry.close_session(&mut self.backend);
        entry.silent_at = None;
        let started = !failed && matches!(entry.source, Source::Window { .. });
        if !entry.fallback && !entry.framed && !started && self.backend.has_fallback(&entry.source) {
            let failed = entry.number;
            let number = self.backend.number();
            if let Some(session) = self.backend.open_fallback(&entry.source, entry.size, number) {
                log::warn!("screens: {key:?} did not start as session {failed}; the other way as session {number}");
                entry.fallback = true;
                entry.seen.capped = self.backend.capped(&entry.source, true);
                entry.install(&mut self.backend, session, number);
                return Some(entry.change(What::Reopened { number }));
            }
        }
        entry.poll_at = now + SCREEN_POLL;
        entry.retry_at = now + SCREEN_POLL;
        if entry.seen.missing {
            log::info!("screens: {key:?} not ready yet; trying again");
            return None;
        }
        entry.seen.missing = true;
        log::warn!("screens: {key:?} missing");
        Some(entry.change(What::Missing))
    }

    /// The window checks and the missing screens' return, when due.
    pub fn tick(&mut self, now: Instant) -> Vec<Change> {
        let silent: Vec<u64> = self
            .open
            .values()
            .filter(|e| e.silent_at.is_some_and(|at| now >= at))
            .map(|e| e.number)
            .collect();
        let mut changes = Vec::new();
        for number in silent {
            log::warn!("screens: session {number} gave nothing in {SILENT:?}");
            changes.extend(self.lost(number, now));
        }
        let due: Vec<Key> = self
            .open
            .iter()
            .filter(|(_, e)| e.polls() && now >= e.poll_at)
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let window = match &key {
                Key::Window(handle) => Some(self.read_window(*handle)),
                Key::Monitor(_) => None,
            };
            let handle = match &key {
                Key::Monitor(path) => self.backend.monitor(path),
                Key::Window(_) => None,
            };
            let Some(entry) = self.open.get_mut(&key) else {
                continue;
            };
            match (&mut entry.source, window) {
                (Source::Window { .. }, Some(state)) => {
                    entry.poll_at = now + WINDOW_POLL;
                    if entry.seen.missing
                        && entry.session.is_none()
                        && state != WindowState::Gone
                        && now >= entry.retry_at
                    {
                        log::info!("screens: window {key:?} opening again");
                        entry.retry_at = now + SCREEN_POLL;
                        let number = entry.reopen(&mut self.backend);
                        changes.push(entry.change(What::Reopened { number }));
                    }
                    if state != entry.seen.window {
                        log::info!("screens: window {key:?} {state:?}");
                        entry.seen.window = state;
                        changes.push(entry.change(match state {
                            WindowState::Normal => What::Restored,
                            WindowState::Minimized => What::Minimized,
                            WindowState::Gone => What::Gone,
                        }));
                    }
                }
                (Source::Monitor { handle: current, .. }, _) => {
                    entry.poll_at = now + SCREEN_POLL;
                    if let Some(handle) = handle {
                        log::info!("screens: {key:?} listed again; opening it");
                        *current = handle;
                        let number = entry.reopen(&mut self.backend);
                        changes.push(entry.change(What::Reopened { number }));
                    }
                }
                (Source::Window { .. }, None) => {}
            }
        }
        changes
    }

    /// When [`Self::tick`] has something to do.
    pub fn wake(&self) -> Option<Instant> {
        let polls = self.open.values().filter(|e| e.polls()).map(|e| e.poll_at);
        polls.chain(self.open.values().filter_map(|e| e.silent_at)).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Open { source: Source, size: Size, number: u64 },
        Fallback { source: Source, size: Size, number: u64 },
        Close(u64),
        Tap(u64, u8),
        Untap(u64, u8),
    }

    #[derive(Default)]
    struct World {
        log: Vec<Call>,
        /// Each tap's depth, in the order of the log's.
        depths: Vec<u32>,
        numbers: u64,
        windows: HashMap<u64, platform::capture::WindowState>,
        monitors: HashMap<String, u64>,
        /// The backend has another way to open a source.
        fallback: bool,
        /// Windows 11 24H2 or later: no way is known as capped.
        full_rate: bool,
        /// The card each session was opened on, in the order of the log's.
        cards: Vec<Option<i64>>,
    }

    type Shared = Rc<RefCell<World>>;

    struct Fake(Shared);

    struct FakeTap {
        session: u64,
        tag: u8,
        world: Shared,
    }

    impl Drop for FakeTap {
        fn drop(&mut self) {
            self.world.borrow_mut().log.push(Call::Untap(self.session, self.tag));
        }
    }

    impl Backend for Fake {
        type Session = u64;
        type Tap = FakeTap;
        type OnBuffer = u8;

        fn number(&mut self) -> u64 {
            let mut world = self.0.borrow_mut();
            world.numbers += 1;
            world.numbers
        }
        fn open(&mut self, source: &Source, size: Size, card: Option<i64>, number: u64) -> u64 {
            self.0.borrow_mut().cards.push(card);
            self.0.borrow_mut().log.push(Call::Open {
                source: source.clone(),
                size,
                number,
            });
            number
        }
        fn close(&mut self, session: u64) {
            self.0.borrow_mut().log.push(Call::Close(session));
        }
        fn tap(&mut self, session: &u64, depth: u32, on_buffer: u8) -> FakeTap {
            self.0.borrow_mut().depths.push(depth);
            self.0.borrow_mut().log.push(Call::Tap(*session, on_buffer));
            FakeTap {
                session: *session,
                tag: on_buffer,
                world: Rc::clone(&self.0),
            }
        }
        fn dropped(&self, _tap: &FakeTap) -> u64 {
            2
        }
        fn window_state(&self, handle: u64) -> Option<platform::capture::WindowState> {
            self.0.borrow().windows.get(&handle).copied()
        }
        fn monitor(&self, path: &str) -> Option<u64> {
            self.0.borrow().monitors.get(path).copied()
        }
        /// As before Windows 11 24H2, unless `full_rate`.
        fn capped(&self, source: &Source, fallback: bool) -> bool {
            !self.0.borrow().full_rate && (fallback || matches!(source, Source::Window { .. }))
        }
        fn has_fallback(&self, _source: &Source) -> bool {
            self.0.borrow().fallback
        }
        fn open_fallback(&mut self, source: &Source, size: Size, number: u64) -> Option<u64> {
            self.0.borrow_mut().log.push(Call::Fallback {
                source: source.clone(),
                size,
                number,
            });
            Some(number)
        }
    }

    fn hub() -> (Hub<Fake>, Shared) {
        let world = Shared::default();
        (Hub::new(Fake(Rc::clone(&world))), world)
    }

    fn take(world: &Shared) -> Vec<Call> {
        std::mem::take(&mut world.borrow_mut().log)
    }

    const P1080: Size = Size {
        width: 1920,
        height: 1080,
        fps: 60,
    };
    const P720: Size = Size {
        width: 1280,
        height: 720,
        fps: 30,
    };

    fn screen(handle: u64) -> Source {
        Source::Monitor {
            path: "DISPLAY3".into(),
            handle,
        }
    }

    fn screen_key() -> Key {
        Key::Monitor("DISPLAY3".into())
    }

    fn window(title_bar: bool) -> Source {
        Source::Window { handle: 77, title_bar }
    }

    fn set_window(world: &Shared, state: Option<platform::capture::WindowState>) {
        let mut world = world.borrow_mut();
        match state {
            Some(state) => world.windows.insert(77, state),
            None => world.windows.remove(&77),
        };
    }

    use Consumer::{Live, Recording};
    use platform::capture::WindowState as Os;

    #[test]
    fn the_first_consumer_opens_at_its_size_and_the_last_closes() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        assert_eq!(
            hub.acquire(&screen(5), P1080, None, Recording, now),
            Acquired::Opened { number: 1 }
        );
        assert_eq!(
            take(&world),
            [Call::Open {
                source: screen(5),
                size: P1080,
                number: 1
            }]
        );
        // The live joins: the session's size is its source, not the one it asked.
        let got = hub.acquire(&screen(5), P720, None, Live, now);
        let Acquired::Joined { number: 1, size, seen } = got else {
            panic!("{got:?}");
        };
        assert_eq!(size, P1080);
        assert_eq!(seen.playing, None);
        assert!(take(&world).is_empty());
        hub.release(&screen_key(), Recording);
        assert!(take(&world).is_empty());
        assert!(hub.holds(&screen_key(), Live));
        assert!(!hub.holds(&screen_key(), Recording));
        hub.release(&screen_key(), Live);
        assert_eq!(take(&world), [Call::Close(1)]);
        assert_eq!(hub.number(&screen_key()), None);
        // Opened again later by the live alone: at the live's size, with a new number.
        assert_eq!(hub.acquire(&screen(5), P720, None, Live, now).number(), 2);
        assert_eq!(hub.size(&screen_key()), Some(P720));
    }

    #[test]
    fn each_consumer_has_its_own_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        assert!(!hub.tap(&screen_key(), Live, Slot::Feed, 2), "not held by the live");
        hub.acquire(&screen(5), P720, None, Live, now);
        take(&world);
        assert!(hub.tap(&screen_key(), Recording, Slot::Feed, 1));
        assert!(hub.tap(&screen_key(), Live, Slot::Feed, 2));
        assert!(hub.tap(&screen_key(), Live, Slot::View, 3));
        assert_eq!(take(&world), [Call::Tap(1, 1), Call::Tap(1, 2), Call::Tap(1, 3)]);
        assert_eq!(hub.tap_dropped(&screen_key(), Live, Slot::Feed), 2);
        // A second tap in a slot replaces the first, which goes first.
        hub.tap(&screen_key(), Live, Slot::View, 4);
        assert_eq!(take(&world), [Call::Untap(1, 3), Call::Tap(1, 4)]);
        hub.untap(&screen_key(), Live, Slot::View);
        assert_eq!(take(&world), [Call::Untap(1, 4)]);
        // The recording ends: its tap goes, the live's stays.
        hub.release(&screen_key(), Recording);
        assert_eq!(take(&world), [Call::Untap(1, 1)]);
        hub.close_all();
        assert_eq!(take(&world), [Call::Untap(1, 2), Call::Close(1)]);
    }

    #[test]
    fn a_joining_consumer_gets_what_the_session_reported() {
        let (mut hub, _world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        let own = Size {
            width: 2560,
            height: 1440,
            fps: 144,
        };
        assert_eq!(hub.playing(1, own), Some(&screen_key()));
        assert_eq!(hub.first_frame(1), None);
        assert_eq!(hub.playing(9, own), None);
        assert_eq!(hub.key_of(1), Some(&screen_key()));
        let got = hub.acquire(&screen(5), P720, None, Live, now);
        assert_eq!(
            got,
            Acquired::Joined {
                number: 1,
                size: P1080,
                seen: Seen {
                    playing: Some(own),
                    first_frame: true,
                    window: WindowState::Normal,
                    missing: false,
                    capped: false,
                }
            }
        );
    }

    #[test]
    fn a_window_keeps_the_first_consumers_title_bar() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(false), P1080, None, Recording, now);
        assert!(matches!(
            hub.acquire(&window(true), P720, None, Live, now),
            Acquired::Joined { number: 1, .. }
        ));
        assert_eq!(
            take(&world),
            [Call::Open {
                source: window(false),
                size: P1080,
                number: 1
            }]
        );
    }

    #[test]
    fn a_window_minimized_restored_and_closed_reaches_every_consumer() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Minimized));
        hub.acquire(&window(false), P1080, None, Recording, now);
        // Minimized at the start: the consumer knows from the start, no change.
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().window, WindowState::Minimized);
        let got = hub.acquire(&window(false), P1080, None, Live, now);
        assert!(matches!(got, Acquired::Joined { seen, .. } if seen.window == WindowState::Minimized));
        assert_eq!(hub.wake(), Some(now + WINDOW_POLL));
        // Not due yet.
        set_window(&world, Some(Os::Normal));
        assert!(hub.tick(now).is_empty());
        let both = vec![Recording, Live];
        let at = now + WINDOW_POLL;
        assert_eq!(
            hub.tick(at),
            [Change {
                key: Key::Window(77),
                consumers: both.clone(),
                what: What::Restored
            }]
        );
        assert_eq!(hub.wake(), Some(at + WINDOW_POLL));
        // Nothing new: no change.
        assert!(hub.tick(at + WINDOW_POLL).is_empty());
        set_window(&world, Some(Os::Minimized));
        let at = at + 2 * WINDOW_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Minimized);
        set_window(&world, None);
        let at = at + WINDOW_POLL;
        assert_eq!(
            hub.tick(at),
            [Change {
                key: Key::Window(77),
                consumers: both,
                what: What::Gone
            }]
        );
        // Gone once: no more checks, and the session's own end says nothing more.
        assert_eq!(hub.wake(), None);
        assert!(hub.tick(at + WINDOW_POLL).is_empty());
        assert_eq!(hub.lost(1, at), None);
        // The consumers leave: closed.
        take(&world);
        hub.release(&Key::Window(77), Recording);
        hub.release(&Key::Window(77), Live);
        assert_eq!(take(&world), [Call::Close(1)]);
    }

    #[test]
    fn a_window_whose_session_ends_is_gone() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P1080, None, Live, now);
        set_window(&world, None);
        let change = hub.lost(1, now).unwrap();
        assert_eq!((change.what, change.consumers), (What::Gone, vec![Live]));
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().window, WindowState::Gone);
        assert_eq!(hub.wake(), None);
    }

    #[test]
    fn a_window_whose_session_fails_while_it_exists_opens_again() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P1080, None, Recording, now);
        hub.tap(&Key::Window(77), Recording, Slot::Feed, 1);
        hub.first_frame(1);
        take(&world);
        // The graphics device was lost: missing, closed, the last frame held.
        let change = hub.lost(1, now).unwrap();
        assert_eq!((change.what, change.consumers), (What::Missing, vec![Recording]));
        assert_eq!(take(&world), [Call::Untap(1, 1), Call::Close(1)]);
        // The window check before the second: nothing yet.
        assert!(hub.tick(now + WINDOW_POLL).is_empty());
        // A second later: opened again with its tap.
        let at = now + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 2 });
        assert_eq!(
            take(&world),
            [
                Call::Open {
                    source: window(true),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
            ]
        );
        // That reopen fails too (the driver is not back): tried again a second later, no change.
        assert_eq!(hub.lost(2, at), None);
        assert!(
            hub.tick(at + WINDOW_POLL)
                .iter()
                .all(|c| c.what != What::Reopened { number: 3 })
        );
        assert_eq!(hub.tick(at + SCREEN_POLL)[0].what, What::Reopened { number: 3 });
        // Its first frame: back.
        let back = hub.first_frame(3).unwrap();
        assert_eq!(back.what, What::Back);
        // Closed meanwhile: gone, not reopened.
        hub.lost(3, at);
        set_window(&world, None);
        let changes = hub.tick(at + SCREEN_POLL * 3);
        assert_eq!(changes.iter().map(|c| c.what.clone()).collect::<Vec<_>>(), [What::Gone]);
    }

    #[test]
    fn a_missing_screen_reopens_by_path_with_its_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        hub.acquire(&screen(5), P720, None, Live, now);
        hub.tap(&screen_key(), Recording, Slot::Feed, 1);
        hub.tap(&screen_key(), Live, Slot::Feed, 2);
        hub.playing(1, P1080);
        hub.first_frame(1);
        // A screen is not polled while it is there.
        assert_eq!(hub.wake(), None);
        take(&world);

        let change = hub.lost(1, now).unwrap();
        assert_eq!(change.what, What::Missing);
        assert_eq!(change.consumers, [Recording, Live]);
        assert_eq!(take(&world), [Call::Untap(1, 1), Call::Untap(1, 2), Call::Close(1)]);
        assert!(hub.seen(&screen_key()).unwrap().missing);
        assert_eq!(hub.wake(), Some(now + SCREEN_POLL));

        // Not listed: read again a second later.
        let at = now + SCREEN_POLL;
        assert!(hub.tick(at).is_empty());
        assert_eq!(hub.wake(), Some(at + SCREEN_POLL));

        // Listed with a new handle: opened again at its size, with both taps.
        world.borrow_mut().monitors.insert("DISPLAY3".into(), 9);
        let at = at + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 2 });
        assert_eq!(
            take(&world),
            [
                Call::Open {
                    source: screen(9),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
                Call::Tap(2, 2),
            ]
        );
        assert_eq!(hub.wake(), None, "open again: no read until it gives a frame or fails");
        assert_eq!(hub.seen(&screen_key()).unwrap().playing, None);

        // Its first reopen fails (listed before it can be captured): tried again, no change.
        assert_eq!(hub.lost(2, at), None);
        assert_eq!(take(&world), [Call::Untap(2, 1), Call::Untap(2, 2), Call::Close(2)]);
        let at = at + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 3 });
        take(&world);

        // A late frame of an old session is not the screen's.
        assert_eq!(hub.first_frame(1), None);
        let back = hub.first_frame(3).unwrap();
        assert_eq!((back.what, back.consumers), (What::Back, vec![Recording, Live]));
        assert!(!hub.seen(&screen_key()).unwrap().missing);
        assert_eq!(hub.first_frame(3), None, "back once");
        // The drops of the closed taps are kept.
        assert_eq!(hub.tap_dropped(&screen_key(), Live, Slot::Feed), 6);
    }

    #[test]
    fn a_session_that_says_it_is_limited_is_capped_on_every_windows() {
        for full_rate in [false, true] {
            let (mut hub, world) = hub();
            world.borrow_mut().full_rate = full_rate;
            hub.acquire(&screen(5), P1080, None, Recording, Instant::now());
            assert!(!hub.seen(&screen_key()).unwrap().capped);
            hub.limited(1);
            assert!(hub.seen(&screen_key()).unwrap().capped, "full rate {full_rate}");
        }
    }

    #[test]
    fn a_screen_that_gives_nothing_opens_the_other_way() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        assert_eq!(hub.wake(), Some(now + SILENT));
        assert!(hub.tick(now + SILENT - Duration::from_millis(1)).is_empty());
        assert_eq!(hub.tick(now + SILENT)[0].what, What::Reopened { number: 2 });
        // Once: the other way's own silence is the consumer's to end.
        assert_eq!(hub.wake(), None);
        // One that plays, and a backend with one way only, wait for nothing.
        for (other_way, plays) in [(true, true), (false, false)] {
            let (mut hub, world) = self::hub();
            world.borrow_mut().fallback = other_way;
            hub.acquire(&screen(5), P1080, None, Recording, now);
            if plays {
                hub.playing(1, P1080);
            }
            assert_eq!(hub.wake(), None);
            assert!(hub.tick(now + SILENT).is_empty());
        }
    }

    #[test]
    fn a_screen_that_fails_to_start_opens_the_other_way_once() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        hub.tap(&screen_key(), Recording, Slot::Feed, 1);
        take(&world);
        // Failed before a frame: the other way at once, with the tap.
        let change = hub.lost(1, now).unwrap();
        assert_eq!(change.what, What::Reopened { number: 2 });
        assert_eq!(
            take(&world),
            [
                Call::Untap(1, 1),
                Call::Close(1),
                Call::Fallback {
                    source: screen(5),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
            ]
        );
        assert!(!hub.seen(&screen_key()).unwrap().missing);
        // It plays; later the screen leaves and comes back: opened the other way again.
        hub.first_frame(2);
        assert_eq!(hub.lost(2, now).unwrap().what, What::Missing);
        world.borrow_mut().monitors.insert("DISPLAY3".into(), 6);
        take(&world);
        assert_eq!(hub.tick(now + SCREEN_POLL)[0].what, What::Reopened { number: 3 });
        assert!(matches!(
            take(&world)[..],
            [Call::Fallback { number: 3, .. }, Call::Tap(3, 1)]
        ));
    }

    #[test]
    fn a_window_whose_capture_ends_before_a_picture_opens_the_same_way() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        set_window(&world, Some(Os::Minimized));
        let now = Instant::now();
        hub.acquire(&window(true), P1080, None, Recording, now);
        take(&world);
        // The graphics driver restarted.
        assert_eq!(hub.ended(1, now).unwrap().what, What::Missing);
        hub.tick(now + SCREEN_POLL);
        assert!(!take(&world).iter().any(|call| matches!(call, Call::Fallback { .. })));
    }

    #[test]
    fn a_window_whose_capture_does_not_start_opens_the_other_way_once() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        set_window(&world, Some(Os::Normal));
        let now = Instant::now();
        hub.acquire(&window(true), P1080, None, Recording, now);
        // Its silence is no failure: a still or minimized window gives nothing.
        assert!(
            hub.tick(now + SILENT)
                .iter()
                .all(|c| !matches!(c.what, What::Reopened { .. }))
        );
        take(&world);
        assert_eq!(hub.lost(1, now).unwrap().what, What::Reopened { number: 2 });
        assert!(matches!(
            take(&world)[..],
            [Call::Close(1), Call::Fallback { number: 2, .. }]
        ));
        assert_eq!(hub.lost(2, now).unwrap().what, What::Missing, "once");
        // One that played is only missing, and one that closed is gone.
        let (mut hub, world) = self::hub();
        world.borrow_mut().fallback = true;
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P1080, None, Recording, now);
        hub.first_frame(1);
        assert_eq!(hub.lost(1, now).unwrap().what, What::Missing);
        let (mut hub, world) = self::hub();
        world.borrow_mut().fallback = true;
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P1080, None, Recording, now);
        set_window(&world, None);
        assert_eq!(hub.lost(1, now).unwrap().what, What::Gone);
    }

    #[test]
    fn a_session_says_when_it_gives_about_60_at_most() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        set_window(&world, Some(Os::Normal));
        let now = Instant::now();
        let capped = |hub: &Hub<Fake>, key: &Key| hub.seen(key).unwrap().capped;
        hub.acquire(&window(true), P1080, None, Live, now);
        assert!(capped(&hub, &Key::Window(77)), "a window from the start");
        hub.acquire(&screen(5), P1080, None, Recording, now);
        assert!(!capped(&hub, &screen_key()));
        hub.lost(2, now);
        assert!(capped(&hub, &screen_key()), "a screen once opened the other way");
        // Kept when it opens again.
        hub.resize(&screen_key(), P720);
        assert!(capped(&hub, &screen_key()));
    }

    #[test]
    fn a_screen_that_fails_both_ways_is_missing() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        assert_eq!(hub.lost(1, now).unwrap().what, What::Reopened { number: 2 });
        take(&world);
        // The other way fails too: closed and missing, no third try at once.
        assert_eq!(hub.lost(2, now).unwrap().what, What::Missing);
        assert_eq!(take(&world), [Call::Close(2)]);
        assert_eq!(hub.wake(), Some(now + SCREEN_POLL));
        // A late error of the first session changes nothing.
        assert_eq!(hub.lost(1, now), None);
        // A second later, one try; its failure is no change and not a switch back.
        world.borrow_mut().monitors.insert("DISPLAY3".into(), 5);
        let at = now + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 3 });
        assert_eq!(hub.lost(3, at), None);
        assert!(matches!(
            take(&world)[..],
            [Call::Fallback { number: 3, .. }, Call::Close(3)]
        ));
    }

    #[test]
    fn a_screen_that_played_and_fails_is_missing_not_the_other_way() {
        let (mut hub, world) = hub();
        world.borrow_mut().fallback = true;
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, None, Recording, now);
        hub.first_frame(1);
        assert_eq!(hub.lost(1, now).unwrap().what, What::Missing);
        assert!(!take(&world).iter().any(|c| matches!(c, Call::Fallback { .. })));
    }

    #[test]
    fn a_feed_tap_is_as_deep_as_its_consumer_needs_at_the_sessions_rate() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        let depths = |world: &Shared| std::mem::take(&mut world.borrow_mut().depths);
        // The recording joins the live's session, at the live's rate whatever it asked.
        hub.acquire(&screen(5), P720, None, Live, now);
        hub.acquire(&screen(5), P1080, None, Recording, now);
        hub.tap(&screen_key(), Live, Slot::Feed, 1);
        hub.tap(&screen_key(), Recording, Slot::Feed, 2);
        assert_eq!(depths(&world), [2, 6]);
        // Opened again at another rate, each tap follows it.
        hub.resize(&screen_key(), P1080);
        assert_eq!(depths(&world), [2, 12]);
    }

    #[test]
    fn a_session_keeps_the_card_of_its_first_consumer() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        let cards = |world: &Shared| std::mem::take(&mut world.borrow_mut().cards);
        hub.acquire(&screen(5), P1080, Some(7), Recording, now);
        assert_eq!(cards(&world), [Some(7)]);
        // The live's encoder is on another card: no second session, also after the first leaves.
        let joined = hub.acquire(&screen(5), P720, Some(8), Live, now);
        assert!(matches!(joined, Acquired::Joined { number: 1, .. }));
        hub.release(&screen_key(), Recording);
        assert_eq!(cards(&world), []);
        // Opened again at another size, or once the screen is back.
        hub.resize(&screen_key(), P720);
        assert_eq!(cards(&world), [Some(7)]);
        hub.first_frame(2);
        hub.lost(2, now);
        world.borrow_mut().monitors.insert("DISPLAY3".into(), 6);
        hub.tick(now + SCREEN_POLL);
        assert_eq!(cards(&world), [Some(7)]);
        // Closed and opened anew: the new consumer's.
        hub.release(&screen_key(), Live);
        hub.acquire(&screen(6), P720, Some(8), Live, now);
        assert_eq!(cards(&world), [Some(8)]);
    }

    #[test]
    fn resizing_reopens_with_the_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P720, None, Recording, now);
        hub.tap(&Key::Window(77), Recording, Slot::Feed, 1);
        hub.playing(1, P1080);
        take(&world);
        assert_eq!(hub.resize(&Key::Window(77), P1080), Some(2));
        assert_eq!(
            take(&world),
            [
                Call::Untap(1, 1),
                Call::Close(1),
                Call::Open {
                    source: window(true),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
            ]
        );
        assert_eq!(hub.size(&Key::Window(77)), Some(P1080));
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().playing, None);
        assert_eq!(hub.resize(&screen_key(), P1080), None);
    }

    #[test]
    fn only_a_sessions_only_consumer_is_alone() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        assert!(!hub.alone(&Key::Window(77), Live), "not open");
        hub.acquire(&window(true), P720, None, Live, now);
        assert!(hub.alone(&Key::Window(77), Live));
        assert!(!hub.alone(&Key::Window(77), Recording));
        hub.acquire(&window(true), P720, None, Recording, now);
        assert!(!hub.alone(&Key::Window(77), Live));
        assert!(!hub.alone(&Key::Window(77), Recording));
        hub.release(&Key::Window(77), Live);
        assert!(hub.alone(&Key::Window(77), Recording));
    }

    #[test]
    fn screens_and_windows_are_independent() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&screen(5), P1080, None, Recording, now);
        hub.acquire(&window(false), P720, None, Live, now);
        assert_eq!(hub.number(&screen_key()), Some(1));
        assert_eq!(hub.number(&Key::Window(77)), Some(2));
        take(&world);
        hub.release(&Key::Window(77), Recording);
        assert!(take(&world).is_empty(), "the recording does not hold the window");
        hub.release(&Key::Window(77), Live);
        assert_eq!(take(&world), [Call::Close(2)]);
        assert!(hub.holds(&screen_key(), Recording));
        // A lost window does not touch the screen.
        assert_eq!(hub.lost(2, now), None);
    }
}
