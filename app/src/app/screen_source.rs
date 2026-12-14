//! The screen and window source (recording T040): the source-attach hook for a screen or window
//! (Windows, research R7) and the portal's cast (Linux, research R9). The source is held from
//! Start until the recording stops, as a session scaled with borders into the plan's fixed size
//! (FR-012); a tap of depth 2 feeds the recorder's video feeder once it exists.
//!
//! A screen or window session belongs to the screen hub (`crate::screens`, direct link T045,
//! research R12), shared with the live; the recording is its `Recording` consumer. The hub polls
//! the window and the missing screen and tells the recording what changed. A portal cast is the
//! recording's own (R12: casts are not shared).
//!
//! Start waits for the source: the portal's answer (Linux), the session's `Playing` (at most
//! [`OPEN_WAIT`]), then its first frame (at most [`FRAME_WAIT`]: a static window may give none
//! for seconds, research R7), so the file does not begin with seconds of nothing. The plan's size
//! is the source's own: the session opens at the listed size and, when `Playing` reports another
//! (a window with its title bar, a portal window, which the portal gives no size for), opens again
//! at that size once; not for a minimized window, whose capture is only its minimized caption: it
//! keeps its restored size and, with no frame at Start, the recording begins with a black frame
//! the feeder repeats until the window is restored (FR-013). A session the live opened first is
//! joined at its size (research R12).
//!
//! While recording: a minimized window makes the feeder repeat the last frame (FR-013); a closed
//! one is "Window closed"; a screen that leaves is the source missing (FR-013a), opened again by
//! the hub when the screen list shows its path again, its first frame the source back; the
//! portal's stop ends the recording ("Sharing stopped").

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capture::{ScreenEvent, ScreenSession, ScreenSource, Tap};
use platform::screencast::{Cast, CastEvent, CastKind, ScreenCast};
use record::pipeline::{InputMemory, VideoInput};
use winit::event_loop::EventLoopProxy;

use super::device_source::{Prepared, TAP_DEPTH};
use super::record_portal::OpenCast;
use super::screen_sessions::{OnBuffer, ScreenSessions};
use super::view::{Shows, ViewSink, Viewed};
use super::{App, UserEvent};
use crate::recording::{self, Event, Refusal, ShownName, VideoChoice};
use crate::screens::{self, Acquired, Change, Consumer, Slot, What, WindowState};

/// How long Start waits for the session to play.
const OPEN_WAIT: Duration = Duration::from_secs(5);
/// How long Start waits for the first frame once the session plays.
const FRAME_WAIT: Duration = Duration::from_secs(1);
/// The size a portal stream opens at when the portal gives none; `Playing` gives the real one.
const PORTAL_SIZE: (u32, u32) = (1920, 1080);

/// A value handed once through a cloneable event (a portal cast owns its descriptor).
pub struct Handed<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Handed<T> {
    fn clone(&self) -> Self {
        Handed(Arc::clone(&self.0))
    }
}

impl<T> Handed<T> {
    pub fn new(value: T) -> Self {
        Handed(Arc::new(Mutex::new(Some(value))))
    }

    /// The value, the first time.
    pub fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Handed<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).fmt(f)
    }
}

/// The app's screen hub.
pub type ScreenHub = screens::Hub<ScreenSessions>;

/// What the held source captures.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// A screen or window, through the screen hub.
    Screen(screens::Source),
    Portal,
}

impl Target {
    fn same(&self, other: &Target) -> bool {
        match (self, other) {
            // A screen by its path (FR-014), whatever its current handle.
            (Target::Screen(a @ screens::Source::Monitor { .. }), Target::Screen(b)) => a.key() == b.key(),
            _ => self == other,
        }
    }

    /// The hub's key of a screen or window.
    fn key(&self) -> Option<screens::Key> {
        match self {
            Target::Screen(source) => Some(source.key()),
            Target::Portal => None,
        }
    }
}

/// Where Start is with the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Linux: the portal's answer (at once with a valid token; the picker waits for the user).
    Casting,
    /// The session opens; Start gives up at the instant.
    Opening(Instant),
    /// The session plays; Start goes on without a frame at the instant.
    Framing(Instant),
    /// Start can plan; then the recording runs.
    Ready,
}

