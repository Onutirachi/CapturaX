use std::time::{Instant, SystemTime};

use capture::{DeviceError, Matrix, PixelFormat};

use super::*;
use crate::core::Os;

const CARD: &str = "v4l2:card";
const NATIVE: Native = Native { height: 1080, fps: 60 };

struct Run {
    source: DeviceSource,
    now: Instant,
}

impl Run {
    fn new() -> Self {
        Self {
            source: DeviceSource::default(),
            now: Instant::now(),
        }
    }

    fn handle(&mut self, event: Event) -> Outs {
        let facts = Facts::default();
        let settings = settings::Settings::default();
        let ctx = Ctx {
            now: self.now,
            wall: SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: Os::Windows,
        };
        self.source.handle(event, &ctx)
    }

    fn hold(&mut self, consumer: Consumer, native: Option<Native>) -> Outs {
        self.handle(Event::Held {
            consumer,
            id: CARD.into(),
            native,
        })
    }

    fn session(&mut self, event: SessionEvent, plays: bool, recording: bool) -> Outs {
        self.handle(Event::Session {
            device: Some(CARD.into()),
            event,
            plays,
            recording,
            preview: None,
        })
    }

    fn held(&self, consumer: Consumer) -> Option<Hold> {
        let mut facts = Facts::default();
        self.source.publish(&mut facts);
        facts.device_source.get(consumer).cloned()
    }
}

fn playing() -> SessionEvent {
    SessionEvent::Playing {
        format: PixelFormat::Nv12,
        matrix: Matrix::Bt709,
    }
}

fn changed(consumer: Consumer, change: Change) -> Out<Command, NoEdit> {
    Out::Tell(Note::HeldDeviceChanged(consumer, change))
}

#[test]
fn a_device_that_plays_is_held_ready_and_the_preview_locks() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        let outs = run.hold(consumer, Some(NATIVE));
        assert_eq!(outs, [Out::Tell(Note::DeviceHeld(consumer, Some(CARD.into())))]);
        let held = run.held(consumer).expect("held");
        assert_eq!((held.waiting, held.missing, held.native), (None, false, NATIVE));
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_that_opens_is_waited_for_and_goes_on_when_it_plays() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, None);
        assert_eq!(
            run.held(consumer).and_then(|held| held.waiting),
            Some(run.now + START_WAIT)
        );
        assert_eq!(run.source.next_wake(), Some(run.now + START_WAIT));
        // The hub has no format and range yet: still waiting; a first frame changes nothing.
        assert!(run.session(playing(), false, false).is_empty());
        assert!(run.session(SessionEvent::FirstFrame, true, false).is_empty());
        assert_eq!(
            run.session(SessionEvent::Range(Range::Limited), true, false),
            [changed(consumer, Change::Plays)]
        );
        assert_eq!(run.held(consumer).and_then(|held| held.waiting), None);
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_that_fails_or_does_not_play_in_time_is_refused_recording_first() {
    let mut run = Run::new();
    run.hold(Consumer::Live, None);
    run.hold(Consumer::Recording, None);
    let error = SessionEvent::Error(DeviceError::InUse);
    assert_eq!(
        run.session(error, false, false),
        [
            changed(Consumer::Recording, Change::Failed),
            changed(Consumer::Live, Change::Failed)
        ]
    );

    let mut run = Run::new();
    run.hold(Consumer::Live, None);
    run.hold(Consumer::Recording, None);
    assert!(run.handle(Event::Tick).is_empty());
    run.now += START_WAIT;
    assert_eq!(
        run.handle(Event::Tick),
        [
            changed(Consumer::Recording, Change::Failed),
            changed(Consumer::Live, Change::Failed)
        ]
    );
    // It keeps waiting until the consumer lets it go, as on `main`.
    assert!(run.held(Consumer::Recording).is_some_and(|held| held.waiting.is_some()));
}

#[test]
fn a_released_device_leaves_the_hub_and_tells_the_preview_once() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, Some(NATIVE));
        assert_eq!(
            run.handle(Event::Release(consumer)),
            [
                Out::Do(Command::Release {
                    consumer,
                    id: CARD.into()
                }),
                Out::Tell(Note::DeviceHeld(consumer, None))
            ]
        );
        assert_eq!(run.held(consumer), None);
        assert!(run.handle(Event::Release(consumer)).is_empty());
    }
}

#[test]
fn another_device_replaces_the_hold() {
    let mut run = Run::new();
    run.hold(Consumer::Live, Some(NATIVE));
    run.handle(Event::Held {
        consumer: Consumer::Live,
        id: "v4l2:cam".into(),
        native: None,
    });
    let held = run.held(Consumer::Live).expect("held");
    assert_eq!(
        (held.id.as_str(), held.native),
        ("v4l2:cam", Native { height: 0, fps: 0 })
    );
}

