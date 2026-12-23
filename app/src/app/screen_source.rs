//! The recording's and the live's side of the screen source (recording T040, direct link T046),
//! until they move (plan steps 9 and 10): which screen, window or portal cast each holds and at
//! which size, and what each does when it is ready, fails, closes, goes missing, comes back or is
//! minimized. The holds, the waits and the session's events are the `screen_source` feature's
//! (app/src/features/screen_source/); its handles and the screen hub's calls its executor's.
//!
//! The source is held from Start until the recording stops, from Go live until the live ends, as a
//! session scaled with borders into the plan's fixed size (recording FR-012); a tap of depth 2 feeds
//! the recorder's or the live's video feeder once it exists. A session the recording opened at
//! another size is the live's source, scaled in the live's pipeline (direct link research R10);
//! minimized and restored reach the live's pages, a closed window ends the live, a missing screen
//! holds the last frame; on Linux the live has its own cast from its own token.

use std::time::Instant;

use super::App;
use super::device_source::Prepared;
use crate::features::live::logic as live;
use crate::features::recording::logic::{self as recording, Event, Refusal, ShownName, VideoChoice};
use crate::features::screen_source::logic::{Change, Event as ScreenEvent, Hold, PORTAL_SIZE, Stage, Target};
use crate::features::view::ViewSink;
use crate::features::view::logic::{Shows, Viewed};
use crate::panels::Panel;
use crate::services::cast::OpenCast;
use crate::services::screens::{self, Consumer, WindowState};
use record::pipeline::InputMemory;

/// The panel whose Source category chooses the consumer's source.
fn panel(consumer: Consumer) -> Panel {
    match consumer {
        Consumer::Recording => Panel::Record,
        Consumer::Live => Panel::Stream,
    }
}

