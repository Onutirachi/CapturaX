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
    /// When [`Self::tries`] heard the preview's time was over, in seconds from its start.
    gave_up: Vec<f64>,
    /// The preview still shows No signal as its session's events come.
    after_signal: bool,
}

impl Run {
    fn new() -> Self {
        Self {
            source: DeviceSource::default(),
            now: Instant::now(),
            waits: Vec::new(),
            gave_up: Vec::new(),
            after_signal: false,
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
            lost: false,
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
            manual_only: false,
        },
        format: PixelFormat::Nv12,
        matrix: Matrix::Bt709,
        range: Range::Limited,
    })
}

fn previewed(session: u64) -> Previewed {
    Previewed {
        session,
        after_signal: false,
    }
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
        color: ColorChoice::default(),
    };
    for consumer in CONSUMERS {
        assert_eq!(
            run.handle(hold(consumer)),
            [Out::Do(Command::Hold {
                consumer,
                device: device.clone(),
                mode: full_hd().mode,
                color: ColorChoice::default(),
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
        lost: false,
        playing: None,
    });
    let held = run.held(Consumer::Live).expect("held");
    assert_eq!(
        (held.id.as_str(), held.native),
        ("v4l2:cam", Native { height: 0, fps: 0 })
    );
}

#[test]
fn the_color_in_use_reaches_the_consumer_once_it_plays() {
    // What the hub has after each event: both halves go, whichever changed.
    for (event, matrix, range) in [
        (SessionEvent::Range(Range::Full), Matrix::Bt709, Range::Full),
        (SessionEvent::Matrix(Matrix::Bt601), Matrix::Bt601, Range::Limited),
    ] {
        for consumer in CONSUMERS {
            let mut run = Run::new();
            run.hold(consumer, true);
            let playing = Playing {
                matrix,
                range,
                ..*full_hd()
            };
            let outs = run.handle(Event::Session {
                device: Some(CARD.into()),
                event: event.clone(),
                playing: Some(Box::new(playing)),
                recording: false,
                preview: None,
            });
            assert_eq!(outs, [changed(consumer, Change::Color(matrix, range))]);
        }
    }
}

#[test]
fn the_live_follows_a_missing_device_and_its_return() {
    let mut run = Run::new();
    run.hold(Consumer::Live, true);
    let failure = Failure::now(DeviceError::Gone, true);
    let at = failure.at;
    let lost = SessionEvent::Error(failure);
    run.now += secs(0.9);
    assert_eq!(
        run.session(lost.clone(), true, false),
        [changed(Consumer::Live, Change::Missing(at))]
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
    let failure = Failure::now(DeviceError::Gone, true);
    let at = failure.at;
    let lost = SessionEvent::Error(failure);
    run.now += secs(0.9);
    assert!(run.session(lost.clone(), true, false).is_empty());
    assert_eq!(
        run.session(lost, true, true),
        [changed(Consumer::Recording, Change::Missing(at))]
    );
    assert!(run.session(SessionEvent::FirstFrame, true, false).is_empty());
    assert_eq!(
        run.session(SessionEvent::FirstFrame, true, true),
        [changed(Consumer::Recording, Change::Back)]
    );
}

#[test]
fn a_device_prepared_again_is_missing_only_while_the_hub_has_it_lost() {
    // Reliability FR-024: one rule for the recording and the live, whatever they remember.
    for consumer in CONSUMERS {
        for remembered in [false, true] {
            for lost in [false, true] {
                let mut run = Run::new();
                run.hold(consumer, true);
                if remembered {
                    run.session(SessionEvent::Error(Failure::now(DeviceError::Gone, true)), true, true);
                }
                assert_eq!(run.held(consumer).map(|held| held.missing), Some(remembered));
                run.handle(Event::Held {
                    consumer,
                    id: CARD.into(),
                    lost,
                    playing: None,
                });
                assert_eq!(
                    run.held(consumer).map(|held| held.missing),
                    Some(lost),
                    "{consumer:?}, remembered {remembered}"
                );
            }
        }
    }
}

#[test]
fn a_device_prepared_while_lost_is_present_once_it_plays() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.handle(Event::Held {
            consumer,
            id: CARD.into(),
            lost: true,
            playing: None,
        });
        assert!(run.held(consumer).is_some_and(|held| held.missing));
        // An inferred range comes after the first frame, which the wait does not count.
        run.session(SessionEvent::FirstFrame, false, false);
        assert_eq!(
            run.session(SessionEvent::Range(Range::Limited), true, false),
            [changed(consumer, Change::Plays(full_hd()))]
        );
        assert!(run.held(consumer).is_some_and(|held| !held.missing));
    }
}

#[test]
fn a_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry() {
    // Research R8 case 1.
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.hold(Consumer::Live, true);
    let failure = Failure::now(DeviceError::NoSignal, true);
    let at = failure.at;
    let event = SessionEvent::Error(failure);
    let outs = run.handle(Event::Session {
        device: Some(CARD.into()),
        event: event.clone(),
        playing: Some(full_hd()),
        recording: true,
        preview: Some(previewed(7)),
    });
    assert_eq!(
        outs,
        [
            changed(Consumer::Recording, Change::Missing(at)),
            changed(Consumer::Live, Change::Missing(at)),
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
        preview: Some(previewed(3)),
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

// Reconnection (reliability contracts/reconnection.md, "Rules to test").

fn secs(s: f64) -> Duration {
    Duration::from_secs_f64(s)
}

fn broken() -> DeviceError {
    DeviceError::Failed("read".into())
}

impl Run {
    /// The card's session fails now; `preview`: it is the preview's.
    fn fail(&mut self, error: DeviceError, played: bool, preview: bool) {
        let at = self.now;
        self.preview_event(SessionEvent::Error(Failure { error, at, played }), preview);
    }

    fn preview_event(&mut self, event: SessionEvent, preview: bool) {
        self.handle(Event::Session {
            device: Some(CARD.into()),
            event,
            playing: None,
            recording: true,
            preview: preview.then_some(Previewed {
                session: 7,
                after_signal: self.after_signal,
            }),
        });
    }

    /// Runs the timer up to `until` seconds from now; the starts of the tries, in seconds from now,
    /// each ending at once with `error`.
    fn tries(&mut self, until: f64, error: &DeviceError, preview: bool) -> Vec<f64> {
        let from = self.now;
        let mut starts = Vec::new();
        while let Some(at) = self.source.next_wake().filter(|at| *at <= from + secs(until)) {
            self.now = self.now.max(at);
            for out in self.handle(Event::Tick) {
                if out == Out::Tell(Note::PreviewGaveUp(CARD.into())) {
                    self.gave_up.push((self.now - from).as_secs_f64());
                    continue;
                }
                assert_eq!(out, Out::Tell(Note::TryDevice(CARD.into())));
                assert_eq!(
                    self.handle(Event::Reopen(CARD.into())),
                    [Out::Do(Command::Reopen(CARD.into()))]
                );
                starts.push((self.now - from).as_secs_f64());
                self.fail(error.clone(), false, preview);
            }
        }
        self.now = from + secs(until);
        starts
    }
}

#[test]
fn a_device_that_never_played_is_not_tried_again() {
    // Rule 1.
    for error in [broken(), DeviceError::InUse] {
        let mut run = Run::new();
        run.hold(Consumer::Recording, true);
        run.fail(error, false, true);
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_that_left_or_lost_its_signal_is_not_tried_again() {
    for error in [DeviceError::Gone, DeviceError::NoSignal] {
        let mut run = Run::new();
        run.hold(Consumer::Live, true);
        run.fail(error, true, true);
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_that_fails_after_no_signal_is_tried_again() {
    // Source fixes FR-001. The preview alone: its own 60 s, from this failure.
    let mut run = Run::new();
    run.fail(DeviceError::NoSignal, true, true);
    run.now += secs(5.0);
    run.after_signal = true;
    run.fail(broken(), false, true);
    run.after_signal = false;
    assert_eq!(run.tries(9.0, &broken(), true), [1.0, 3.0, 8.0]);
    run.tries(600.0, &broken(), true);
    assert_eq!(run.gave_up, [51.0]);
    assert_eq!(run.source.next_wake(), None);

    // A recording or a live alone, with no preview to tell of the No signal.
    for consumer in CONSUMERS {
        for first in [DeviceError::NoSignal, DeviceError::Gone] {
            let mut run = Run::new();
            run.hold(consumer, true);
            run.fail(first, true, false);
            assert_eq!(run.source.next_wake(), None);
            run.now += secs(5.0);
            run.fail(broken(), false, false);
            assert_eq!(run.tries(300.0, &broken(), false).last(), Some(&298.0));
        }
    }

    // In use stops the preview only (rule 5).
    let mut run = Run::new();
    run.after_signal = true;
    run.fail(DeviceError::InUse, false, true);
    assert_eq!(run.source.next_wake(), None);
    run.hold(Consumer::Recording, true);
    run.fail(DeviceError::InUse, false, true);
    assert_eq!(run.source.next_wake(), Some(run.now + secs(1.0)));
    assert_eq!(run.source.reconnections[CARD].preview_until, None);
}

#[test]
fn no_signal_during_the_tries_and_another_failure_give_the_preview_its_time_again() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.fail(broken(), true, true);
    assert_eq!(run.tries(4.0, &DeviceError::NoSignal, true), [1.0]);
    assert_eq!(run.source.reconnections[CARD].preview_until, None);
    run.after_signal = true;
    run.fail(broken(), false, true);
    assert_eq!(
        run.source.reconnections[CARD].preview_until,
        Some(run.now + PREVIEW_LIMIT)
    );
}

#[test]
fn the_tries_count_from_the_failure_not_from_its_report() {
    // Rule 2, with the record's own timer.
    let mut run = Run::new();
    let at = run.now;
    run.now += secs(0.4);
    let failure = Failure {
        error: broken(),
        at,
        played: true,
    };
    run.preview_event(SessionEvent::Error(failure), true);
    assert_eq!(run.source.next_wake(), Some(at + secs(1.0)));
    run.now = at;
    assert_eq!(run.tries(14.0, &broken(), true), [1.0, 3.0, 8.0, 13.0]);
}

#[test]
fn the_preview_gives_up_after_its_limit() {
    // Rule 3, with the preview alone.
    let mut run = Run::new();
    run.fail(broken(), true, true);
    assert_eq!(run.tries(600.0, &broken(), true).last(), Some(&58.0));
    assert_eq!(run.gave_up, [60.0]);
    assert_eq!(run.source.next_wake(), None);
    assert!(run.source.reconnections.is_empty());
}

#[test]
fn a_recording_or_a_live_goes_on_after_the_preview_gave_up() {
    // Rule 3, with a consumer that holds the device.
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, true);
        run.fail(broken(), true, true);
        assert_eq!(run.tries(300.0, &broken(), true).last(), Some(&298.0));
        assert_eq!(run.gave_up, [60.0]);
        assert_eq!(run.source.reconnections[CARD].preview_until, None);
        // Back: the record goes, and the next failure begins at the first step.
        run.preview_event(SessionEvent::FirstFrame, false);
        assert_eq!(run.source.next_wake(), None);
        run.fail(broken(), true, false);
        assert_eq!(run.source.next_wake(), Some(run.now + secs(1.0)));
        // Let go, with the preview not waiting: no one is left.
        run.handle(Event::Release(consumer));
        assert_eq!(run.source.next_wake(), None);
    }
}

#[test]
fn a_device_back_without_the_preview_is_told_to_it_once() {
    let told = |outs: Outs| outs.contains(&Out::Tell(Note::DeviceBack(CARD.into())));
    for by_preview in [false, true] {
        let mut run = Run::new();
        run.hold(Consumer::Recording, true);
        run.fail(broken(), true, true);
        let first_frame = || Event::Session {
            device: Some(CARD.into()),
            event: SessionEvent::FirstFrame,
            playing: None,
            recording: true,
            preview: by_preview.then(|| previewed(7)),
        };
        assert_eq!(told(run.handle(first_frame())), !by_preview);
        assert!(!told(run.handle(first_frame())), "it was not lost");
    }
}

#[test]
fn a_removed_device_is_not_tried_again() {
    // Rule 4: before the first try, and after some.
    for after in [0.5, 10.0] {
        let mut run = Run::new();
        run.hold(Consumer::Recording, true);
        run.fail(broken(), true, true);
        run.tries(after, &broken(), true);
        run.handle(Event::Removed("v4l2:other".into()));
        assert!(run.source.next_wake().is_some());
        run.handle(Event::Removed(CARD.into()));
        assert_eq!(run.source.next_wake(), None);
    }
    // A try that finds it gone, too.
    let mut run = Run::new();
    run.fail(broken(), true, true);
    assert_eq!(run.tries(60.0, &DeviceError::Gone, true), [1.0]);
}

#[test]
fn a_device_in_use_or_blocked_stops_the_preview_not_a_recording() {
    // Rule 5.
    for error in [DeviceError::InUse, DeviceError::Blocked { node: None }] {
        let mut run = Run::new();
        run.fail(broken(), true, true);
        assert_eq!(run.tries(600.0, &error, true), [1.0]);

        let mut run = Run::new();
        run.hold(Consumer::Recording, true);
        run.fail(broken(), true, true);
        assert_eq!(run.tries(9.0, &error, true), [1.0, 3.0, 8.0]);
        assert_eq!(run.source.reconnections[CARD].preview_until, None);

        // Found so at the failure itself.
        let mut run = Run::new();
        run.fail(error.clone(), true, true);
        assert_eq!(run.source.next_wake(), None);
        run.hold(Consumer::Live, true);
        run.fail(error.clone(), true, true);
        assert_eq!(run.tries(4.0, &error, true), [1.0, 3.0]);
    }
}

#[test]
fn the_preview_leaving_ends_only_its_part() {
    // Rule 6.
    let mut run = Run::new();
    run.fail(broken(), true, true);
    run.handle(Event::PreviewLeft(CARD.into()));
    assert_eq!(run.source.next_wake(), None);

    let mut run = Run::new();
    run.hold(Consumer::Live, true);
    run.fail(broken(), true, true);
    run.handle(Event::PreviewLeft(CARD.into()));
    assert_eq!(run.tries(4.0, &broken(), false), [1.0, 3.0]);
}

#[test]
fn a_recording_let_go_leaves_the_preview_waiting() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.fail(broken(), true, true);
    run.handle(Event::Release(Consumer::Recording));
    assert_eq!(run.tries(4.0, &broken(), true), [1.0, 3.0]);
}

#[test]
fn try_again_starts_the_next_try_now() {
    let starts = [Out::Tell(Note::TryDevice(CARD.into()))];
    let mut run = Run::new();
    assert!(run.handle(Event::TryAgain(CARD.into())).is_empty(), "nothing to try");
    let failed_at = run.now;
    run.fail(broken(), true, true);
    run.now += secs(0.2);
    assert_eq!(run.handle(Event::TryAgain(CARD.into())), starts);
    run.now += secs(0.1);
    assert!(run.handle(Event::TryAgain(CARD.into())).is_empty(), "one is on its way");
    // It took the first try's place, and the preview's 60 s still count from the failure.
    run.fail(broken(), false, true);
    assert_eq!(run.source.next_wake(), Some(failed_at + secs(2.2)));
    assert_eq!(
        run.source.reconnections[CARD].preview_until,
        Some(failed_at + PREVIEW_LIMIT)
    );
}

#[test]
fn the_time_asleep_is_not_time_spent_trying() {
    // The session failed as the PC fell asleep, the live kept it, and the preview joined it at the
    // wake: its error is told only then (reliability T055).
    let mut run = Run::new();
    run.hold(Consumer::Live, true);
    let asleep = run.now;
    run.now += secs(72.0);
    run.handle(Event::Woke);
    run.now += secs(4.6);
    let error = SessionEvent::Error(Failure {
        error: broken(),
        at: asleep,
        played: true,
    });
    run.preview_event(error, true);
    run.handle(Event::Release(Consumer::Live));
    assert_eq!(run.tries(60.0, &broken(), true)[..3], [0.0, 2.0, 7.0]);
    // 60 s from the wake, 4.6 s of them gone at the report.
    assert_eq!(run.gave_up.len(), 1);
    assert!((run.gave_up[0] - 55.4).abs() < 0.001, "{:?}", run.gave_up);
}

#[test]
fn a_device_that_left_as_its_try_started_is_not_opened() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.fail(broken(), true, true);
    run.now += secs(1.0);
    assert_eq!(run.handle(Event::Tick), [Out::Tell(Note::TryDevice(CARD.into()))]);
    run.handle(Event::Removed(CARD.into()));
    assert!(run.handle(Event::Reopen(CARD.into())).is_empty());
}

#[test]
fn no_try_starts_while_one_is_on_its_way() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, true);
    run.fail(broken(), true, false);
    run.now += secs(1.0);
    let starts = [Out::Tell(Note::TryDevice(CARD.into()))];
    assert_eq!(run.handle(Event::Tick), starts);
    assert_eq!(run.source.next_wake(), None);
    run.now += secs(9.0);
    assert!(run.handle(Event::Tick).is_empty());
    // No signal: its own rule opens it again at once, still the same try.
    run.fail(DeviceError::NoSignal, false, false);
    assert_eq!(run.source.next_wake(), None);
    // It ends: the step is long past, the next one starts at once.
    run.fail(broken(), false, false);
    assert_eq!(run.handle(Event::Tick), starts);
    // The hub had nothing to open: that ends a try too.
    run.handle(Event::NotReopened(CARD.into()));
    assert_eq!(run.source.next_wake(), Some(run.now + secs(5.0)));
}
