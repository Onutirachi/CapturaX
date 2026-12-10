//! The screen and window source (recording T040): the source-attach hook for a screen or window
//! (Windows, research R7) and the portal's cast (Linux, research R9). The source is held from
//! Start until the recording stops, as a [`ScreenSession`] scaled with borders into the plan's
//! fixed size (FR-012); a tap of depth 2 feeds the recorder's video feeder once it exists.
//!
//! Start waits for the source: the portal's answer (Linux), the session's `Playing` (at most
//! [`OPEN_WAIT`]), then its first frame (at most [`FRAME_WAIT`]: a static window may give none
//! for seconds, research R7), so the file does not begin with seconds of nothing. The plan's size
//! is the source's own: the session opens at the listed size and, when `Playing` reports another
//! (a window with its title bar, a portal window, which the portal gives no size for), opens again
//! at that size once; not for a minimized window, whose capture is only its minimized caption: it
//! keeps its restored size and, with no frame at Start, the recording begins with a black frame
//! the feeder repeats until the window is restored (FR-013).
//!
//! While recording: a window is polled every [`WINDOW_POLL`] (minimized: the feeder repeats the
//! last frame, FR-013; gone: "Window closed"); a screen that leaves is the source missing
//! (FR-013a) and is opened again with its new `HMONITOR` when the screen list shows its path
//! again, its first frame the source back; the portal's stop ends the recording ("Sharing
//! stopped").

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capture::{ScreenEvent, ScreenSession, ScreenSource, Tap};
use platform::capture::WindowState;
use platform::screencast::{Cast, CastEvent, CastKind, ScreenCast};
use record::pipeline::{InputMemory, VideoInput};
use winit::event_loop::EventLoopProxy;

use super::device_source::{Prepared, TAP_DEPTH};
use super::record_portal::OpenCast;
use super::view::{Shows, ViewSink, Viewed};
use super::{App, UserEvent};
use crate::recording::{self, Event, Refusal, ShownName, VideoChoice};

/// How long Start waits for the session to play.
const OPEN_WAIT: Duration = Duration::from_secs(5);
/// How long Start waits for the first frame once the session plays.
const FRAME_WAIT: Duration = Duration::from_secs(1);
/// How often a recorded window is checked (contracts/platform.md `window_state`).
const WINDOW_POLL: Duration = Duration::from_millis(250);
/// How often the screen list is read while a recorded screen is missing.
const SCREEN_POLL: Duration = Duration::from_secs(1);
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

/// What the held source captures.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// A screen by its device path (the identity, FR-014) and its current `HMONITOR`.
    Monitor {
        path: String,
        handle: u64,
    },
    Window {
        handle: u64,
        title_bar: bool,
    },
    Portal,
}

impl Target {
    fn same(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Monitor { path, .. }, Target::Monitor { path: other, .. }) => path == other,
            _ => self == other,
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

/// The open session and its taps.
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
    /// Where **View in preview** sends its frames while on: every session opened meanwhile gets
    /// the view's tap.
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
    open: Option<Open>,
    /// The open session's number: its events and frames carry it.
    number: u64,
    /// Where the tap pushes: the recorder's video, once attached.
    sink: Arc<Mutex<Option<VideoInput>>>,
    /// A screen left while recording (FR-013a); its next first frame is the source back.
    missing: bool,
    minimized: bool,
    /// When a window is checked, or the screen list read while the screen is missing.
    poll_at: Instant,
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
            missing: false,
            minimized: false,
            poll_at: Instant::now(),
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

    fn source(&self) -> Option<ScreenSource> {
        Some(match &self.target {
            Target::Monitor { handle, .. } => ScreenSource::Monitor { handle: *handle },
            Target::Window { handle, title_bar } => ScreenSource::Window {
                handle: *handle,
                title_bar: *title_bar,
            },
            Target::Portal => {
                let stream = self.stream.as_ref()?;
                ScreenSource::Portal {
                    fd: stream.raw_fd(),
                    node: stream.node,
                }
            }
        })
    }

