//! The audio inputs' decisions (recording data-model.md "Audio routing"): the [`hub`] decides
//! which stream each recording or live tap on an input takes its samples from, the preview's
//! session or a capture stream of its own, and when a capture stream opens, closes and opens
//! again. What it hears of the preview's session comes from the preview audio as notes; the taps
//! come from the recording and the live (through `App` until they move, plan steps 9 and 10).
//!
//! System's and the apps' captures are the executor's alone (research R10, R11): the logic only
//! logs their events and hands their `Closed` back.

pub mod hub;

use std::time::Instant;

use platform::{audio::AudioEvent, audio::CaptureEvent};

use hub::InputHub;
pub use hub::{Route, TapId};

use crate::core::{Ctx, Logic, NoEdit, Note, Out};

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
    /// The recording or the live started tap `tap` on input `endpoint`.
    TapAdded { tap: TapId, endpoint: String },
    /// The recording or the live stopped reading tap `tap` (one on an input).
    TapRemoved(TapId),
    /// An event of capture stream `number`.
    Capture { number: u64, event: CaptureEvent },
    /// An event of the System or app capture of tap `tap` (its parts go to the tap directly).
    AppsCapture { tap: TapId, event: CaptureEvent },
    /// A capture stream's retry or a release wait is due.
    Tick,
    /// The app quits: every capture is asked to close (the preview audio's quit then waits for
    /// them, at most `CLOSE_WAIT`).
    Exiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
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
    /// Every System and app capture is asked to close, and every tap let go.
    Quit,
}

type Outs = Vec<Out<Command, NoEdit>>;

#[derive(Debug, Default)]
pub struct Inputs {
    hub: InputHub,
}

impl Inputs {
    /// A capture stream's event: an error is the hub's, a `Closed` is handed back to the executor
    /// and may let a queued preview session open.
    fn capture(&mut self, number: u64, event: CaptureEvent, now: Instant) -> Outs {
        match event {
            CaptureEvent::Opened { format } => {
                log::info!("capture {number}: opened in {format}");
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

    /// A System or app capture's event: logged; its `Closed` is handed back to the executor.
    fn apps_capture(tap: TapId, event: CaptureEvent) -> Outs {
        match event {
            CaptureEvent::Opened { format } => log::info!("record tap {tap}: capture opened in {format}"),
            CaptureEvent::Error(error) => {
                log::warn!("record tap {tap}: capture failed ({error:?}); its track stays silent");
            }
            CaptureEvent::Closed => return vec![Out::Do(Command::AppsReleased(tap))],
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
        Vec::new()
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
            Event::TapAdded { tap, endpoint } => done(hub.add_tap(tap, &endpoint, now)),
            Event::TapRemoved(tap) => done(hub.remove_tap(tap, now)),
            Event::Capture { number, event } => self.capture(number, event, now),
            Event::AppsCapture { tap, event } => Self::apps_capture(tap, event),
            Event::Tick => {
                if hub.next_wake().is_some_and(|at| now >= at) {
                    done(hub.tick(now))
                } else {
                    Vec::new()
                }
            }
            Event::Exiting => {
                let mut outs = done(hub.close_all());
                outs.push(Out::Do(Command::Quit));
                outs
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.hub.next_wake()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use platform::audio::{AudioError, Endpoint, Flow, Format, SampleFormat};
    use settings::Settings;

    use super::hub::{RELEASE_WAIT, RETRY};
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
    fn a_failed_stream_opens_again_on_its_tick() {
        let mut run = Run::new();
        run.send(listed());
        run.send(tap(1, MIC));
        let failed = Event::Capture {
            number: 1,
            event: CaptureEvent::Error(AudioError::InUse),
        };
        assert_eq!(run.send(failed), [close(1), route(1, Route::None)]);
        assert!(run.send(Event::Tick).is_empty(), "not due yet");
        run.now += RETRY;
        assert_eq!(run.send(Event::Tick), [open(MIC, 2), route(1, Route::Capture(2))]);
        assert_eq!(run.inputs.next_wake(), None);
    }

    #[test]
    fn a_stream_s_close_is_handed_back_and_may_let_a_preview_session_open() {
        let mut run = Run::new();
        let opened = Event::Capture {
            number: 1,
            event: CaptureEvent::Opened {
                format: Format {
                    rate: 48000,
                    channels: 2,
                    sample: SampleFormat::F32,
                },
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
    fn an_apps_capture_s_close_is_handed_back_and_its_failure_only_logged() {
        let mut run = Run::new();
        let failed = Event::AppsCapture {
            tap: 3,
            event: CaptureEvent::Error(AudioError::Gone),
        };
        assert!(run.send(failed).is_empty());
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
