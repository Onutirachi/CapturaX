//! The audio inputs' decisions (recording data-model.md "Audio routing"): the [`hub`] decides
//! which stream each recording or live tap on an input takes its samples from, the preview's
//! session or a capture stream of its own, and when a capture stream opens, closes and opens
//! again. What it hears of the preview's session comes from the preview audio as notes; the taps
//! of the recording's and the live's pipelines start when the pipeline is built ([`Event::Feed`])
//! and go when it lets its sources go ([`Event::Unfeed`]), the pipeline's inputs read from the
//! pipelines service by the executor.
//!
//! System's and the apps' captures are the executor's (research R10, R11), but the logic says when
//! a failed one opens again, on the same tap (source fixes FR-002), and hands their `Closed` back.

pub mod hub;

use std::collections::BTreeMap;
use std::time::Instant;

use platform::{audio::AudioError, audio::AudioEvent, audio::CaptureEvent};

use hub::InputHub;
pub use hub::{Route, TapId};

use crate::core::backoff::Backoff;
use crate::core::{Ctx, Logic, NoEdit, Note, Out};
use crate::features::recording::logic::Recorded;
use crate::services::screens::Consumer;

/// An audio source a pipeline takes, by its number in the plan (`Recorder::audio`; recording
/// research R10 to R12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tapped {
    /// System, leaving out these apps (recording FR-019), through a capture of its own.
    System { exclude: Vec<String> },
    /// An app, by its key, through a capture of its own.
    App(String),
    /// An input, by its endpoint, through the hub: shared with the preview.
    Input(String),
}