    /// Opens the session (closing the one open) at the held size and rate, numbered `number`.
    fn open(&mut self, number: u64, proxy: &EventLoopProxy<UserEvent>) {
        if let Some(open) = self.open.take() {
            open.close();
        }
        let Some(source) = self.source() else {
            return;
        };
        self.number = number;
        let events = proxy.clone();
        let out = self.video();
        let session = ScreenSession::open(source, out.width, out.height, out.fps, number, move |event| {
            let _ = events.send_event(UserEvent::Screen { number, event });
        });
        let framed = Arc::new(AtomicBool::new(false));
        let tap = {
            let (framed, sink, proxy) = (Arc::clone(&framed), Arc::clone(&self.sink), proxy.clone());
            session.tap(TAP_DEPTH, move |buffer, captured| {
                if !framed.swap(true, Ordering::SeqCst) {
                    let _ = proxy.send_event(UserEvent::ScreenFrame { number });
                }
                let video = sink.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(video) = video {
                    video.push(buffer, captured);
                }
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

    /// Starts or stops **View in preview**'s tap on the open session and the ones opened later.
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
        self.open(number, proxy);
        self.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
    }

    /// Closes the session; a portal session still alive is returned (the panel may keep it),
    /// else closed after the stream's descriptor.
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
                Target::Monitor {
                    path: screen.path.clone(),
                    handle: screen.handle,
                },
                screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|index| recording::screen_names(screens).into_iter().nth(index))
                    .unwrap_or(ShownName::Screen),
                (screen.width, screen.height, screen.refresh_hz),
                InputMemory::D3d12,
            ),
            VideoChoice::Window(window) => (
                Target::Window {
                    handle: window.handle,
                    title_bar: settings.recording.title_bar,
                },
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
        if held.target == Target::Portal {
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
        } else {
            held.open(self.sources.next_number(), &self.proxy);
            held.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
        }
        self.recordings.screen = Some(held);
        Prepared::Waiting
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
            Target::Monitor { .. } => "screen",
            Target::Window { .. } => "window",
            Target::Portal => "portal",
        })
    }

    /// The `[record]` line's tap drops of the held session.
    pub(super) fn screen_tap_dropped(&self) -> Option<u64> {
        let held = self.recordings.screen.as_ref()?;
        Some(held.open.as_ref().map_or(0, |open| open.tap.dropped()))
    }

    /// Feeds the recorder just built: the session's tap pushes into its video from now on. A
    /// source that gave no frame yet (a window minimized at Start) begins with a black frame,
    /// pushed first so a frame arriving meanwhile comes after it (FR-013).
    pub(super) fn attach_screen(&mut self) {
        let (Some(running), Some(held)) = (&self.recordings.running, &self.recordings.screen) else {
            return;
        };
        let framed = held
            .open
            .as_ref()
            .is_some_and(|open| open.framed.load(Ordering::SeqCst));
        if !framed {
            match running.recorder.push_blank() {
                Ok(()) => log::info!("recording: no frame yet; starting black"),
                Err(e) => log::warn!("recording: no black frame: {e}"),
            }
        }
        *held.sink.lock().unwrap_or_else(|e| e.into_inner()) = Some(running.recorder.video());
    }

    /// Closes the session and the cast: before the end of stream (the tap pushes nothing after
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
        let Some(held) = &mut self.recordings.screen else {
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
            Target::Window { .. } => {
                log::info!("recording: the window closed");
                self.recording_event(Event::WindowClosed);
            }
            Target::Portal => {
                log::info!("recording: the sharing stopped");
                self.recording_event(Event::SharingStopped);
            }
            Target::Monitor { .. } if !held.missing => {
                log::warn!("recording: {:?} missing", held.target);
                held.missing = true;
                if let Some(open) = held.open.take() {
                    open.close();
                }
                held.poll_at = Instant::now() + SCREEN_POLL;
                self.recording_event(Event::SourceMissing);
                self.view_changed();
            }
            Target::Monitor { .. } => {
                // The reopen of a screen listed again failed (a monitor just switched on is
                // listed before it can be captured): drop that session and try at the next poll.
                log::info!("recording: {:?} not ready yet; trying again", held.target);
                if let Some(open) = held.open.take() {
                    open.close();
                }
                held.poll_at = Instant::now() + SCREEN_POLL;
            }
        }
    }

    /// An event of screen session `number`.
    pub(super) fn screen_event(&mut self, number: u64, event: ScreenEvent) {
        let Some(held) = self.recordings.screen.as_mut().filter(|held| held.number == number) else {
            log::debug!("recording: {event:?} of an old screen session left out");
            return;
        };
        match event {
            ScreenEvent::Playing { width, height, fps } => {
                log::info!("recording: session {number} plays {width}x{height}@{fps}");
                let Stage::Opening(_) = held.stage else {
                    return;
                };
                let own = recording::screen_video(width, height, fps, held.memory);
                let minimized = match held.target {
                    Target::Window { handle, .. } => {
                        platform::capture::window_state(handle) == Some(WindowState::Minimized)
                    }
                    _ => false,
                };
                if minimized {
                    held.minimized = true;
                }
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
                    let number = self.sources.next_number();
                    held.open(number, &self.proxy);
                    held.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
                    return;
                }
                if fps > 0 {
                    held.fps = fps;
                }
                if held
                    .open
                    .as_ref()
                    .is_some_and(|open| open.framed.load(Ordering::SeqCst))
                {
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
        let Some(held) = self.recordings.screen.as_mut().filter(|held| held.number == number) else {
            return;
        };
        match held.stage {
            Stage::Framing(_) => self.screen_ready(),
            Stage::Ready if held.missing => {
                log::info!("recording: {:?} back", held.target);
                held.missing = false;
                if self.recordings.machine.is_recording() {
                    self.recording_event(Event::SourceBack);
                }
                self.view_changed();
            }
            _ => {}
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

    /// Start's limits, the window check and the missing screen's return (from `about_to_wait`).
    pub(super) fn tick_screen(&mut self, now: Instant) {
        let Some(held) = &mut self.recordings.screen else {
            return;
        };
        match held.stage {
            Stage::Opening(at) if now >= at => {
                log::warn!("recording: {:?} did not play within {OPEN_WAIT:?}", held.target);
                self.screen_not_ready();
                return;
            }
            Stage::Framing(at) if now >= at => {
                log::info!("recording: no frame within {FRAME_WAIT:?}; starting without one");
                self.screen_ready();
                return;
            }
            _ => {}
        }
        if now < held.poll_at {
            return;
        }
        match held.target.clone() {
            Target::Window { handle, .. } => {
                held.poll_at = now + WINDOW_POLL;
                match platform::capture::window_state(handle) {
                    None => self.screen_gone(),
                    Some(state) => {
                        let minimized = state == WindowState::Minimized;
                        if minimized != held.minimized {
                            log::info!(
                                "recording: the window is {}",
                                if minimized { "minimized" } else { "restored" }
                            );
                            held.minimized = minimized;
                            self.view_changed();
                        }
                    }
                }
            }
            Target::Monitor { path, .. } if held.missing && held.open.is_none() => {
                held.poll_at = now + SCREEN_POLL;
                if let Some(screen) = platform::capture::screens().into_iter().find(|s| s.path == path) {
                    log::info!("recording: {path} listed again; opening it");
                    held.target = Target::Monitor {
                        path,
                        handle: screen.handle,
                    };
                    let number = self.sources.next_number();
                    held.open(number, &self.proxy);
                    self.view_changed();
                }
            }
            _ => held.poll_at = now + SCREEN_POLL,
        }
    }

    /// Starts or stops **View in preview** on the held screen, window or cast.
    pub(super) fn view_screen(&mut self, sink: Option<ViewSink>) {
        if let Some(held) = &mut self.recordings.screen {
            held.set_view(sink);
        }
    }

    /// What **View in preview** shows of the held screen, window or cast (FR-015): its session's
    /// frames, or its minimized or missing state (FR-013, FR-013a), and its shown name.
    pub(super) fn screen_viewed(&self) -> Option<(Viewed, ShownName)> {
        let held = self.recordings.screen.as_ref()?;
        let shows = if held.missing || held.open.is_none() {
            Shows::Missing
        } else if held.minimized {
            Shows::Minimized
        } else {
            Shows::Video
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
        let held = self.recordings.screen.as_ref()?;
        let polls = matches!(held.target, Target::Window { .. }) || (held.missing && held.open.is_none());
        let limit = match held.stage {
            Stage::Opening(at) | Stage::Framing(at) => Some(at),
            Stage::Casting | Stage::Ready => None,
        };
        [limit, polls.then_some(held.poll_at)].into_iter().flatten().min()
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
        let screen = |path: &str, handle| Target::Monitor {
            path: path.into(),
            handle,
        };
        assert!(screen("a", 1).same(&screen("a", 2)));
        assert!(!screen("a", 1).same(&screen("b", 1)));
        let window = |title_bar| Target::Window { handle: 5, title_bar };
        assert!(window(false).same(&window(false)));
        assert!(!window(false).same(&window(true)));
        assert!(Target::Portal.same(&Target::Portal));
    }
}