/// What `choice` asks for, narrowed by the Resolution and FPS `choices`: the hold of its source, with
/// its shown name and where its frames are, and its listed size and rate; none for a device.
/// `screens` is the list just read.
fn asked(
    choice: &VideoChoice,
    screens: &[platform::capture::Screen],
    title_bar: bool,
    choices: (Option<u32>, Option<u32>),
) -> Option<(Hold, (u32, u32, u32))> {
    let (target, name, own, memory) = match choice {
        VideoChoice::Device => return None,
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
    Some((Hold::new(target, name, own, memory, choices), own))
}

impl App {
    /// The screen, window or cast `consumer` holds, as the screen source publishes it.
    pub(super) fn screen_hold(&self, consumer: Consumer) -> Option<&Hold> {
        self.router.facts().screen_source.get(consumer)
    }

    /// Whether the recording or the live runs (or ends): a source lost while idle is only let go.
    fn screen_runs(&self, consumer: Consumer) -> bool {
        match consumer {
            Consumer::Recording => !self.recording().is_idle(),
            Consumer::Live => !self.live().machine.is_idle(),
        }
    }

    /// The source-attach hook's video for a screen, window or portal cast: held for `consumer`
    /// (the recording, or the live: direct link T046); `Ready` once it gives frames (or plays
    /// without one for `FRAME_WAIT`), `Waiting` until then. `screens` is the list just read. A
    /// portal cast is the panel's stream when its Screen or window tab shows the card, else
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
        let Some((mut hold, size)) = asked(&choice, screens, title_bar, choices) else {
            return Prepared::None;
        };
        if let Some(held) = self.screen_hold(consumer) {
            // Another pick in the live's picker since (Apply, FR-006); the recording's panel locks.
            let repicked = consumer == Consumer::Live && hold.target == Target::Portal && held.token != token;
            if held.target.same(&hold.target) && !repicked {
                if held.waiting() {
                    return Prepared::Waiting;
                }
                if consumer == Consumer::Live && self.reopen_live_screen(size, choices) {
                    return Prepared::Waiting;
                }
                return self
                    .screen_hold(consumer)
                    .map_or(Prepared::None, |held| Prepared::Ready(held.video()));
            }
            if repicked {
                // Closed, not handed back to the tab: the tab's stream is the new pick's.
                self.end_view(consumer);
                if let Some(old) = self.take_held_screen(consumer) {
                    old.close();
                }
            } else {
                self.release_screen(consumer);
            }
        }
        let who = consumer.name();
        hold.token.clone_from(&token);
        let out = hold.video();
        log::info!(
            "{who}: opening {:?} ({}x{}@{}) at {}x{}@{}",
            hold.target,
            hold.width,
            hold.height,
            hold.fps,
            out.width,
            out.height,
            out.fps
        );
        let now = Instant::now();
        let prepared = match hold.target.clone() {
            Target::Portal => {
                // The panel's Screen or window tab's stream, when it shows the card: no second
                // session.
                if let Some(open) = self.take_panel_cast(panel(consumer)) {
                    hold.cast_serial = Some(open.serial);
                    let stream = &open.stream;
                    let window = stream.kind == platform::screencast::CastKind::Window;
                    let name = recording::cast_name(stream.kind, &stream.name);
                    hold.stream_from(name, window, (stream.width, stream.height), now);
                    let io = self.features.screen_source_io();
                    io.begin(consumer);
                    io.take_cast(consumer, open);
                    let opened = io.open(
                        &mut self.screens,
                        &mut self.sources,
                        consumer,
                        None,
                        hold.size(),
                        &self.proxy,
                    );
                    hold.number = opened.unwrap_or(hold.number);
                    Prepared::Waiting
                } else if token.is_empty() {
                    return match consumer {
                        Consumer::Recording => {
                            // The picker is the tab's: the panel shows it instead of starting
                            // (FR-035).
                            log::info!("recording: no portal token; showing the Screen or window tab");
                            self.show_cast_tab();
                            Prepared::Waiting
                        }
                        Consumer::Live if self.live().machine.is_idle() && self.lives.from != live::GoFrom::Panel => {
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
                } else {
                    let serial = self.sources.next_number();
                    hold.cast_serial = Some(serial);
                    let io = self.features.screen_source_io();
                    io.begin(consumer);
                    io.start_cast(consumer, token, serial, &self.proxy);
                    Prepared::Waiting
                }
            }
            Target::Screen(source) => {
                let io = self.features.screen_source_io();
                io.begin(consumer);
                let acquired = io.acquire(&mut self.screens, consumer, &source, hold.size(), now);
                if hold.acquired(acquired, now) {
                    Prepared::Ready(hold.video())
                } else {
                    Prepared::Waiting
                }
            }
        };
        self.handle_now(
            ScreenEvent::Held {
                consumer,
                hold: Box::new(hold),
            }
            .into(),
        );
        prepared
    }

    /// The live's screen, window or cast with another Resolution or FPS (Apply, FR-006): opened
    /// again at its own `size` narrowed by `choices`, when the live alone holds it; a session the
    /// recording shares keeps its size and the live's pipeline scales it down (research R12).
    /// Whether it opens again.
    fn reopen_live_screen(&mut self, size: (u32, u32, u32), choices: (Option<u32>, Option<u32>)) -> bool {
        let Some(mut hold) = self.screen_hold(Consumer::Live).cloned() else {
            return false;
        };
        let key = hold.target.key();
        let alone = key.as_ref().is_none_or(|key| self.screens.alone(key, Consumer::Live));
        if !hold.reapply(size, choices, alone) {
            return false;
        }
        let opened = self.features.screen_source_io().open(
            &mut self.screens,
            &mut self.sources,
            Consumer::Live,
            key.as_ref(),
            hold.size(),
            &self.proxy,
        );
        hold.number = opened.unwrap_or(hold.number);
        hold.stage = Stage::Opening(Instant::now() + crate::features::screen_source::logic::OPEN_WAIT);
        self.handle_now(
            ScreenEvent::Held {
                consumer: Consumer::Live,
                hold: Box::new(hold),
            }
            .into(),
        );
        true
    }

    /// `consumer`'s screen session stops feeding its pipeline; it stays held (an Apply).
    pub(super) fn detach_screen(&mut self, consumer: Consumer) {
        self.features.screen_source_io().detach(consumer);
    }

    /// Whether the screen `consumer` holds left and is not back.
    pub(super) fn screen_missing(&self, consumer: Consumer) -> bool {
        self.screen_hold(consumer)
            .and_then(|held| held.target.key())
            .and_then(|key| self.screens.seen(&key))
            .is_some_and(|seen| seen.missing)
    }

    /// Whether Start or Go live waits for the screen, window or cast.
    pub(super) fn screen_waiting(&self, consumer: Consumer) -> bool {
        self.screen_hold(consumer).is_some_and(Hold::waiting)
    }

    /// The stats line's `src` for the screen, window or cast `consumer` holds (contracts/stats.md).
    pub(super) fn screen_kind(&self, consumer: Consumer) -> Option<&'static str> {
        Some(self.screen_hold(consumer)?.target.kind())
    }

    /// The stats line's tap drops of the session `consumer` holds (a screen's across its
    /// reopens).
    pub(super) fn screen_tap_dropped(&self, consumer: Consumer) -> Option<u64> {
        let key = self.screen_hold(consumer)?.target.key();
        Some(
            self.features
                .screen_source_ref()
                .tap_dropped(&self.screens, consumer, key.as_ref()),
        )
    }

    /// Feeds the recorder or the live `Recorder` just built for `consumer` (the live's at Go live
    /// and after an Apply); a window minimized already shows "Window minimized" on the live's
    /// pages (FR-007).
    pub(super) fn attach_screen(&mut self, consumer: Consumer) {
        let built = match consumer {
            Consumer::Recording => self.features.recording_ref().recorder().is_some(),
            Consumer::Live => self.live_recorder().is_some(),
        };
        if !built {
            return;
        }
        let Some(key) = self.screen_hold(consumer).map(|held| held.target.key()) else {
            if consumer == Consumer::Live {
                // A device after a minimized window (Apply).
                self.live_set_minimized(false);
            }
            return;
        };
        let recorder = match consumer {
            Consumer::Recording => self.features.recording_ref().recorder(),
            Consumer::Live => self.live_recorder(),
        };
        if let Some(recorder) = recorder {
            let io = self.features.screen_source_ref();
            io.feed(consumer, recorder, io.framed(&self.screens, consumer, key.as_ref()));
        }
        if consumer == Consumer::Live {
            let minimized = key
                .and_then(|key| self.screens.seen(&key))
                .is_some_and(|seen| seen.window == WindowState::Minimized);
            self.live_set_minimized(minimized);
        }
    }

    /// Takes `consumer`'s screen, window or cast out: its tap stops pushing, it leaves the hub,
    /// and a portal session still alive is returned.
    fn take_held_screen(&mut self, consumer: Consumer) -> Option<OpenCast> {
        let held = self.screen_hold(consumer)?.clone();
        log::info!("{}: {:?} released", consumer.name(), held.target);
        let open = self.features.screen_source_io().release(
            &mut self.screens,
            consumer,
            held.target.key().as_ref(),
            held.cast_serial,
            held.cast_ended,
        );
        self.handle_now(ScreenEvent::Released(consumer).into());
        open
    }

    /// Lets `consumer`'s session and cast go: before the recording's end of stream (the tap pushes
    /// nothing after it), at the live's end, and when a start does not go on. The end returns to
    /// the preview (direct link FR-004); the panel's tab keeps a portal session still alive while
    /// it shows.
    pub(super) fn release_screen(&mut self, consumer: Consumer) {
        if self.screen_hold(consumer).is_none() {
            return;
        }
        self.end_view(consumer);
        if self.screen_hold(consumer).is_none() {
            return;
        }
        if let Some(open) = self.take_held_screen(consumer) {
            self.give_back_cast(panel(consumer), open);
        }
        if consumer == Consumer::Live {
            self.lives.lower = None;
        }
    }

    /// `consumer` cannot have its source: "No source to record" or "No source to stream".
    fn screen_not_ready(&mut self, consumer: Consumer) {
        match consumer {
            Consumer::Recording => {
                self.release_screen(consumer);
                self.recording_event(Event::Start(Err(Refusal::NoSource)));
            }
            Consumer::Live => self.live_source_not_playing(),
        }
    }

    /// An event of screen session `number` (a screen's, a window's or a portal's).
    pub(super) fn screen_event(&mut self, number: u64, event: capture::ScreenEvent) {
        self.handle_now(ScreenEvent::Screen { number, event }.into());
    }

    /// An event of the portal session `serial` (Linux), the recording's or the live's: the
    /// executor keeps its stream, the screen source decides.
    pub(super) fn cast_event(&mut self, serial: u64, event: platform::screencast::CastEvent) {
        let Some(consumer) = self.router.facts().screen_source.by_serial(serial) else {
            log::debug!("screens: {event:?} of an old portal session left out");
            return;
        };
        let news = self.features.screen_source_io().cast(consumer, event);
        self.handle_now(ScreenEvent::Cast { serial, news }.into());
    }

    /// What changed for `consumer`'s held screen, window or cast (the screen source's
    /// `HeldScreenChanged`): Start or Go live goes on once it is ready or is refused; a closed
    /// window, the sharing's stop or a missing screen ends or holds what runs, and what shows in
    /// **View in preview** follows (recording FR-013, FR-013a, direct link FR-007).
    pub(super) fn held_screen_changed(&mut self, consumer: Consumer, change: Change) {
        if self.screen_hold(consumer).is_none() {
            return;
        }
        match change {
            Change::Ready => match consumer {
                Consumer::Recording => self.start_recording(),
                Consumer::Live => self.live_source_ready(),
            },
            Change::Failed => self.screen_not_ready(consumer),
            Change::Cancelled => match consumer {
                Consumer::Recording => self.release_screen(consumer),
                Consumer::Live => self.cancel_live_wait(),
            },
            Change::Closed | Change::Stopped | Change::Missing if !self.screen_runs(consumer) => {
                self.release_screen(consumer);
            }
            Change::Closed => match consumer {
                Consumer::Recording => self.recording_event(Event::WindowClosed),
                Consumer::Live => self.live_event(live::Event::WindowClosed),
            },
            Change::Stopped => match consumer {
                Consumer::Recording => self.recording_event(Event::SharingStopped),
                Consumer::Live => self.live_event(live::Event::SharingStopped),
            },
            Change::Missing => {
                if consumer == Consumer::Recording {
                    self.recording_event(Event::SourceMissing);
                }
                self.view_changed(consumer);
            }
            Change::Back => {
                if consumer == Consumer::Recording && self.recording().is_recording() {
                    self.recording_event(Event::SourceBack);
                }
                self.view_changed(consumer);
            }
            Change::Minimized(minimized) => {
                if consumer == Consumer::Live {
                    self.live_set_minimized(minimized);
                }
                self.view_changed(consumer);
            }
            Change::Reopened => self.view_changed(consumer),
        }
    }

    /// Starts or stops **View in preview** on the screen, window or cast `consumer` holds.
    pub(super) fn view_screen(&mut self, consumer: Consumer, sink: Option<ViewSink>) {
        let Some(key) = self.screen_hold(consumer).map(|held| held.target.key()) else {
            return;
        };
        self.features
            .screen_source_io()
            .view(&mut self.screens, consumer, key.as_ref(), sink);
    }

    /// What **View in preview** shows of the screen, window or cast `consumer` holds (recording
    /// FR-015, direct link FR-004): its session's frames, or its minimized or missing state
    /// (FR-013, FR-013a), and its shown name.
    pub(super) fn screen_viewed(&self, consumer: Consumer) -> Option<(Viewed, ShownName)> {
        let held = self.screen_hold(consumer)?;
        let shows = match held.target.key() {
            Some(key) => match self.screens.seen(&key) {
                None => Shows::Missing,
                Some(seen) if seen.missing => Shows::Missing,
                Some(seen) if seen.window == WindowState::Minimized => Shows::Minimized,
                Some(_) => Shows::Video,
            },
            None if !self.features.screen_source_ref().portal_open(consumer) => Shows::Missing,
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
}
