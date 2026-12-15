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
//! The live's screen or window (direct link T046) is the same hook for the hub's `Live` consumer:
//! held from Go live until the live ends, Go live waiting for it as Start does. A session the
//! recording opened at another size is the live's source, scaled in the live's pipeline (R10);
//! minimized and restored reach the pages, a closed window ends the live, a missing screen holds
//! the last frame; on Linux the live has its own cast from its own token.
//!
//! Start waits for the source: the portal's answer (Linux), the session's `Playing` (at most
//! [`OPEN_WAIT`]), then its first frame (at most [`FRAME_WAIT`]: a static window may give none
//! for seconds, research R7), so the file does not begin with seconds of nothing. The plan's size
//! is the source's own: the session opens at the listed size and, when `Playing` reports another
//! (a window with its title bar, a portal window, which the portal gives no size for), opens again
//! at that size once; not for a minimized window, whose capture is only its minimized caption: it
//! keeps its restored size and, with no frame at Start, the recording begins with a black frame
//! the feeder repeats until the window is restored (FR-013). The full-rate capture gives a
//! minimized window nothing, not even `Playing`: it is ready at once (hardening FR-010). A session the live opened first is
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
use record::pipeline::{InputMemory, Recorder, VideoInput};
use winit::event_loop::EventLoopProxy;

use super::device_source::{Prepared, TAP_DEPTH};
use super::screen_sessions::{OnBuffer, ScreenSessions};
use super::source_portal::OpenCast;
use super::view::{Shows, ViewSink, Viewed};
use super::{App, UserEvent};
use crate::live;
use crate::panel_common::Panel;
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

/// Where a held source's frames go.
#[derive(Default)]
struct Sink {
    /// The recorder's video, once attached.
    video: Option<VideoInput>,
    /// The last frame. A screen or window that does not change gives no other, and a pipeline built
    /// after it came begins with it: at a start, and the live's at an Apply (direct link FR-006).
    last: Option<gst::Buffer>,
}

impl Sink {
    /// A frame of the source: kept; the recorder's video it goes to, once attached.
    fn frame(&mut self, buffer: &gst::Buffer) -> Option<VideoInput> {
        self.last = Some(buffer.clone());
        self.video.clone()
    }