/// The portal's open session and its taps.
struct Open {
    tap: Tap,
    /// **View in preview**'s tap while it shows the source (FR-015, research R17).
    view: Option<Tap>,
    session: ScreenSession,
    /// The tap saw a frame.
    framed: Arc<AtomicBool>,
}

impl Open {
    fn close(self) {
        drop(self.view);
        drop(self.tap);
        self.session.close();
    }
}

/// The screen, window or portal cast the recording holds.
pub struct HeldScreen {
    target: Target,
    /// Its shown name, for **View in preview**'s toolbar and states (FR-015).
    name: ShownName,
    /// The portal's: where **View in preview** sends its frames while on: every session opened
    /// meanwhile gets the view's tap. A screen or window's view tap is the hub's.
    view: Option<ViewSink>,
    stage: Stage,
    /// The source's own size and rate, rounded to even (`recording::screen_video`).
    width: u32,
    height: u32,
    fps: u32,
    memory: InputMemory,
    /// The Resolution and FPS choices at Start (FR-023): the session's output and the plan are
    /// the source's own narrowed by them (`recording::narrowed`).
    choices: (Option<u32>, Option<u32>),
    /// The session already opened again at the size `Playing` gave.
    resized: bool,
    /// The portal's open session.
    open: Option<Open>,
    /// The open session's number: its events and frames carry it.
    number: u64,
    /// Where the tap pushes: the recorder's video, once attached.
    sink: Arc<Mutex<Option<VideoInput>>>,
    /// Linux: the portal's stream (its descriptor stays open as long as the session) and the
    /// portal session, closed after the screen session.
    stream: Option<Cast>,
    cast: Option<ScreenCast>,
    /// The portal session's number: events of an older one are left out.
    cast_serial: u64,
    /// The portal closed the session (its `Closed`): nothing to hand back to the panel.
    cast_ended: bool,
    /// Precise timers while a screen records (research R7, Pacing).
    _timers: platform::TimerGuard,
}

impl HeldScreen {
    fn new(
        target: Target,
        name: ShownName,
        (width, height, fps): (u32, u32, u32),
        memory: InputMemory,
        choices: (Option<u32>, Option<u32>),
    ) -> HeldScreen {
        let video = recording::screen_video(width, height, fps, memory);
        HeldScreen {
            target,
            name,
            view: None,
            stage: Stage::Casting,
            width: video.width,
            height: video.height,
            fps: video.fps,
            memory,
            choices,
            resized: false,
            open: None,
            number: 0,
            sink: Arc::new(Mutex::new(None)),
            stream: None,
            cast: None,
            cast_serial: 0,
            cast_ended: false,
            _timers: platform::precise_timers(),
        }
    }

    /// What the session hands over and the plan records.
    fn video(&self) -> recording::SourceVideo {
        let own = recording::screen_video(self.width, self.height, self.fps, self.memory);
        recording::narrowed(own, self.choices.0, self.choices.1)
    }

    /// [`Self::video`] as the hub's size.
    fn size(&self) -> screens::Size {
        let out = self.video();
        screens::Size {
            width: out.width,
            height: out.height,
            fps: out.fps,
        }
    }

    /// What the recording's feed tap does: push into the recorder's video once attached.
    fn on_buffer(&self) -> crate::sources::OnBuffer {
        let sink = Arc::clone(&self.sink);
        Arc::new(move |buffer, captured| {
            let video = sink.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(video) = video {
                video.push(buffer, captured);
            }
        })
    }