#[test]
fn the_range_in_use_reaches_the_consumer_once_it_plays() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, Some(NATIVE));
        assert_eq!(
            run.session(SessionEvent::Range(Range::Full), true, false),
            [changed(consumer, Change::Range(Range::Full))]
        );
    }
}

#[test]
fn the_live_follows_a_missing_device_and_its_return() {
    let mut run = Run::new();
    run.hold(Consumer::Live, Some(NATIVE));
    let lost = SessionEvent::Error(DeviceError::Gone);
    assert_eq!(
        run.session(lost.clone(), true, false),
        [changed(Consumer::Live, Change::Missing)]
    );
    assert!(run.held(Consumer::Live).is_some_and(|held| held.missing));
    // Only the first error and the first frame after it count.
    assert!(run.session(lost, true, false).is_empty());
    assert_eq!(
        run.session(SessionEvent::FirstFrame, true, false),
        [changed(Consumer::Live, Change::Back)]
    );
    assert!(run.session(SessionEvent::FirstFrame, true, false).is_empty());
}

#[test]
fn the_recording_follows_a_missing_device_only_while_it_records() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, Some(NATIVE));
    let lost = SessionEvent::Error(DeviceError::Gone);
    assert!(run.session(lost.clone(), true, false).is_empty());
    assert_eq!(
        run.session(lost, true, true),
        [changed(Consumer::Recording, Change::Missing)]
    );
    assert!(run.session(SessionEvent::FirstFrame, true, false).is_empty());
    assert_eq!(
        run.session(SessionEvent::FirstFrame, true, true),
        [changed(Consumer::Recording, Change::Back)]
    );
}

#[test]
fn preparing_again_forgets_a_missing_device_for_the_live_only() {
    // #10c: kept as on `main` (FR-001).
    let mut run = Run::new();
    run.hold(Consumer::Recording, Some(NATIVE));
    run.hold(Consumer::Live, Some(NATIVE));
    run.session(SessionEvent::Error(DeviceError::Gone), true, true);
    run.hold(Consumer::Recording, Some(NATIVE));
    run.hold(Consumer::Live, Some(NATIVE));
    assert!(run.held(Consumer::Recording).is_some_and(|held| held.missing));
    assert!(run.held(Consumer::Live).is_some_and(|held| !held.missing));
}

#[test]
fn a_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry() {
    // Research R8 case 1.
    let mut run = Run::new();
    run.hold(Consumer::Recording, Some(NATIVE));
    run.hold(Consumer::Live, Some(NATIVE));
    let event = SessionEvent::Error(DeviceError::NoSignal);
    let outs = run.handle(Event::Session {
        device: Some(CARD.into()),
        event: event.clone(),
        plays: true,
        recording: true,
        preview: Some(7),
    });
    assert_eq!(
        outs,
        [
            changed(Consumer::Recording, Change::Missing),
            changed(Consumer::Live, Change::Missing),
            Out::Tell(Note::PreviewSessionEvent { session: 7, event }),
            Out::Tell(Note::DeviceSignalLost(CARD.into())),
        ]
    );
}

#[test]
fn a_session_no_one_holds_reaches_only_the_preview() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, Some(NATIVE));
    let outs = run.handle(Event::Session {
        device: Some("v4l2:other".into()),
        event: SessionEvent::FirstFrame,
        plays: true,
        recording: true,
        preview: Some(3),
    });
    assert_eq!(
        outs,
        [Out::Tell(Note::PreviewSessionEvent {
            session: 3,
            event: SessionEvent::FirstFrame
        })]
    );
    // A closed session: no device; No signal is not retried without one.
    let outs = run.handle(Event::Session {
        device: None,
        event: SessionEvent::Error(DeviceError::NoSignal),
        plays: false,
        recording: true,
        preview: None,
    });
    assert!(outs.is_empty());
}

#[test]
fn a_lost_signal_is_retried_by_the_executor() {
    let mut run = Run::new();
    assert_eq!(
        run.handle(Event::RetrySignal(CARD.into())),
        [Out::Do(Command::RetrySignal(CARD.into()))]
    );
}

#[test]
fn a_built_pipeline_is_fed_by_the_device_held_and_unfed_by_an_apply() {
    let mut run = Run::new();
    assert!(run.handle(Event::Feed(Consumer::Live)).is_empty());
    run.hold(Consumer::Live, Some(NATIVE));
    assert_eq!(
        run.handle(Event::Feed(Consumer::Live)),
        [Out::Do(Command::Tap {
            consumer: Consumer::Live,
            id: CARD.into()
        })]
    );
    assert_eq!(
        run.handle(Event::Unfeed(Consumer::Live)),
        [Out::Do(Command::Untap {
            consumer: Consumer::Live,
            id: CARD.into()
        })]
    );
    assert!(run.handle(Event::Feed(Consumer::Recording)).is_empty());
}