    /// Feeds `video` from now on, beginning with the last frame the source gave.
    fn feed(&mut self, video: VideoInput) {
        if let Some(last) = self.last.clone() {
            video.push(last, Instant::now());
        }
        self.video = Some(video);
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
    /// Linux: the restore token of the portal's pick, what tells one pick from another.
    token: String,
    /// The Resolution and FPS choices at Start (FR-023): the session's output and the plan are
    /// the source's own narrowed by them (`recording::narrowed`).
    choices: (Option<u32>, Option<u32>),
    /// The session already opened again at the size `Playing` gave.
    resized: bool,
    /// The session is another consumer's: its size is this source's, never reopened.
    joined: bool,
    /// The portal's open session.
    open: Option<Open>,
    /// The open session's number: its events and frames carry it.
    number: u64,
    /// Where the tap pushes.
    sink: Arc<Mutex<Sink>>,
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
            token: String::new(),
            choices,
            resized: false,
            joined: false,
            open: None,
            number: 0,
            sink: Arc::default(),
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

    /// The source's own height and rate, what Resolution and FPS start from (a joined session's).
    pub(super) fn native(&self) -> live::Native {
        live::Native {
            height: self.height,
            fps: self.fps,
        }
    }

    /// The portal's pick, by its token.
    pub(super) fn portal_token(&self) -> Option<&str> {
        (self.target == Target::Portal).then_some(self.token.as_str())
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

    /// What the feed tap does: keep the frame, and push it into the recorder's video once attached.
    fn on_buffer(&self) -> crate::sources::OnBuffer {
        let sink = Arc::clone(&self.sink);
        Arc::new(move |buffer, captured| {
            let video = sink.lock().unwrap_or_else(|e| e.into_inner()).frame(&buffer);
            if let Some(video) = video {
                video.push(buffer, captured);
            }
        })
    }

    fn sink(&self) -> std::sync::MutexGuard<'_, Sink> {
        self.sink.lock().unwrap_or_else(|e| e.into_inner())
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
        *self.sink() = Sink::default();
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

/// A consumer's name in the log.
fn who(consumer: Consumer) -> &'static str {
    match consumer {
        Consumer::Recording => "recording",
        Consumer::Live => "live",
    }
}

/// The panel whose Source category chooses the consumer's source.
fn panel(consumer: Consumer) -> Panel {
    match consumer {
        Consumer::Recording => Panel::Record,
        Consumer::Live => Panel::Stream,
    }
}

impl App {
    /// Where the screen, window or cast `consumer` holds is kept.
    fn held_slot(&mut self, consumer: Consumer) -> &mut Option<HeldScreen> {
        match consumer {
            Consumer::Recording => &mut self.recordings.screen,
            Consumer::Live => &mut self.lives.screen,
        }
    }

    /// The screen, window or cast `consumer` holds.
    pub(super) fn held(&self, consumer: Consumer) -> Option<&HeldScreen> {
        match consumer {
            Consumer::Recording => self.recordings.screen.as_ref(),
            Consumer::Live => self.lives.screen.as_ref(),
        }
    }

    /// The source-attach hook's video for a screen, window or portal cast: held for `consumer`
    /// (the recording, or the live: direct link T046); `Ready` once it gives frames (or plays
    /// without one for [`FRAME_WAIT`]), `Waiting` until then. `screens` is the list just read.
    /// A portal cast is the panel's stream when its Screen or window tab shows the card, else
    /// restored from the consumer's own token (research R12); the live without one has nothing
    /// picked (the Stream panel's Choose).
    pub(super) fn prepare_screen(
        &mut self,
        consumer: Consumer,
        choice: VideoChoice,
        screens: &[platform::capture::Screen],
    ) -> Prepared {
        let settings = self.store.get();
        let (title_bar, choices, token) = match consumer {
            Consumer::Recording => {
                let r = &settings.recording;
                (r.title_bar, (r.resolution, r.fps), r.portal_token.clone())
            }
            Consumer::Live => {
                let l = &settings.live;
                (l.title_bar, (l.resolution, l.fps), l.portal_token.clone())
            }
        };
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
                    title_bar,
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
        if let Some(held) = self.held(consumer) {
            // Another pick in the live's picker since (Apply, FR-006); the recording's panel locks.
            let repicked = consumer == Consumer::Live && target == Target::Portal && held.token != token;
            if held.target.same(&target) && !repicked {
                if held.stage != Stage::Ready {
                    return Prepared::Waiting;
                }
                if consumer == Consumer::Live && self.reopen_live_screen(size, choices) {
                    return Prepared::Waiting;
                }
                return self
                    .held(consumer)
                    .map_or(Prepared::None, |held| Prepared::Ready(held.video()));
            }
            if repicked {
                // Closed, not handed back to the tab: the tab's stream is the new pick's.
                self.end_view(consumer);
                if let Some(Some(old)) = self.take_held_screen(consumer) {
                    old.close();
                }
            } else {
                self.release_held_screen(consumer);
            }
        }
        let who = who(consumer);
        let mut held = HeldScreen::new(target, name, size, memory, choices);
        held.token.clone_from(&token);
        let out = held.video();
        log::info!(
            "{who}: opening {:?} ({}x{}@{}) at {}x{}@{}",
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
                // The panel's Screen or window tab's stream, when it shows the card: no second
                // session.
                if let Some(open) = self.take_panel_cast(panel(consumer)) {
                    let OpenCast { serial, cast, stream } = open;
                    held.cast_serial = serial;
                    held.cast = Some(cast);
                    held.stream_from(stream, self.sources.next_number(), &self.proxy);
                    *self.held_slot(consumer) = Some(held);
                    return Prepared::Waiting;
                }
                if token.is_empty() {
                    return match consumer {
                        Consumer::Recording => {
                            // The picker is the tab's: the panel shows it instead of starting
                            // (FR-035).
                            log::info!("recording: no portal token; showing the Screen or window tab");
                            self.show_cast_tab();
                            Prepared::Waiting
                        }
                        Consumer::Live if self.lives.machine.is_idle() && self.lives.from != live::GoFrom::Panel => {
                            // The key or the popover: the panel shows its tab, where Choose asks
                            // (direct link FR-032, FR-034).
                            log::info!("live: no portal token; showing the Screen or window tab");
                            self.show_live_cast_tab();
                            Prepared::Waiting
                        }
                        Consumer::Live => {
                            // Nothing chosen yet: the notice's Choose source opens the panel.
                            log::info!("live: no portal token; nothing picked for the live");
                            Prepared::None
                        }
                    };
                }
                held.cast_serial = self.sources.next_number();
                let (serial, proxy) = (held.cast_serial, self.proxy.clone());
                held.cast = Some(ScreenCast::start(Some(token), move |event| {
                    let _ = proxy.send_event(UserEvent::Cast {
                        serial,
                        event: Handed::new(event),
                    });
                }));
                *self.held_slot(consumer) = Some(held);
                return Prepared::Waiting;
            }
        };
        let key = source.key();
        let now = Instant::now();
        let prepared = match self.screens.acquire(&source, held.size(), consumer, now) {
            Acquired::Opened { number } => {
                held.number = number;
                held.stage = Stage::Opening(now + OPEN_WAIT);
                Prepared::Waiting
            }
            Acquired::Joined { number, size, seen } => {
                // The other consumer's session: its size is this one's source, never reopened
                // (research R12).
                held.number = number;
                (held.width, held.height, held.fps) = (size.width, size.height, size.fps);
                (held.choices, held.resized, held.joined) = ((None, None), true, true);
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
            .tap(&key, consumer, Slot::Feed, OnBuffer::Feed(held.on_buffer()));
        *self.held_slot(consumer) = Some(held);
        prepared
    }

    /// The live's screen, window or cast with another Resolution or FPS (Apply, FR-006): opened
    /// again at its own `size` narrowed by `choices`, when the live alone holds it; a session the
    /// recording shares keeps its size and the live's pipeline scales it down (research R12).
    /// Whether it opens again.
    fn reopen_live_screen(&mut self, size: (u32, u32, u32), choices: (Option<u32>, Option<u32>)) -> bool {
        let Some(mut held) = self.lives.screen.take() else {
            return false;
        };
        let alone = held
            .target
            .key()
            .is_none_or(|key| self.screens.alone(&key, Consumer::Live));
        let reopens = alone && (held.joined || held.choices != choices);
        if reopens {
            if held.target != Target::Portal {
                let own = recording::screen_video(size.0, size.1, size.2, held.memory);
                (held.width, held.height, held.fps) = (own.width, own.height, own.fps);
                held.resized = false;
            }
            (held.choices, held.joined) = (choices, false);
            self.reopen_held(&mut held);
        }
        self.lives.screen = Some(held);
        reopens
    }

    /// Opens the held source's session again at [`HeldScreen::size`], with its taps.
    fn reopen_held(&mut self, held: &mut HeldScreen) {
        match held.target.key() {
            Some(key) => {
                if let Some(number) = self.screens.resize(&key, held.size()) {
                    held.number = number;
                }
            }
            None => {
                let number = self.sources.next_number();
                held.open_portal(number, &self.proxy);
            }
        }
        // The session closed was at another size.
        held.sink().last = None;
        held.stage = Stage::Opening(Instant::now() + OPEN_WAIT);
    }

    /// The live's screen session stops feeding the live's `Recorder`; it stays held (Apply).
    pub(super) fn detach_live_screen(&self) {
        if let Some(held) = &self.lives.screen {
            held.sink().video = None;
        }
    }

    /// Whether the screen the live holds left and is not back.
    pub(super) fn live_screen_missing(&self) -> bool {
        self.held(Consumer::Live)
            .and_then(|held| held.target.key())
            .and_then(|key| self.screens.seen(&key))
            .is_some_and(|seen| seen.missing)
    }

    /// Whether Start waits for the screen, window or cast.
    pub(super) fn screen_waiting(&self) -> bool {
        self.held(Consumer::Recording)
            .is_some_and(|held| held.stage != Stage::Ready)
    }

    /// Whether Go live waits for the screen, window or cast.
    pub(super) fn live_screen_waiting(&self) -> bool {
        self.held(Consumer::Live).is_some_and(|held| held.stage != Stage::Ready)
    }

    /// The stats line's `src` for the screen, window or cast `consumer` holds (contracts/stats.md).
    pub(super) fn screen_kind(&self, consumer: Consumer) -> Option<&'static str> {
        Some(match self.held(consumer)?.target {
            Target::Screen(screens::Source::Monitor { .. }) => "screen",
            Target::Screen(screens::Source::Window { .. }) => "window",
            Target::Portal => "portal",
        })
    }

    /// The stats line's tap drops of the session `consumer` holds (a screen's across its
    /// reopens).
    pub(super) fn screen_tap_dropped(&self, consumer: Consumer) -> Option<u64> {
        let held = self.held(consumer)?;
        Some(match held.target.key() {
            Some(key) => self.screens.tap_dropped(&key, consumer, Slot::Feed),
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

    /// Feeds `recorder`, just built for `consumer`: the session's tap pushes into its video from
    /// now on. A source that gave no frame yet (a window minimized at Start) begins with a black
    /// frame, pushed first so a frame arriving meanwhile comes after it (FR-013); any other begins
    /// with the last frame the source gave, the only one while it does not change.
    fn feed_screen(&self, consumer: Consumer, recorder: &Recorder) {
        let Some(held) = self.held(consumer) else {
            return;
        };
        if !Self::screen_framed(&self.screens, held) {
            match recorder.push_blank() {
                Ok(()) => log::info!("{}: no frame yet; starting black", who(consumer)),
                Err(e) => log::warn!("{}: no black frame: {e}", who(consumer)),
            }
        }
        held.sink().feed(recorder.video());
    }

    /// Feeds the recorder just built.
    pub(super) fn attach_screen(&mut self) {
        if let Some(running) = &self.recordings.running {
            self.feed_screen(Consumer::Recording, &running.recorder);
        }
    }

    /// Feeds the live `Recorder` just built (at Go live and after an Apply); a window minimized
    /// already shows "Window minimized" on the pages (FR-007).
    pub(super) fn attach_live_screen(&self) {
        let Some(recorder) = self.live_recorder() else {
            return;
        };
        let Some(held) = self.held(Consumer::Live) else {
            // A device after a minimized window (Apply).
            self.live_set_minimized(false);
            return;
        };
        self.feed_screen(Consumer::Live, recorder);
        let minimized = held
            .target
            .key()
            .and_then(|key| self.screens.seen(&key))
            .is_some_and(|seen| seen.window == WindowState::Minimized);
        self.live_set_minimized(minimized);
    }

    /// Lets `consumer`'s session and cast go.
    fn release_held_screen(&mut self, consumer: Consumer) {
        match consumer {
            Consumer::Recording => self.release_screen(),
            Consumer::Live => self.release_live_screen(),
        }
    }

    /// Takes `consumer`'s screen, window or cast out: its tap stops pushing, it leaves the hub,
    /// and a portal session still alive is returned.
    fn take_held_screen(&mut self, consumer: Consumer) -> Option<Option<OpenCast>> {
        let held = self.held_slot(consumer).take()?;
        log::info!("{}: {:?} released", who(consumer), held.target);
        *held.sink() = Sink::default();
        if let Some(key) = held.target.key() {
            self.screens.release(&key, consumer);
        }
        Some(held.close())
    }

    /// Lets the session and the cast go: before the end of stream (the tap pushes nothing after
    /// it), and when a start does not record.
    pub(super) fn release_screen(&mut self) {
        if self.recordings.screen.is_none() {
            return;
        }
        self.end_view(Consumer::Recording);
        if let Some(Some(open)) = self.take_held_screen(Consumer::Recording) {
            self.give_back_cast(Panel::Record, open);
        }
    }

    /// The live's screen, window or cast let go: at the end, and when a start does not go live.
    pub(super) fn release_live_screen(&mut self) {
        if self.lives.screen.is_none() {
            return;
        }
        // The live's end returns to the preview (FR-004).
        self.end_view(Consumer::Live);
        if let Some(open) = self.take_held_screen(Consumer::Live) {
            // The Stream panel's tab keeps the portal session while it shows.
            if let Some(open) = open {
                self.give_back_cast(Panel::Stream, open);
            }
            self.lives.lower = None;
        }
    }

    /// `consumer` cannot have its source: "No source to record" or "No source to stream".
    fn screen_not_ready(&mut self, consumer: Consumer) {
        match consumer {
            Consumer::Recording => {
                self.release_screen();
                self.recording_event(Event::Start(Err(Refusal::NoSource)));
            }
            Consumer::Live => self.live_source_not_playing(),
        }
    }

    /// The source went away while `consumer` starts or runs: a window closed, a screen left, the
    /// portal's stream ended.
    fn screen_gone(&mut self, consumer: Consumer) {
        let Some(held) = self.held(consumer) else {
            return;
        };
        if held.stage != Stage::Ready {
            log::warn!("{}: {:?} gone before it gave frames", who(consumer), held.target);
            self.screen_not_ready(consumer);
            return;
        }
        match consumer {
            Consumer::Recording => self.recording_screen_gone(),
            Consumer::Live => self.live_screen_gone(),
        }
    }

    /// The hub lost `consumer`'s screen or window for now (a screen left, the graphics device was
    /// lost): before frames came, as gone; else the feeder repeats the last frame, the recording
    /// says the source is missing, and the hub opens it again (FR-013a, hardening FR-006).
    fn screen_missing(&mut self, consumer: Consumer) {
        let Some(held) = self.held(consumer) else {
            return;
        };
        if held.stage != Stage::Ready {
            log::warn!("{}: {:?} lost before it gave frames", who(consumer), held.target);
            self.screen_not_ready(consumer);
            return;
        }
        log::warn!("{}: {:?} missing; the last frame holds", who(consumer), held.target);
        match consumer {
            Consumer::Recording if self.recordings.machine.is_idle() => self.release_screen(),
            Consumer::Recording => {
                self.recording_event(Event::SourceMissing);
                self.view_changed(Consumer::Recording);
            }
            Consumer::Live if self.lives.machine.is_idle() => self.release_live_screen(),
            Consumer::Live => self.view_changed(Consumer::Live),
        }
    }

    fn recording_screen_gone(&mut self) {
        let Some(held) = &self.recordings.screen else {
            return;
        };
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
                self.view_changed(Consumer::Recording);
            }
        }
    }

    /// The live's source went away (FR-007): a closed window ends the live ("Window closed"), the
    /// portal's stop too ("Sharing stopped"); a screen that leaves is missing: the feeder repeats
    /// the last frame and the hub opens it again when it is listed.
    fn live_screen_gone(&mut self) {
        let Some(held) = &self.lives.screen else {
            return;
        };
        if self.lives.machine.is_idle() {
            self.release_live_screen();
            return;
        }
        match held.target {
            Target::Screen(screens::Source::Window { .. }) => {
                log::info!("live: the window closed");
                self.live_event(live::Event::WindowClosed);
            }
            Target::Portal => {
                log::info!("live: the sharing stopped");
                self.live_event(live::Event::SharingStopped);
            }
            Target::Screen(screens::Source::Monitor { .. }) => {
                log::warn!("live: {:?} missing; the last frame holds", held.target);
                self.view_changed(Consumer::Live);
            }
        }
    }

    /// An event of screen session `number`: the hub's (a screen or window) or a portal's.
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
        let holders: Vec<Consumer> = [Consumer::Recording, Consumer::Live]
            .into_iter()
            .filter(|&consumer| self.held(consumer).is_some_and(|held| held.number == number))
            .collect();
        if holders.is_empty() {
            log::debug!("screens: {event:?} of a session no one holds left out");
        }
        for consumer in holders {
            match event.clone() {
                ScreenEvent::Playing { width, height, fps } => {
                    log::info!("{}: session {number} plays {width}x{height}@{fps}", who(consumer));
                    self.screen_playing(consumer, (width, height, fps));
                }
                ScreenEvent::Lost => self.screen_gone(consumer),
                ScreenEvent::Error(text) => {
                    log::warn!("{}: session {number}: {text}", who(consumer));
                    self.screen_gone(consumer);
                }
            }
        }
    }

    /// The session `consumer` holds plays at the source's own size: Start (or Go live) goes on,
    /// once the first frame came.
    fn screen_playing(&mut self, consumer: Consumer, own: (u32, u32, u32)) {
        let Some(mut held) = self.held_slot(consumer).take() else {
            return;
        };
        let ready = self.held_playing(consumer, &mut held, own);
        *self.held_slot(consumer) = Some(held);
        if ready {
            self.screen_ready(consumer);
        }
    }

    /// [`Self::screen_playing`] on the held source taken out of its slot; whether it is ready.
    /// The session opens again at the size `Playing` gave, once, when the consumer opened it
    /// and holds it alone (another consumer planned its pipeline at the session's size): not
    /// for a minimized window, whose capture is only its caption.
    fn held_playing(
        &mut self,
        consumer: Consumer,
        held: &mut HeldScreen,
        (width, height, fps): (u32, u32, u32),
    ) -> bool {
        let Stage::Opening(_) = held.stage else {
            return false;
        };
        if !held.joined {
            let own = recording::screen_video(width, height, fps, held.memory);
            let key = held.target.key();
            let seen = key.as_ref().and_then(|key| self.screens.seen(key));
            let minimized = seen.is_some_and(|seen| seen.window == WindowState::Minimized);
            let alone = key.as_ref().is_none_or(|key| self.screens.alone(key, consumer));
            if width > 0
                && height > 0
                && (own.width, own.height) != (held.width, held.height)
                && !held.resized
                && !minimized
                && alone
            {
                log::info!(
                    "{}: the source is {}x{}, not {}x{}: opening it at its size",
                    who(consumer),
                    own.width,
                    own.height,
                    held.width,
                    held.height
                );
                (held.width, held.height, held.resized) = (own.width, own.height, true);
                self.reopen_held(held);
                return false;
            }
            // A joined session hands over at its own rate, kept.
            held.fps = own_fps(held.fps, held.video().fps, fps);
        }
        if Self::screen_framed(&self.screens, held) {
            true
        } else {
            held.stage = Stage::Framing(Instant::now() + FRAME_WAIT);
            false
        }
    }

    /// The first frame of screen session `number`: Start or Go live goes on, or the missing
    /// screen is back.
    pub(super) fn screen_frame(&mut self, number: u64) {
        let back = self.screens.first_frame(number);
        for consumer in [Consumer::Recording, Consumer::Live] {
            if self
                .held(consumer)
                .is_some_and(|held| held.number == number && matches!(held.stage, Stage::Framing(_)))
            {
                self.screen_ready(consumer);
            }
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
                Consumer::Live => self.live_screen_changed(&change),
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
                self.view_changed(Consumer::Recording);
            }
            What::Gone => self.screen_gone(Consumer::Recording),
            What::Missing => self.screen_missing(Consumer::Recording),
            What::Reopened { number } => {
                held.number = number;
                self.view_changed(Consumer::Recording);
            }
            What::Back => {
                log::info!("recording: {:?} back", held.target);
                if self.recordings.machine.is_recording() {
                    self.recording_event(Event::SourceBack);
                }
                self.view_changed(Consumer::Recording);
            }
        }
    }

    /// A change of the live's screen or window (FR-007): minimized and restored reach the pages
    /// ("Window minimized" over the last frame, the feeder repeating it); closed or missing as
    /// [`Self::live_screen_gone`].
    fn live_screen_changed(&mut self, change: &Change) {
        let Some(held) = self
            .lives
            .screen
            .as_mut()
            .filter(|held| held.target.key().as_ref() == Some(&change.key))
        else {
            return;
        };
        match change.what {
            What::Minimized | What::Restored => {
                let minimized = change.what == What::Minimized;
                log::info!(
                    "live: the window is {}",
                    if minimized { "minimized" } else { "restored" }
                );
                self.live_set_minimized(minimized);
                self.view_changed(Consumer::Live);
            }
            What::Gone => self.screen_gone(Consumer::Live),
            What::Missing => self.screen_missing(Consumer::Live),
            What::Reopened { number } => {
                held.number = number;
                self.view_changed(Consumer::Live);
            }
            What::Back => {
                log::info!("live: {:?} back", held.target);
                self.view_changed(Consumer::Live);
            }
        }
    }

    /// The source gives frames (or played long enough without one): Start or Go live comes
    /// again.
    fn screen_ready(&mut self, consumer: Consumer) {
        let Some(held) = self.held_slot(consumer).as_mut() else {
            return;
        };
        held.stage = Stage::Ready;
        let out = held.video();
        log::info!(
            "{}: {:?} ready at {}x{}@{}",
            who(consumer),
            held.target,
            out.width,
            out.height,
            out.fps
        );
        match consumer {
            Consumer::Recording => self.start_recording(),
            Consumer::Live => self.live_source_ready(),
        }
    }

    /// An event of the portal session `serial` (Linux), the recording's or the live's.
    pub(super) fn cast_event(&mut self, serial: u64, event: CastEvent) {
        let Some(consumer) = [Consumer::Recording, Consumer::Live].into_iter().find(|&consumer| {
            self.held(consumer)
                .is_some_and(|held| held.cast.is_some() && held.cast_serial == serial)
        }) else {
            log::debug!("screens: {event:?} of an old portal session left out");
            return;
        };
        let who = who(consumer);
        match event {
            CastEvent::Started { cast, token } => {
                log::info!(
                    "{who}: the portal shares {:?} node {} ({}x{})",
                    cast.kind,
                    cast.node,
                    cast.width,
                    cast.height
                );
                if let (Some(token), Some(held)) = (&token, self.held_slot(consumer).as_mut()) {
                    held.token.clone_from(token);
                }
                if let Some(token) = token {
                    self.store.update(|s| match consumer {
                        Consumer::Recording => s.recording.portal_token = token,
                        Consumer::Live => s.live.portal_token = token,
                    });
                }
                let (number, proxy) = (self.sources.next_number(), self.proxy.clone());
                if let Some(held) = self.held_slot(consumer).as_mut() {
                    held.stream_from(cast, number, &proxy);
                }
            }
            CastEvent::Cancelled => {
                log::info!("{who}: the portal's picker was closed");
                match consumer {
                    Consumer::Recording => self.release_screen(),
                    Consumer::Live => self.cancel_live_wait(),
                }
            }
            CastEvent::Closed => {
                if let Some(held) = self.held_slot(consumer).as_mut() {
                    held.cast_ended = true;
                }
                self.screen_gone(consumer);
            }
            CastEvent::Unavailable => {
                log::warn!("{who}: no screen sharing portal");
                self.screen_not_ready(consumer);
            }
            CastEvent::Failed(text) => {
                log::warn!("{who}: the portal failed: {text}");
                self.screen_not_ready(consumer);
            }
        }
    }

    /// The hub's window checks and missing screens, and Start's and Go live's limits (from
    /// `about_to_wait`).
    pub(super) fn tick_screen(&mut self, now: Instant) {
        for change in self.screens.tick(now) {
            self.screen_changed(change);
        }
        for consumer in [Consumer::Recording, Consumer::Live] {
            let Some(held) = self.held(consumer) else {
                continue;
            };
            let minimized = held
                .target
                .key()
                .and_then(|key| self.screens.seen(&key))
                .is_some_and(|seen| seen.window == WindowState::Minimized);
            match held.stage {
                // The full-rate capture gives a minimized window no picture, so no `Playing`:
                // it starts at its restored size without one (hardening FR-010).
                Stage::Opening(_) if minimized => {
                    log::info!(
                        "{}: {:?} minimized; starting without its picture",
                        who(consumer),
                        held.target
                    );
                    self.screen_ready(consumer);
                }
                Stage::Opening(at) if now >= at => {
                    log::warn!("{}: {:?} did not play within {OPEN_WAIT:?}", who(consumer), held.target);
                    self.screen_not_ready(consumer);
                }
                Stage::Framing(at) if now >= at => {
                    log::info!(
                        "{}: no frame within {FRAME_WAIT:?}; starting without one",
                        who(consumer)
                    );
                    self.screen_ready(consumer);
                }
                _ => {}
            }
        }
    }

    /// Starts or stops **View in preview** on the screen, window or cast `consumer` holds.
    pub(super) fn view_screen(&mut self, consumer: Consumer, sink: Option<ViewSink>) {
        // The field itself, not `held_slot`: the hub is borrowed beside it.
        let held = match consumer {
            Consumer::Recording => &mut self.recordings.screen,
            Consumer::Live => &mut self.lives.screen,
        };
        let Some(held) = held else {
            return;
        };
        match (held.target.key(), sink) {
            (Some(key), Some(sink)) => {
                self.screens.tap(&key, consumer, Slot::View, OnBuffer::View(sink));
            }
            (Some(key), None) => self.screens.untap(&key, consumer, Slot::View),
            (None, sink) => held.set_view(sink),
        }
    }

    /// What **View in preview** shows of the screen, window or cast `consumer` holds (recording
    /// FR-015, direct link FR-004): its session's frames, or its minimized or missing state
    /// (FR-013, FR-013a), and its shown name.
    pub(super) fn screen_viewed(&self, consumer: Consumer) -> Option<(Viewed, ShownName)> {
        let held = self.held(consumer)?;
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
        let limit = |consumer| {
            self.held(consumer).and_then(|held| match held.stage {
                Stage::Opening(at) | Stage::Framing(at) => Some(at),
                Stage::Casting | Stage::Ready => None,
            })
        };
        [limit(Consumer::Recording), limit(Consumer::Live), self.screens.wake()]
            .into_iter()
            .flatten()
            .min()
    }
}

/// The source's own rate once its session, opened at `asked`, plays at `plays` (0: not told). A
/// session opened below the source's rate tells the rate it was asked for, which says nothing of
/// the source: Resolution and FPS still start from `own` (FR-010).
fn own_fps(own: u32, asked: u32, plays: u32) -> u32 {
    if plays == 0 || (plays == asked && asked < own) {
        own
    } else {
        plays
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_opened_at_a_lower_rate_keeps_the_sources_own() {
        // A 144 Hz screen at the 60 FPS chosen: 120 and Native are still above it.
        assert_eq!(own_fps(144, 60, 60), 144);
        assert_eq!(own_fps(144, 144, 144), 144);
        // The portal tells the rate only once it plays.
        assert_eq!(own_fps(60, 60, 144), 144);
        assert_eq!(own_fps(60, 30, 144), 144);
        assert_eq!(own_fps(144, 144, 60), 60);
        assert_eq!(own_fps(144, 60, 0), 144);
    }

    /// A still screen gives one frame, before the recorder exists: the recording starts with it.
    #[test]
    fn a_recording_of_a_still_screen_starts_with_the_frame_that_came_before_it() {
        gst::init().unwrap();
        let held = HeldScreen::new(
            Target::Portal,
            ShownName::Screen,
            (320, 180, 30),
            InputMemory::System,
            (None, None),
        );
        let frame = gst::Buffer::from_slice(vec![128u8; 320 * 180 * 3 / 2]);
        held.on_buffer()(frame, Instant::now());

        let folder = tempfile::tempdir().unwrap();
        let plan = record::pipeline::Plan {
            output: record::pipeline::Output::File(folder.path().join("still.mp4")),
            tracks: record::pipeline::Tracks::Separate,
            audio_kbps: record::pipeline::RECORDING_AUDIO_KBPS,
            width: 320,
            height: 180,
            fps: 30,
            input_size: None,
            input_format: capture::PixelFormat::Nv12,
            input_memory: InputMemory::System,
            input_range: capture::Range::Limited,
            input_matrix: None,
            encoder: record::encoders::Encoder {
                codec: record::encoders::Codec::H264,
                element: "x264enc",
                vendor: record::encoders::Vendor::Software,
            },
            bitrate_kbps: 1000,
            live: false,
            sources: Vec::new(),
        };
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let recorder = Recorder::start(plan, move |event| {
            let _ = sender.lock().unwrap().send(event);
        })
        .unwrap();
        held.sink().feed(recorder.video());
        assert_eq!(
            events.recv_timeout(recording::START_LIMIT).unwrap(),
            record::pipeline::RecordEvent::Started
        );
    }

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