    /// Opens the portal's session (closing the one open) at the held size and rate, numbered
    /// `number`.
    fn open_portal(&mut self, number: u64, proxy: &EventLoopProxy<UserEvent>) {
        if let Some(open) = self.open.take() {
            open.close();
        }
        let Some(stream) = self.stream.as_ref() else {
            return;
        };
        let source = ScreenSource::Portal {
            fd: stream.raw_fd(),
            node: stream.node,
        };
        self.number = number;
        let events = proxy.clone();
        let out = self.video();
        let session = ScreenSession::open(source, out.width, out.height, out.fps, number, move |event| {
            let _ = events.send_event(UserEvent::Screen { number, event });
        });
        let framed = Arc::new(AtomicBool::new(false));
        let tap = {
            let (framed, on_buffer, proxy) = (Arc::clone(&framed), self.on_buffer(), proxy.clone());
            session.tap(TAP_DEPTH, move |buffer, captured| {
                if !framed.swap(true, Ordering::SeqCst) {
                    let _ = proxy.send_event(UserEvent::ScreenFrame { number });
                }
                on_buffer(buffer, captured);
            })
        };
        let view = self.view.clone().map(|sink| session.view(move |frame| sink(frame)));
        self.open = Some(Open {
            tap,
            view,
            session,
            framed,
        });
    }

    /// Starts or stops **View in preview**'s tap on the portal's open session and the ones
    /// opened later.
    fn set_view(&mut self, sink: Option<ViewSink>) {
        self.view = sink;
        if let Some(open) = &mut self.open {
            open.view = self
                .view
                .clone()
                .map(|sink| open.session.view(move |frame| sink(frame)));
        }
    }

    /// Reads the portal's stream `cast`: the size it gives (a window's comes from its stream:
    /// `Playing` resizes once), and the session opened on it.
    fn stream_from(&mut self, cast: Cast, number: u64, proxy: &EventLoopProxy<UserEvent>) {
        self.name = recording::cast_name(cast.kind, &cast.name);
        if cast.width > 0 && cast.height > 0 {
            let video = recording::screen_video(cast.width, cast.height, self.fps, self.memory);
            (self.width, self.height) = (video.width, video.height);
        }
        if cast.kind == CastKind::Window {
            self.resized = false;
        }
        self.stream = Some(cast);
        self.open_portal(number, proxy);
        self.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
    }

    /// Closes the portal's session; a portal session still alive is returned (the panel may
    /// keep it), else closed after the stream's descriptor. A screen or window leaves the hub
    /// before this.
    fn close(mut self) -> Option<OpenCast> {
        *self.sink.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(open) = self.open.take() {
            open.close();
        }
        let (stream, cast) = (self.stream.take(), self.cast.take());
        match (stream, cast) {
            (Some(stream), Some(cast)) if !self.cast_ended => Some(OpenCast {
                serial: self.cast_serial,
                cast,
                stream,
            }),
            (stream, cast) => {
                // The stream's descriptor after the session that reads it, then the portal session.
                drop(stream);
                if let Some(mut cast) = cast {
                    cast.close();
                }
                None
            }
        }
    }
}

