use std::time::{Instant, SystemTime};

use capture::{Matrix, PixelFormat};

use super::*;
use crate::core::Os;

const CARD: &str = "v4l2:card";
const NATIVE: Native = Native { height: 1080, fps: 60 };

struct Run {
    source: DeviceSource,
    now: Instant,
    /// The consumers whose wait changed, told as `SourceWaiting` (kept apart from the outs).
    waits: Vec<Consumer>,
}

impl Run {
    fn new() -> Self {
        Self {
            source: DeviceSource::default(),
            now: Instant::now(),
            waits: Vec::new(),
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
        let waits = &mut self.waits;
        self.source
            .handle(event, &ctx)
            .into_iter()
            .filter(|out| match out {
                Out::Tell(Note::SourceWaiting(consumer)) => {
                    waits.push(*consumer);
                    false
                }
                _ => true,
            })
            .collect()
    }

    /// The executor's answer to a hold: the card held, playing in 1080p60 or opening.
    fn hold(&mut self, consumer: Consumer, plays: bool) -> Outs {
        self.handle(Event::Held {
            consumer,
            id: CARD.into(),
            playing: plays.then(full_hd),
        })
    }

    fn session(&mut self, event: SessionEvent, plays: bool, recording: bool) -> Outs {
        self.handle(Event::Session {
            device: Some(CARD.into()),
            event,
            playing: plays.then(full_hd),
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

/// What the hub has of the card playing in 1080p60.
fn full_hd() -> Box<Playing> {
    Box::new(Playing {
        mode: Mode {
            width: 1920,
            height: 1080,
            fps: (60, 1),
            format: capture::mode::Format::Nv12,
        },
        format: PixelFormat::Nv12,
        matrix: Matrix::Bt709,
        range: Range::Limited,
    })
}

fn changed(consumer: Consumer, change: Change) -> Out<Command, NoEdit> {
    Out::Tell(Note::HeldDeviceChanged(consumer, change))
}

#[test]
fn a_hold_is_the_executor_s() {
    let device = Box::new(Device::described(CARD, "Card", vec![full_hd().mode]));
    let mut run = Run::new();
    let hold = |consumer| Event::Hold {
        consumer,
        device: device.clone(),
        mode: full_hd().mode,
        range: RangeChoice::Auto,
    };
    for consumer in CONSUMERS {
        assert_eq!(
            run.handle(hold(consumer)),
            [Out::Do(Command::Hold {
                consumer,
                device: device.clone(),
                mode: full_hd().mode,
                range: RangeChoice::Auto,
            })]
        );
        assert_eq!(run.held(consumer), None);
    }
}

#[test]
fn a_device_that_plays_is_held_ready_and_the_preview_locks() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        let outs = run.hold(consumer, true);
        assert_eq!(
            outs,
            [
                Out::Tell(Note::DeviceHeld(consumer, Some(CARD.into()))),
                changed(consumer, Change::Plays(full_hd()))
            ]
        );
        let held = run.held(consumer).expect("held");
        assert_eq!((held.waiting, held.missing, held.native), (None, false, NATIVE));
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_consumer_s_wait_beginning_and_ending_is_told() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        // Held and playing at once: no wait.
        run.hold(consumer, true);
        assert!(run.waits.is_empty());
        run.handle(Event::Release(consumer));
        // Held while it opens: the wait begins; it ends when it plays, once.
        run.hold(consumer, false);
        assert_eq!(run.waits, [consumer]);
        run.session(playing(), false, false);
        run.session(SessionEvent::Range(Range::Limited), true, false);
        assert_eq!(run.waits, [consumer, consumer]);
        // Released while it waits: the wait ends.
        run.hold(consumer, false);
        run.handle(Event::Release(consumer));
        assert_eq!(run.waits.len(), 4);
    }
}

#[test]
fn a_device_that_opens_is_waited_for_and_goes_on_when_it_plays() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, false);
        assert_eq!(
            run.held(consumer).map(|held| (held.waiting, held.native)),
            Some((Some(run.now + START_WAIT), Native { height: 0, fps: 0 }))
        );
        assert_eq!(run.source.next_wake(), Some(run.now + START_WAIT));
        // The hub has no format and range yet: still waiting; a first frame changes nothing.
        assert!(run.session(playing(), false, false).is_empty());
        assert!(run.session(SessionEvent::FirstFrame, true, false).is_empty());
        assert_eq!(
            run.session(SessionEvent::Range(Range::Limited), true, false),
            [changed(consumer, Change::Plays(full_hd()))]
        );
        assert_eq!(
            run.held(consumer).map(|held| (held.waiting, held.native)),
            Some((None, NATIVE))
        );
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_that_fails_or_does_not_play_in_time_is_refused_recording_first() {
    let mut run = Run::new();
    run.hold(Consumer::Live, false);
    run.hold(Consumer::Recording, false);
    let error = SessionEvent::Error(Failure::now(DeviceError::InUse, true));
    assert_eq!(
        run.session(error, false, false),
        [
            changed(Consumer::Recording, Change::Failed),
            changed(Consumer::Live, Change::Failed)
        ]
    );

    let mut run = Run::new();
    run.hold(Consumer::Live, false);
    run.hold(Consumer::Recording, false);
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
        run.hold(consumer, true);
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
    run.hold(Consumer::Live, true);
    run.handle(Event::Held {
        consumer: Consumer::Live,
        id: "v4l2:cam".into(),
        playing: None,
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
        run.hold(consumer, true);
        assert_eq!(
            run.session(SessionEvent::Range(Range::Full), true, false),
            [changed(consumer, Change::Range(Range::Full))]
        );
    }
}

#[test]
fn the_live_follows_a_missing_device_and_its_return() {
    let mut run = Run::new();
    run.hold(Consumer::Live, true);
    let lost = SessionEvent::Error(Failure::now(DeviceError::Gone, true));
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
    run.hold(Consumer::Recording, true);
    let lost = SessionEvent::Error(Failure::now(DeviceError::Gone, true));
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
    run.hold(Consumer::Recording, true);
    run.hold(Consumer::Live, true);
    run.session(SessionEvent::Error(Failure::now(DeviceError::Gone, true)), true, true);
    run.hold(Consumer::Recording, true);
    run.hold(Consumer::Live, true);
    assert!(run.held(Consumer::Recording).is_some_and(|held| held.missing));
    assert!(run.held(Consumer::Live).is_some_and(|held| !held.missing));
}

#[test]
fn a_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry() {
    // Research R8 case 1.
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.hold(Consumer::Live, true);
    let event = SessionEvent::Error(Failure::now(DeviceError::NoSignal, true));
    let outs = run.handle(Event::Session {
        device: Some(CARD.into()),
        event: event.clone(),
        playing: Some(full_hd()),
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
    run.hold(Consumer::Recording, true);
    let outs = run.handle(Event::Session {
        device: Some("v4l2:other".into()),
        event: SessionEvent::FirstFrame,
        playing: Some(full_hd()),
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
        event: SessionEvent::Error(Failure::now(DeviceError::NoSignal, true)),
        playing: None,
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
    run.hold(Consumer::Live, true);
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