impl Tapped {
    /// The taps of `sources`, numbered as the plan's audio sources; `exclude`: the apps System
    /// leaves out, read only when System is among them.
    pub fn all<'a>(
        sources: impl Iterator<Item = Recorded<'a>>,
        exclude: impl Fn() -> Vec<String>,
    ) -> Vec<(usize, Self)> {
        sources
            .map(|recorded| match recorded {
                Recorded::System => Self::System { exclude: exclude() },
                Recorded::Source(source) => match source.kind {
                    settings::AudioSourceKind::App => Self::App(source.id.clone()),
                    settings::AudioSourceKind::Input => Self::Input(source.id.clone()),
                },
            })
            .enumerate()
            .collect()
    }

    /// Summed from parts in the pipeline (`Recorded::parts`).
    pub fn parts(&self) -> bool {
        match self {
            Self::System { .. } => platform::audio::SYSTEM_IN_PARTS,
            Self::App(_) => true,
            Self::Input(_) => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An audio monitor's event (from the preview audio): a lost endpoint listed again opens again.
    Monitor(AudioEvent),
    /// A preview session's input was asked to open on `input` (a new session or a reopen of its
    /// input); None: the session has no input. Exclusive, a capture stream on it closes first.
    PreviewAsked { input: Option<String>, exclusive: bool },
    /// The preview session's input opened on this endpoint: its taps take the preview's samples.
    PreviewLive(String),
    /// The preview session's input failed: its taps open their own stream.
    PreviewLost,
    /// The preview's session was asked to close: the number of the one that still holds its input,
    /// None when it never opened (the router reads it from the audio service as the event is
    /// handled).
    PreviewClosing(Option<u64>),
    /// Preview session `number` reported `Closed`: the inputs waiting for its device go on.
    PreviewClosed(u64),
    /// `consumer`'s pipeline was built: each of its audio sources is tapped (the taps of a
    /// pipeline before let go first: an Apply's).
    Feed {
        consumer: Consumer,
        audio: Vec<(usize, Tapped)>,
    },
    /// `consumer` lets its sources go, or stops their feeding (an Apply): its taps go.
    Unfeed(Consumer),
    /// The executor started tap `tap` on input `endpoint` for a pipeline.
    TapAdded { tap: TapId, endpoint: String },
    /// The recording or the live stopped reading tap `tap`.
    TapRemoved(TapId),
    /// An event of capture stream `number`.
    Capture { number: u64, event: CaptureEvent },
    /// An event of the System or app capture of tap `tap` (its parts go to the tap directly).
    AppsCapture { tap: TapId, event: CaptureEvent },
    /// A capture's retry or a release wait is due.
    Tick,
    /// The app quits: every capture is asked to close (the preview audio's quit then waits for
    /// them, at most `CLOSE_WAIT`).
    Exiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Taps `consumer`'s pipeline's audio sources; a tap on an input is told back as
    /// [`Event::TapAdded`].
    Tap {
        consumer: Consumer,
        audio: Vec<(usize, Tapped)>,
    },
    /// Lets `consumer`'s taps go, each told back as [`Event::TapRemoved`].
    Untap(Consumer),
    /// Opens a capture-only stream on `endpoint`; its events carry `number`.
    Open { endpoint: String, number: u64 },
    /// Closes the capture stream `number` (its `Closed` comes later).
    Close { number: u64 },
    /// Moves a tap to `route`.
    Route { tap: TapId, route: Route },
    /// Capture stream `number` released its device.
    Released(u64),
    /// The System or app capture of tap `tap` released its device.
    AppsReleased(TapId),
    /// Opens the failed System or app capture of tap `tap` again, on the same tap: silence fills
    /// the gap.
    ReopenApps(TapId),
    /// Every System and app capture is asked to close, and every tap let go.
    Quit,
}

type Outs = Vec<Out<Command, NoEdit>>;

#[derive(Debug, Default)]
pub struct Inputs {
    hub: InputHub,
    /// The System and app captures that failed, by their tap (source fixes FR-002): tried with the
    /// inputs' steps, without a limit.
    apps_lost: BTreeMap<TapId, Backoff>,
}

impl Inputs {
    /// A capture stream's event: an error is the hub's, a `Closed` is handed back to the executor
    /// and may let a queued preview session open.
    fn capture(&mut self, number: u64, event: CaptureEvent, now: Instant) -> Outs {
        match event {
            CaptureEvent::Opened { format } => {
                log::info!("capture {number}: opened in {format}");
                self.hub.capture_opened(number);
                Vec::new()
            }
            CaptureEvent::Error(error) => {
                log::info!("capture {number}: {error:?}");
                done(self.hub.capture_error(number, &error, now))
            }
            CaptureEvent::Closed => vec![Out::Do(Command::Released(number)), Out::Tell(Note::AudioReleased)],
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => Vec::new(),
        }
    }

    /// A System or app capture's event: one that failed is tried again; its `Closed` is handed back
    /// to the executor, which may be an earlier capture's of the same tap.
    fn apps_capture(&mut self, tap: TapId, event: CaptureEvent, now: Instant) -> Outs {
        match event {
            CaptureEvent::Opened { format } => {
                log::info!("record tap {tap}: capture opened in {format}");
                self.apps_lost.remove(&tap);
            }
            CaptureEvent::Error(AudioError::Unsupported) => {
                log::warn!("record tap {tap}: capture not supported here; its track stays silent");
            }
            CaptureEvent::Error(error) => {
                log::warn!("record tap {tap}: capture failed ({error:?}); silence until it is back");
                self.apps_lost
                    .entry(tap)
                    .or_insert_with(|| Backoff::new(now, None))
                    .try_failed();
            }
            CaptureEvent::Closed => return vec![Out::Do(Command::AppsReleased(tap))],
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
        Vec::new()
    }
}

impl Inputs {
    /// The tries due now of the captures that failed.
    fn try_apps(&mut self, now: Instant) -> Outs {
        self.apps_lost
            .iter_mut()
            .filter_map(|(tap, backoff)| backoff.start_due(now).then_some(Out::Do(Command::ReopenApps(*tap))))
            .collect()
    }
}

/// The hub's commands, for the executor.
fn done(commands: Vec<Command>) -> Outs {
    commands.into_iter().map(Out::Do).collect()
}

impl Logic for Inputs {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        let now = ctx.now;
        let hub = &mut self.hub;
        match event {
            Event::Monitor(event) => done(hub.monitor(&event, now)),
            Event::PreviewAsked { input, exclusive } => done(hub.preview_asked(input.as_deref(), exclusive, now)),
            Event::PreviewLive(input) => done(hub.preview_live(&input, now)),
            Event::PreviewLost => done(hub.preview_lost(now)),
            Event::PreviewClosing(session) => done(hub.preview_closed(session, now)),
            Event::PreviewClosed(number) => done(hub.session_closed(number, now)),
            Event::Feed { consumer, audio } => vec![
                Out::Do(Command::Untap(consumer)),
                Out::Do(Command::Tap { consumer, audio }),
            ],
            Event::Unfeed(consumer) => vec![Out::Do(Command::Untap(consumer))],
            Event::TapAdded { tap, endpoint } => done(hub.add_tap(tap, &endpoint, now)),
            Event::TapRemoved(tap) => {
                self.apps_lost.remove(&tap);
                done(hub.remove_tap(tap, now))
            }
            Event::Capture { number, event } => self.capture(number, event, now),
            Event::AppsCapture { tap, event } => self.apps_capture(tap, event, now),
            Event::Tick => {
                let mut outs = if hub.next_wake().is_some_and(|at| now >= at) {
                    done(hub.tick(now))
                } else {
                    Vec::new()
                };
                outs.extend(self.try_apps(now));
                outs
            }
            Event::Exiting => {
                self.apps_lost.clear();
                let mut outs = done(hub.close_all());
                outs.push(Out::Do(Command::Quit));
                outs
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.hub
            .next_wake()
            .into_iter()
            .chain(self.apps_lost.values().filter_map(Backoff::next_try))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use platform::audio::{AudioError, Endpoint, Flow, Format, SampleFormat};
    use settings::Settings;

    use super::hub::RELEASE_WAIT;
    use super::*;
    use crate::core::{Facts, Os};

    const CARD: &str = "card";
    const MIC: &str = "mic";

    struct Run {
        inputs: Inputs,
        now: Instant,
    }

    impl Run {
        fn new() -> Self {
            Self {
                inputs: Inputs::default(),
                now: Instant::now(),
            }
        }

        fn send(&mut self, event: Event) -> Outs {
            let settings = Settings::default();
            let facts = Facts::default();
            let ctx = Ctx {
                now: self.now,
                wall: SystemTime::now(),
                settings: &settings,
                facts: &facts,
                os: Os::CURRENT,
            };
            self.inputs.handle(event, &ctx)
        }
    }

    fn endpoint(id: &str) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: id.into(),
            base_name: id.into(),
            flow: Flow::Input,
            link: None,
            format: None,
        }
    }

    fn listed() -> Event {
        Event::Monitor(AudioEvent::Listed {
            inputs: vec![endpoint(CARD), endpoint(MIC)],
            outputs: Vec::new(),
            default_output: None,
        })
    }

    fn tap(tap: TapId, endpoint: &str) -> Event {
        Event::TapAdded {
            tap,
            endpoint: endpoint.into(),
        }
    }

    fn open(endpoint: &str, number: u64) -> Out<Command, NoEdit> {
        Out::Do(Command::Open {
            endpoint: endpoint.into(),
            number,
        })
    }

    fn route(tap: TapId, route: Route) -> Out<Command, NoEdit> {
        Out::Do(Command::Route { tap, route })
    }

    fn close(number: u64) -> Out<Command, NoEdit> {
        Out::Do(Command::Close { number })
    }

    #[test]
    fn a_tap_on_an_input_opens_a_stream_and_its_removal_closes_it() {
        let mut run = Run::new();
        assert!(run.send(listed()).is_empty());
        assert_eq!(run.send(tap(4, MIC)), [open(MIC, 1), route(4, Route::Capture(1))]);
        assert_eq!(run.send(Event::TapRemoved(4)), [close(1)]);
    }

    #[test]
    fn a_built_pipeline_is_tapped_after_its_old_taps_go_and_let_go_at_its_release() {
        let mut run = Run::new();
        let audio = vec![
            (
                0,
                Tapped::System {
                    exclude: vec!["game".into()],
                },
            ),
            (1, Tapped::Input(MIC.into())),
        ];
        let fed = Event::Feed {
            consumer: Consumer::Live,
            audio: audio.clone(),
        };
        assert_eq!(
            run.send(fed),
            [
                Out::Do(Command::Untap(Consumer::Live)),
                Out::Do(Command::Tap {
                    consumer: Consumer::Live,
                    audio
                }),
            ]
        );
        assert_eq!(
            run.send(Event::Unfeed(Consumer::Recording)),
            [Out::Do(Command::Untap(Consumer::Recording))]
        );
    }

    #[test]
    fn the_taps_follow_the_sources_in_the_plan_s_order() {
        let source = |kind, id: &str| settings::AudioSource {
            kind,
            id: id.into(),
            name: id.into(),
            volume: 100,
        };
        let sources = [
            source(settings::AudioSourceKind::Input, MIC),
            source(settings::AudioSourceKind::App, "game.exe"),
        ];
        let recorded = std::iter::once(Recorded::System).chain(sources.iter().map(Recorded::Source));
        let tapped = Tapped::all(recorded, || vec!["chat.exe".into()]);
        assert_eq!(
            tapped,
            [
                (
                    0,
                    Tapped::System {
                        exclude: vec!["chat.exe".into()]
                    }
                ),
                (1, Tapped::Input(MIC.into())),
                (2, Tapped::App("game.exe".into())),
            ]
        );
        assert!(tapped[2].1.parts() && !tapped[1].1.parts());
    }

    #[test]
    fn the_preview_s_session_as_the_preview_audio_tells_it() {
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, CARD));
        // An exclusive ask takes the input from the stream before the session opens.
        let asked = Event::PreviewAsked {
            input: Some(CARD.into()),
            exclusive: true,
        };
        assert_eq!(run.send(asked), [close(1), route(1, Route::None)]);
        assert_eq!(run.send(Event::PreviewLive(CARD.into())), [route(1, Route::Preview)]);
        assert_eq!(
            run.send(Event::PreviewLost),
            [open(CARD, 2), route(1, Route::Capture(2))]
        );
    }

    #[test]
    fn a_closing_session_that_holds_its_input_is_waited_for() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::PreviewAsked {
            input: Some(CARD.into()),
            exclusive: false,
        });
        run.send(Event::PreviewLive(CARD.into()));
        run.send(tap(1, CARD));
        assert_eq!(run.send(Event::PreviewClosing(Some(7))), [route(1, Route::None)]);
        assert_eq!(run.inputs.next_wake(), Some(run.now + RELEASE_WAIT));
        assert_eq!(
            run.send(Event::PreviewClosed(7)),
            [open(CARD, 1), route(1, Route::Capture(1))]
        );
    }

    #[test]
    fn a_session_that_never_opened_holds_nothing() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::PreviewAsked {
            input: Some(CARD.into()),
            exclusive: false,
        });
        run.send(tap(1, CARD));
        assert_eq!(
            run.send(Event::PreviewClosing(None)),
            [open(CARD, 1), route(1, Route::Capture(1))]
        );
    }

    #[test]
    fn a_failed_stream_opens_again_on_its_ticks_until_it_opens() {
        let capture = |number, event| Event::Capture { number, event };
        let error = || CaptureEvent::Error(AudioError::Reset);
        let opened = CaptureEvent::Opened {
            format: Format::standard(48000, 2, SampleFormat::F32),
        };
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, MIC));
        assert_eq!(run.send(capture(1, error())), [close(1), route(1, Route::None)]);
        assert!(run.send(Event::Tick).is_empty(), "not due yet");
        run.now += Duration::from_secs(1);
        assert_eq!(run.send(Event::Tick), [open(MIC, 2), route(1, Route::Capture(2))]);
        run.send(capture(2, error()));
        assert_eq!(run.inputs.next_wake(), Some(run.now + Duration::from_secs(2)));
        run.now += Duration::from_secs(2);
        assert_eq!(run.send(Event::Tick), [open(MIC, 3), route(1, Route::Capture(3))]);
        assert!(run.send(capture(3, opened)).is_empty());
        assert_eq!(run.inputs.next_wake(), None);
        // It came back: the next failure starts at the first step.
        run.send(capture(3, error()));
        assert_eq!(run.inputs.next_wake(), Some(run.now + Duration::from_secs(1)));
    }

    #[test]
    fn a_stream_s_close_is_handed_back_and_may_let_a_preview_session_open() {
        let mut run = Run::new();
        let opened = Event::Capture {
            number: 1,
            event: CaptureEvent::Opened {
                format: Format::standard(48000, 2, SampleFormat::F32),
            },
        };
        assert!(run.send(opened).is_empty());
        let closed = Event::Capture {
            number: 1,
            event: CaptureEvent::Closed,
        };
        assert_eq!(
            run.send(closed),
            [Out::Do(Command::Released(1)), Out::Tell(Note::AudioReleased)]
        );
    }

    #[test]
    fn a_failed_apps_capture_opens_again_on_its_ticks_until_it_opens() {
        // Source fixes FR-002.
        let apps = |event| Event::AppsCapture { tap: 3, event };
        let failed = || apps(CaptureEvent::Error(AudioError::Failed("connection lost".into())));
        let opened = || {
            apps(CaptureEvent::Opened {
                format: Format::standard(48000, 2, SampleFormat::F32),
            })
        };
        let mut run = Run::new();
        let reopen = [Out::Do(Command::ReopenApps(3))];
        run.send(opened());
        assert_eq!(run.inputs.next_wake(), None);
        assert!(run.send(failed()).is_empty());
        assert!(run.send(Event::Tick).is_empty(), "not due yet");
        for wait in [1, 2, 5, 5] {
            assert_eq!(run.inputs.next_wake(), Some(run.now + Duration::from_secs(wait)));
            run.now += Duration::from_secs(wait);
            assert_eq!(run.send(Event::Tick), reopen);
            assert_eq!(run.inputs.next_wake(), None, "one try at a time");
            // The capture before it closes now; the try goes on.
            assert_eq!(
                run.send(apps(CaptureEvent::Closed)),
                [Out::Do(Command::AppsReleased(3))]
            );
            run.send(failed());
        }
        // Back; the next failure starts at the first step.
        run.send(opened());
        assert_eq!(run.inputs.next_wake(), None);
        run.send(failed());
        assert_eq!(run.inputs.next_wake(), Some(run.now + Duration::from_secs(1)));
    }

    #[test]
    fn a_failed_apps_capture_is_left_when_its_tap_goes_at_quit_or_when_unsupported() {
        let failed = |error| Event::AppsCapture {
            tap: 3,
            event: CaptureEvent::Error(error),
        };
        let mut run = Run::new();
        run.send(failed(AudioError::Unsupported));
        assert_eq!(run.inputs.next_wake(), None);
        run.send(failed(AudioError::Gone));
        assert!(run.send(Event::TapRemoved(3)).is_empty());
        assert_eq!(run.inputs.next_wake(), None);
        run.send(failed(AudioError::Gone));
        assert_eq!(run.send(Event::Exiting), [Out::Do(Command::Quit)]);
        assert_eq!(run.inputs.next_wake(), None);
    }

    #[test]
    fn an_apps_capture_s_close_is_handed_back() {
        let mut run = Run::new();
        let part = Event::AppsCapture {
            tap: 3,
            event: CaptureEvent::PartAdded(1),
        };
        assert!(run.send(part).is_empty());
        let closed = Event::AppsCapture {
            tap: 3,
            event: CaptureEvent::Closed,
        };
        assert_eq!(run.send(closed), [Out::Do(Command::AppsReleased(3))]);
    }

    #[test]
    fn the_quit_closes_every_stream_then_the_executor_s_captures() {
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, MIC));
        run.send(tap(2, CARD));
        assert_eq!(run.send(Event::Exiting), [close(1), close(2), Out::Do(Command::Quit)]);
    }

    #[test]
    fn an_input_lost_with_the_sound_service_is_back_once_it_is_listed() {
        // PipeWire restarts: the list goes, the stream fails, the list comes (source fixes FR-002).
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, MIC));
        run.send(Event::Monitor(AudioEvent::Removed(MIC.into())));
        run.send(Event::Capture {
            number: 1,
            event: CaptureEvent::Error(AudioError::Failed("connection lost".into())),
        });
        run.now += Duration::from_millis(1500);
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::Added(endpoint(MIC)))),
            [open(MIC, 2), route(1, Route::Capture(2))]
        );
    }

    #[test]
    fn a_lost_input_listed_again_opens_again() {
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, MIC));
        let gone = Event::Capture {
            number: 1,
            event: CaptureEvent::Error(AudioError::Gone),
        };
        run.send(gone);
        run.now += Duration::from_secs(5);
        assert_eq!(run.send(listed()), [open(MIC, 2), route(1, Route::Capture(2))]);
    }
}