impl App {
    /// The source-attach hook's video for a screen, window or portal cast: held for the
    /// recording; `Ready` once it gives frames (or plays without one for [`FRAME_WAIT`]),
    /// `Waiting` until then. `screens` is the list just read.
    pub(super) fn prepare_screen(&mut self, choice: VideoChoice, screens: &[platform::capture::Screen]) -> Prepared {
        let settings = self.store.get();
        let (target, name, size, memory) = match &choice {
            VideoChoice::Device => return Prepared::None,
            VideoChoice::Screen(screen) => (
                Target::Screen(screens::Source::Monitor {
                    path: screen.path.clone(),
                    handle: screen.handle,
                }),
                screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|index| recording::screen_names(screens).into_iter().nth(index))
                    .unwrap_or(ShownName::Screen),
                (screen.width, screen.height, screen.refresh_hz),
                InputMemory::D3d12,
            ),
            VideoChoice::Window(window) => (
                Target::Screen(screens::Source::Window {
                    handle: window.handle,
                    title_bar: settings.recording.title_bar,
                }),
                recording::window_name(window),
                (window.width, window.height, recording::window_fps(window, screens)),
                InputMemory::D3d12,
            ),
            VideoChoice::Portal => (
                Target::Portal,
                ShownName::Screen,
                (PORTAL_SIZE.0, PORTAL_SIZE.1, 0),
                InputMemory::System,
            ),
        };
        if let Some(held) = &self.recordings.screen {
            if held.target.same(&target) {
                return match held.stage {
                    Stage::Ready => Prepared::Ready(held.video()),
                    _ => Prepared::Waiting,
                };
            }
            self.release_screen();
        }
        let choices = (settings.recording.resolution, settings.recording.fps);
        let mut held = HeldScreen::new(target, name, size, memory, choices);
        let out = held.video();
        log::info!(
            "recording: opening {:?} ({}x{}@{}) at {}x{}@{}",
            held.target,
            held.width,
            held.height,
            held.fps,
            out.width,
            out.height,
            out.fps
        );
        let source = match &held.target {
            Target::Screen(source) => source.clone(),
            Target::Portal => {
                // The Screen or window tab's stream, when it shows the card: no second session.
                if let Some(open) = self.take_panel_cast() {
                    let OpenCast { serial, cast, stream } = open;
                    held.cast_serial = serial;
                    held.cast = Some(cast);
                    held.stream_from(stream, self.sources.next_number(), &self.proxy);
                    self.recordings.screen = Some(held);
                    return Prepared::Waiting;
                }
                let token = settings.recording.portal_token.clone();
                if token.is_empty() {
                    // The picker is the tab's: the panel shows it instead of starting (FR-035).
                    log::info!("recording: no portal token; showing the Screen or window tab");
                    self.show_cast_tab();
                    return Prepared::Waiting;
                }
                held.cast_serial = self.sources.next_number();
                let (serial, proxy) = (held.cast_serial, self.proxy.clone());
                held.cast = Some(ScreenCast::start(Some(token), move |event| {
                    let _ = proxy.send_event(UserEvent::Cast {
                        serial,
                        event: Handed::new(event),
                    });
                }));
                self.recordings.screen = Some(held);
                return Prepared::Waiting;
            }
        };
        let key = source.key();
        let now = Instant::now();
        let prepared = match self.screens.acquire(&source, held.size(), Consumer::Recording, now) {
            Acquired::Opened { number } => {
                held.number = number;
                held.stage = Stage::Opening(now + OPEN_WAIT);
                Prepared::Waiting
            }
            Acquired::Joined { number, size, seen } => {
                // The live's session: its size is the recording's source, never reopened.
                held.number = number;
                (held.width, held.height, held.fps) = (size.width, size.height, size.fps);
                (held.choices, held.resized) = ((None, None), true);
                if seen.first_frame {
                    held.stage = Stage::Ready;
                    Prepared::Ready(held.video())
                } else if seen.playing.is_some() {
                    held.stage = Stage::Framing(now + FRAME_WAIT);
                    Prepared::Waiting
                } else {
                    held.stage = Stage::Opening(now + OPEN_WAIT);
                    Prepared::Waiting
                }
            }
        };
        self.screens
            .tap(&key, Consumer::Recording, Slot::Feed, OnBuffer::Feed(held.on_buffer()));
        self.recordings.screen = Some(held);
        prepared
    }

    /// Whether Start waits for the screen, window or cast.
    pub(super) fn screen_waiting(&self) -> bool {
        self.recordings
            .screen
            .as_ref()
            .is_some_and(|held| held.stage != Stage::Ready)
    }

    /// The `[record]` line's `src` for a held screen, window or cast (contracts/stats.md).
    pub(super) fn screen_kind(&self) -> Option<&'static str> {
        Some(match self.recordings.screen.as_ref()?.target {
            Target::Screen(screens::Source::Monitor { .. }) => "screen",
            Target::Screen(screens::Source::Window { .. }) => "window",
            Target::Portal => "portal",
        })
    }

    /// The `[record]` line's tap drops of the held session (a screen's across its reopens).
    pub(super) fn screen_tap_dropped(&self) -> Option<u64> {
        let held = self.recordings.screen.as_ref()?;
        Some(match held.target.key() {
            Some(key) => self.screens.tap_dropped(&key, Consumer::Recording, Slot::Feed),
            None => held.open.as_ref().map_or(0, |open| open.tap.dropped()),
        })
    }

    /// Whether the held source gave a frame.
    fn screen_framed(hub: &ScreenHub, held: &HeldScreen) -> bool {
        match held.target.key() {
            Some(key) => hub.seen(&key).is_some_and(|seen| seen.first_frame),
            None => held
                .open
                .as_ref()
                .is_some_and(|open| open.framed.load(Ordering::SeqCst)),
        }
    }

    /// Feeds the recorder just built: the session's tap pushes into its video from now on. A
    /// source that gave no frame yet (a window minimized at Start) begins with a black frame,
    /// pushed first so a frame arriving meanwhile comes after it (FR-013).
    pub(super) fn attach_screen(&mut self) {
        let (Some(running), Some(held)) = (&self.recordings.running, &self.recordings.screen) else {
            return;
        };
        if !Self::screen_framed(&self.screens, held) {
            match running.recorder.push_blank() {
                Ok(()) => log::info!("recording: no frame yet; starting black"),
                Err(e) => log::warn!("recording: no black frame: {e}"),
            }
        }
        *held.sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(running.recorder.video());
    }

    /// Lets the session and the cast go: before the end of stream (the tap pushes nothing after
    /// it), and when a start does not record.
    pub(super) fn release_screen(&mut self) {
        if self.recordings.screen.is_none() {
            return;
        }
        self.end_view();
        let Some(held) = self.recordings.screen.take() else {
            return;
        };
        log::info!("recording: {:?} released", held.target);
        *held.sink.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(key) = held.target.key() {
            self.screens.release(&key, Consumer::Recording);
        }
        if let Some(open) = held.close() {
            self.give_back_cast(open);
        }
    }

    /// Start cannot have its source: refused with "No source to record".
    fn screen_not_ready(&mut self) {
        self.release_screen();
        self.recording_event(Event::Start(Err(Refusal::NoSource)));
    }

    /// The source went away while a recording starts or runs: a window closed, a screen left,
    /// the portal's stream ended.
    fn screen_gone(&mut self) {
        let Some(held) = &self.recordings.screen else {
            return;
        };
        if held.stage != Stage::Ready {
            log::warn!("recording: {:?} gone before it gave frames", held.target);
            self.screen_not_ready();
            return;
        }
        if self.recordings.machine.is_idle() {
            self.release_screen();
            return;
        }
        match held.target {
            Target::Screen(screens::Source::Window { .. }) => {
                log::info!("recording: the window closed");
                self.recording_event(Event::WindowClosed);
            }
            Target::Portal => {
                log::info!("recording: the sharing stopped");
                self.recording_event(Event::SharingStopped);
            }
            Target::Screen(screens::Source::Monitor { .. }) => {
                log::warn!("recording: {:?} missing", held.target);
                self.recording_event(Event::SourceMissing);
                self.view_changed();
            }
        }
    }

    /// An event of screen session `number`: the hub's (a screen or window) or the portal's.
    pub(super) fn screen_event(&mut self, number: u64, event: ScreenEvent) {
        if self.screens.key_of(number).is_some() {
            match &event {
                ScreenEvent::Playing { width, height, fps } => {
                    let size = screens::Size {
                        width: *width,
                        height: *height,
                        fps: *fps,
                    };
                    self.screens.playing(number, size);
                }
                ScreenEvent::Lost | ScreenEvent::Error(_) => {
                    if let ScreenEvent::Error(text) = &event {
                        log::warn!("screens: session {number}: {text}");
                    }
                    if let Some(change) = self.screens.lost(number, Instant::now()) {
                        self.screen_changed(change);
                    }
                    return;
                }
            }
        }
        let Some(held) = self.recordings.screen.as_mut().filter(|held| held.number == number) else {
            log::debug!("recording: {event:?} of a screen session it does not hold left out");
            return;
        };
        match event {
            ScreenEvent::Playing { width, height, fps } => {
                log::info!("recording: session {number} plays {width}x{height}@{fps}");
                let Stage::Opening(_) = held.stage else {
                    return;
                };
                let own = recording::screen_video(width, height, fps, held.memory);
                let key = held.target.key();
                let seen = key.as_ref().and_then(|key| self.screens.seen(key));
                // A minimized window's capture is only its caption: its restored size is kept.
                let minimized = seen.is_some_and(|seen| seen.window == WindowState::Minimized);
                if width > 0
                    && height > 0
                    && (own.width, own.height) != (held.width, held.height)
                    && !held.resized
                    && !minimized
                {
                    log::info!(
                        "recording: the source is {}x{}, not {}x{}: opening it at its size",
                        own.width,
                        own.height,
                        held.width,
                        held.height
                    );
                    (held.width, held.height, held.resized) = (own.width, own.height, true);
                    match &key {
                        Some(key) => {
                            if let Some(number) = self.screens.resize(key, held.size()) {
                                held.number = number;
                            }
                        }
                        None => {
                            let number = self.sources.next_number();
                            held.open_portal(number, &self.proxy);
                        }
                    }
                    held.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
                    return;
                }
                if fps > 0 {
                    held.fps = fps;
                }
                if Self::screen_framed(&self.screens, held) {
                    self.screen_ready();
                } else {
                    held.stage = Stage::Framing(Instant::now() + FRAME_WAIT);
                }
            }
            ScreenEvent::Lost => self.screen_gone(),
            ScreenEvent::Error(text) => {
                log::warn!("recording: session {number}: {text}");
                self.screen_gone();
            }
        }
    }

    /// The first frame of screen session `number`: Start goes on, or the missing screen is back.
    pub(super) fn screen_frame(&mut self, number: u64) {
        let back = self.screens.first_frame(number);
        if self
            .recordings
            .screen
            .as_ref()
            .is_some_and(|held| held.number == number && matches!(held.stage, Stage::Framing(_)))
        {
            self.screen_ready();
        }
        if let Some(change) = back {
            self.screen_changed(change);
        }
    }

    /// A change of a hub session, for each consumer that holds it.
    fn screen_changed(&mut self, change: Change) {
        for consumer in &change.consumers {
            match consumer {
                Consumer::Recording => self.recording_screen_changed(&change),
                // The live's source (T046).
                Consumer::Live => {}
            }
        }
    }

    /// A change of the recording's screen or window.
    fn recording_screen_changed(&mut self, change: &Change) {
        let Some(held) = self
            .recordings
            .screen
            .as_mut()
            .filter(|held| held.target.key().as_ref() == Some(&change.key))
        else {
            return;
        };
        match change.what {
            What::Minimized | What::Restored => {
                log::info!(
                    "recording: the window is {}",
                    if change.what == What::Minimized {
                        "minimized"
                    } else {
                        "restored"
                    }
                );
                self.view_changed();
            }
            What::Gone | What::Missing => self.screen_gone(),
            What::Reopened { number } => {
                held.number = number;
                self.view_changed();
            }
            What::Back => {
                log::info!("recording: {:?} back", held.target);
                if self.recordings.machine.is_recording() {
                    self.recording_event(Event::SourceBack);
                }
                self.view_changed();
            }
        }
    }

    /// The source gives frames (or played long enough without one): Start comes again.
    fn screen_ready(&mut self) {
        let Some(held) = &mut self.recordings.screen else {
            return;
        };
        held.stage = Stage::Ready;
        let out = held.video();
        log::info!(
            "recording: {:?} ready at {}x{}@{}",
            held.target,
            out.width,
            out.height,
            out.fps
        );
        self.start_recording();
    }

    /// An event of the portal session `serial` (Linux).
    pub(super) fn cast_event(&mut self, serial: u64, event: CastEvent) {
        let Some(held) = self
            .recordings
            .screen
            .as_mut()
            .filter(|held| held.cast.is_some() && held.cast_serial == serial)
        else {
            log::debug!("recording: {event:?} of an old portal session left out");
            return;
        };
        match event {
            CastEvent::Started { cast, token } => {
                log::info!(
                    "recording: the portal shares {:?} node {} ({}x{})",
                    cast.kind,
                    cast.node,
                    cast.width,
                    cast.height
                );
                if let Some(token) = token {
                    self.store.update(|s| s.recording.portal_token = token);
                }
                let number = self.sources.next_number();
                held.stream_from(cast, number, &self.proxy);
            }
            CastEvent::Cancelled => {
                log::info!("recording: the portal's picker was closed; not recording");
                self.release_screen();
            }
            CastEvent::Closed => {
                held.cast_ended = true;
                self.screen_gone();
            }
            CastEvent::Unavailable => {
                log::warn!("recording: no screen sharing portal");
                self.screen_not_ready();
            }
            CastEvent::Failed(text) => {
                log::warn!("recording: the portal failed: {text}");
                self.screen_not_ready();
            }
        }
    }

    /// The hub's window checks and missing screens, and Start's limits (from `about_to_wait`).
    pub(super) fn tick_screen(&mut self, now: Instant) {
        for change in self.screens.tick(now) {
            self.screen_changed(change);
        }
        let Some(held) = &self.recordings.screen else {
            return;
        };
        match held.stage {
            Stage::Opening(at) if now >= at => {
                log::warn!("recording: {:?} did not play within {OPEN_WAIT:?}", held.target);
                self.screen_not_ready();
            }
            Stage::Framing(at) if now >= at => {
                log::info!("recording: no frame within {FRAME_WAIT:?}; starting without one");
                self.screen_ready();
            }
            _ => {}
        }
    }

    /// Starts or stops **View in preview** on the held screen, window or cast.
    pub(super) fn view_screen(&mut self, sink: Option<ViewSink>) {
        let Some(held) = &mut self.recordings.screen else {
            return;
        };
        match (held.target.key(), sink) {
            (Some(key), Some(sink)) => {
                self.screens
                    .tap(&key, Consumer::Recording, Slot::View, OnBuffer::View(sink));
            }
            (Some(key), None) => self.screens.untap(&key, Consumer::Recording, Slot::View),
            (None, sink) => held.set_view(sink),
        }
    }

    /// What **View in preview** shows of the held screen, window or cast (FR-015): its session's
    /// frames, or its minimized or missing state (FR-013, FR-013a), and its shown name.
    pub(super) fn screen_viewed(&self) -> Option<(Viewed, ShownName)> {
        let held = self.recordings.screen.as_ref()?;
        let shows = match held.target.key() {
            Some(key) => match self.screens.seen(&key) {
                None => Shows::Missing,
                Some(seen) if seen.missing => Shows::Missing,
                Some(seen) if seen.window == WindowState::Minimized => Shows::Minimized,
                Some(_) => Shows::Video,
            },
            None if held.open.is_none() => Shows::Missing,
            None => Shows::Video,
        };
        let out = held.video();
        let viewed = Viewed {
            number: held.number,
            width: out.width,
            height: out.height,
            fps: out.fps,
            name: String::new(),
            shows,
        };
        Some((viewed, held.name.clone()))
    }

    /// When [`Self::tick_screen`] has something to do.
    pub(super) fn screen_wake(&self) -> Option<Instant> {
        let limit = self.recordings.screen.as_ref().and_then(|held| match held.stage {
            Stage::Opening(at) | Stage::Framing(at) => Some(at),
            Stage::Casting | Stage::Ready => None,
        });
        [limit, self.screens.wake()].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_value_comes_out_once() {
        let handed = Handed::new(7);
        let copy = handed.clone();
        assert_eq!(copy.take(), Some(7));
        assert_eq!(handed.take(), None);
    }

    #[test]
    fn a_screen_is_the_same_by_its_path_whatever_its_handle() {
        let screen = |path: &str, handle| {
            Target::Screen(screens::Source::Monitor {
                path: path.into(),
                handle,
            })
        };
        assert!(screen("a", 1).same(&screen("a", 2)));
        assert!(!screen("a", 1).same(&screen("b", 1)));
        let window = |title_bar| Target::Screen(screens::Source::Window { handle: 5, title_bar });
        assert!(window(false).same(&window(false)));
        assert!(!window(false).same(&window(true)));
        assert!(!screen("a", 5).same(&window(false)));
        assert!(Target::Portal.same(&Target::Portal));
    }
}
