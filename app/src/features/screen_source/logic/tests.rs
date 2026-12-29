use std::time::{Instant, SystemTime};

use super::*;
use crate::core::Os;
use crate::services::screens::{Acquired, Key, Seen, Size, Source, WindowState};

const SCREEN: &str = r"\\.\DISPLAY1";
const WINDOW: u64 = 7;

struct Run {
    source: ScreenSource,
    now: Instant,
    report: Report,
    /// The consumers whose wait changed, told as `SourceWaiting` (kept apart from the outs).
    waits: Vec<Consumer>,
}

impl Run {
    fn new() -> Self {
        Self {
            source: ScreenSource::default(),
            now: Instant::now(),
            report: Report {
                recording: alone(),
                live: alone(),
                ..Report::default()
            },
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
        let report = std::mem::replace(
            &mut self.report,
            Report {
                recording: alone(),
                live: alone(),
                ..Report::default()
            },
        );
        let outs = self.source.handle(Input { event, report }, &ctx);
        split_waits(outs, &mut self.waits)
    }

    /// `consumer` holds `target`, its session `number` opening.
    fn hold(&mut self, consumer: Consumer, target: Target, number: u64) {
        let mut hold = Hold::new(
            target,
            ShownName::Screen,
            (1920, 1080, 60),
            InputMemory::D3d12,
            (None, None),
        );
        assert!(!hold.acquired(Acquired::Opened { number }, self.now));
        assert!(
            self.handle(Event::Held {
                consumer,
                hold: Box::new(hold)
            })
            .is_empty()
        );
    }

    fn held(&self, consumer: Consumer) -> Option<Hold> {
        let mut facts = Facts::default();
        self.source.publish(&mut facts);
        facts.screen_source.get(consumer).cloned()
    }

    fn stage(&self, consumer: Consumer) -> Stage {
        self.held(consumer).expect("held").stage
    }

    fn playing(&mut self, number: u64, (width, height): (u32, u32)) -> Outs {
        self.handle(Event::Screen {
            number,
            event: ScreenEvent::Playing { width, height, fps: 60 },
        })
    }

    /// The hold is ready: it played at its size and gave a frame.
    fn ready(&mut self, consumer: Consumer, number: u64) {
        self.playing(number, (1920, 1080));
        assert_eq!(self.handle(Event::Frame { number }), [changed(consumer, Change::Ready)]);
    }
}

/// The outs without the `SourceWaiting` notes, which go to `waits`.
fn split_waits(outs: Outs, waits: &mut Vec<Consumer>) -> Outs {
    outs.into_iter()
        .filter(|out| match out {
            Out::Tell(Note::SourceWaiting(consumer)) => {
                waits.push(*consumer);
                false
            }
            _ => true,
        })
        .collect()
}

fn alone() -> Probe {
    Probe {
        alone: true,
        ..Probe::default()
    }
}

fn screen() -> Target {
    Target::Screen(Source::Monitor {
        path: SCREEN.into(),
        handle: 1,
    })
}

fn window() -> Target {
    Target::Screen(Source::Window {
        handle: WINDOW,
        title_bar: false,
    })
}

fn hub_change(consumers: Vec<Consumer>, key: Key, what: What) -> screens::Change {
    screens::Change { key, consumers, what }
}

#[test]
fn a_hold_is_the_executor_s_and_a_session_that_gives_frames_is_ready_at_once() {
    let asked = Hold::new(
        screen(),
        ShownName::Screen,
        (1920, 1080, 60),
        InputMemory::D3d12,
        (None, None),
    );
    for consumer in [Consumer::Recording, Consumer::Live] {
        let mut run = Run::new();
        let hold = Box::new(asked.clone());
        assert_eq!(
            run.handle(Event::Hold {
                consumer,
                hold: hold.clone()
            }),
            [Out::Do(Command::Hold { consumer, hold })]
        );
        assert_eq!(run.held(consumer), None);
        // The other consumer's session, which gave a frame already: ready at once.
        let mut joined = asked.clone();
        let size = Size {
            width: 1280,
            height: 720,
            fps: 30,
        };
        let seen = Seen {
            playing: Some(size),
            first_frame: true,
            window: WindowState::Normal,
            missing: false,
            capped: false,
        };
        assert!(joined.acquired(Acquired::Joined { number: 4, size, seen }, run.now));
        assert_eq!(
            run.handle(Event::Held {
                consumer,
                hold: Box::new(joined)
            }),
            [changed(consumer, Change::Ready)]
        );
        assert_eq!(run.stage(consumer), Stage::Ready);
    }
}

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

#[test]
fn a_screen_is_the_same_by_its_path_whatever_its_handle() {
    let screen = |path: &str, handle| {
        Target::Screen(Source::Monitor {
            path: path.into(),
            handle,
        })
    };
    assert!(screen("a", 1).same(&screen("a", 2)));
    assert!(!screen("a", 1).same(&screen("b", 1)));
    let window = |title_bar| Target::Screen(Source::Window { handle: 5, title_bar });
    assert!(window(false).same(&window(false)));
    assert!(!window(false).same(&window(true)));
    assert!(!screen("a", 5).same(&window(false)));
    assert!(Target::Portal.same(&Target::Portal));
    assert_eq!(
        (screen("a", 1).kind(), window(true).kind(), Target::Portal.kind()),
        ("screen", "window", "portal")
    );
}

#[test]
fn a_held_source_is_published_until_released() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, screen(), 3);
        let held = run.held(consumer).expect("held");
        assert_eq!((held.number, held.waiting()), (3, true));
        assert_eq!(held.stage, Stage::Opening(run.now + OPEN_WAIT));
        assert_eq!(
            run.handle(Event::Release(consumer)),
            [Out::Do(Command::Release {
                consumer,
                key: screen().key(),
                serial: None,
                ended: false
            })]
        );
        assert_eq!(run.held(consumer), None);
        assert!(run.handle(Event::Release(consumer)).is_empty());
    }
}

#[test]
fn a_session_that_does_not_play_in_time_refuses_the_start_once() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, screen(), 3);
        assert_eq!(run.source.next_wake(), Some(run.now + OPEN_WAIT));
        assert!(run.handle(Event::Tick).is_empty());
        run.now += OPEN_WAIT;
        assert_eq!(run.handle(Event::Tick), [changed(consumer, Change::Failed)]);
        // Still waiting until the consumer lets it go, but told once.
        assert!(run.held(consumer).expect("held").waiting());
        assert_eq!(run.source.next_wake(), None);
        assert!(run.handle(Event::Tick).is_empty());
        // A loss after it failed says nothing more.
        assert!(
            run.handle(Event::Screen {
                number: 3,
                event: ScreenEvent::Lost
            })
            .is_empty()
        );
    }
}

#[test]
fn a_session_opened_the_other_way_has_its_own_time_to_play() {
    for consumer in CONSUMERS {
        let mut run = Run::new();
        run.hold(consumer, screen(), 3);
        run.now += screens::SILENT;
        let key = screen().key().expect("a screen's key");
        run.report.changes = vec![hub_change(vec![consumer], key, What::Reopened { number: 4 })];
        assert_eq!(run.handle(Event::Tick), [changed(consumer, Change::Reopened)]);
        run.report.changes.clear();
        assert_eq!(run.stage(consumer), Stage::Opening(run.now + OPEN_WAIT));
        // The first way's limit passes.
        run.now += OPEN_WAIT - screens::SILENT;
        assert!(run.handle(Event::Tick).is_empty());
        run.now += screens::SILENT;
        assert_eq!(run.handle(Event::Tick), [changed(consumer, Change::Failed)]);
    }
}

#[test]
fn a_minimized_window_is_ready_without_playing() {
    // The full-rate capture gives a minimized window nothing, not even `Playing` (hardening
    // FR-010).
    let mut run = Run::new();
    run.hold(Consumer::Recording, window(), 4);
    run.report.recording.minimized = true;
    assert_eq!(run.handle(Event::Tick), [changed(Consumer::Recording, Change::Ready)]);
    assert_eq!(run.stage(Consumer::Recording), Stage::Ready);
}

#[test]
fn a_source_at_another_size_opens_again_at_its_own_once_then_waits_for_a_frame() {
    let mut run = Run::new();
    run.hold(Consumer::Live, window(), 4);
    // A window with its title bar plays larger than listed: opened again at its size.
    let outs = run.playing(4, (1922, 1112));
    let held = run.held(Consumer::Live).expect("held");
    assert_eq!((held.width, held.height, held.resized), (1922, 1112, true));
    assert_eq!(
        outs,
        [Out::Do(Command::Open {
            consumer: Consumer::Live,
            key: Some(Key::Window(WINDOW)),
            size: Size {
                width: 1922,
                height: 1112,
                fps: 60
            }
        })]
    );
    assert!(
        run.handle(Event::Opened {
            consumer: Consumer::Live,
            number: 5
        })
        .is_empty()
    );
    assert_eq!(run.held(Consumer::Live).expect("held").number, 5);
    // The old session's events are left out; the new one plays: no second reopen.
    assert!(run.playing(4, (1000, 500)).is_empty());
    assert!(run.playing(5, (1922, 1100)).is_empty());
    assert_eq!(run.stage(Consumer::Live), Stage::Framing(run.now + FRAME_WAIT));
    assert_eq!(
        run.handle(Event::Frame { number: 5 }),
        [changed(Consumer::Live, Change::Ready)]
    );
}

#[test]
fn a_session_that_plays_without_a_frame_is_ready_at_its_limit() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, screen(), 3);
    assert!(run.playing(3, (1920, 1080)).is_empty());
    assert_eq!(run.source.next_wake(), Some(run.now + FRAME_WAIT));
    run.now += FRAME_WAIT;
    assert_eq!(run.handle(Event::Tick), [changed(Consumer::Recording, Change::Ready)]);
}

#[test]
fn a_consumer_s_wait_beginning_and_ending_is_told() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, screen(), 3);
    assert_eq!(run.waits, [Consumer::Recording]);
    // Playing without a frame yet: still waiting; ready: the wait ends, once.
    run.playing(3, (1920, 1080));
    assert_eq!(run.waits, [Consumer::Recording]);
    run.ready(Consumer::Recording, 3);
    assert_eq!(run.waits, [Consumer::Recording, Consumer::Recording]);
    // The live's, released while it waits: the wait ends.
    run.hold(Consumer::Live, window(), 4);
    run.handle(Event::Release(Consumer::Live));
    assert_eq!(run.waits[2..], [Consumer::Live, Consumer::Live]);
}

#[test]
fn a_session_that_already_gave_a_frame_is_ready_when_it_plays() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, screen(), 3);
    run.report.recording.framed = true;
    assert_eq!(
        run.playing(3, (1920, 1080)),
        [changed(Consumer::Recording, Change::Ready)]
    );
}

#[test]
fn a_minimized_or_shared_session_is_not_opened_again() {
    // Minimized: its capture is only its caption.
    let mut run = Run::new();
    run.hold(Consumer::Recording, window(), 4);
    run.report.recording.minimized = true;
    assert!(run.playing(4, (160, 28)).is_empty());
    assert!(matches!(run.stage(Consumer::Recording), Stage::Framing(_)));
    // The other consumer planned its pipeline at the session's size.
    let mut run = Run::new();
    run.hold(Consumer::Live, window(), 4);
    run.report.live.alone = false;
    assert!(run.playing(4, (1922, 1112)).is_empty());
    assert_eq!(run.held(Consumer::Live).expect("held").width, 1920);
}

#[test]
fn a_joined_session_gives_its_size_and_is_ready_once_it_gave_a_frame() {
    let now = Instant::now();
    let size = Size {
        width: 2560,
        height: 1440,
        fps: 144,
    };
    let seen = |playing: bool, first_frame: bool| Seen {
        playing: playing.then_some(size),
        first_frame,
        window: WindowState::Normal,
        missing: false,
        capped: true,
    };
    let joined = |seen| Acquired::Joined { number: 9, size, seen };
    let new = || {
        Hold::new(
            screen(),
            ShownName::Screen,
            (1920, 1080, 60),
            InputMemory::D3d12,
            (Some(720), None),
        )
    };
    let mut hold = new();
    assert!(hold.acquired(joined(seen(true, true)), now));
    assert_eq!(
        (hold.number, hold.width, hold.fps, hold.choices, hold.joined, hold.stage),
        (9, 2560, 144, (None, None), true, Stage::Ready)
    );
    assert!(hold.capped, "as the session joined");
    let mut hold = new();
    assert!(!hold.acquired(joined(seen(true, false)), now));
    assert_eq!(hold.stage, Stage::Framing(now + FRAME_WAIT));
    let mut hold = new();
    assert!(!hold.acquired(joined(seen(false, false)), now));
    assert_eq!(hold.stage, Stage::Opening(now + OPEN_WAIT));
    // It plays: never opened again, its rate kept.
    let mut run = Run::new();
    assert_eq!(
        run.handle(Event::Held {
            consumer: Consumer::Live,
            hold: Box::new(hold)
        }),
        [Out::Tell(Note::CaptureCapped)]
    );
    assert!(run.playing(9, (1280, 720)).is_empty());
    assert_eq!(run.held(Consumer::Live).expect("held").width, 2560);
}

#[test]
fn the_live_reapplied_opens_again_only_when_it_holds_the_session_alone() {
    let new = || {
        Hold::new(
            screen(),
            ShownName::Screen,
            (1920, 1080, 60),
            InputMemory::D3d12,
            (None, None),
        )
    };
    let mut hold = new();
    assert!(!hold.reapply((1920, 1080, 60), (None, None), true));
    assert!(!hold.reapply((1920, 1080, 60), (Some(720), None), false));
    assert!(hold.reapply((2560, 1440, 144), (Some(720), None), true));
    assert_eq!((hold.width, hold.fps, hold.choices), (2560, 144, (Some(720), None)));
    // A joined session opens again at the live's own choices.
    let mut hold = new();
    hold.joined = true;
    assert!(hold.reapply((1920, 1080, 60), (None, None), true));
    assert!(!hold.joined);
}

#[test]
fn a_source_lost_before_it_gave_frames_refuses_the_start() {
    let mut run = Run::new();
    run.hold(Consumer::Recording, Target::Portal, 6);
    assert_eq!(
        run.handle(Event::Screen {
            number: 6,
            event: ScreenEvent::Error("no stream".into())
        }),
        [changed(Consumer::Recording, Change::Failed)]
    );
    let mut run = Run::new();
    run.hold(Consumer::Live, screen(), 3);
    run.report.changes = vec![hub_change(
        vec![Consumer::Live],
        Key::Monitor(SCREEN.into()),
        What::Missing,
    )];
    assert_eq!(run.handle(Event::Tick), [changed(Consumer::Live, Change::Failed)]);
}

#[test]
fn a_running_source_that_goes_away_is_closed_stopped_or_missing() {
    // A closed window.
    let mut run = Run::new();
    run.hold(Consumer::Recording, window(), 4);
    run.ready(Consumer::Recording, 4);
    run.report.changes = vec![hub_change(vec![Consumer::Recording], Key::Window(WINDOW), What::Gone)];
    assert_eq!(run.handle(Event::Tick), [changed(Consumer::Recording, Change::Closed)]);
    // The portal's session lost.
    let mut run = Run::new();
    run.hold(Consumer::Live, Target::Portal, 6);
    run.ready(Consumer::Live, 6);
    assert_eq!(
        run.handle(Event::Screen {
            number: 6,
            event: ScreenEvent::Lost
        }),
        [changed(Consumer::Live, Change::Stopped)]
    );
    // A screen that left: the hub took the loss and tells it as a change, to every holder.
    let mut run = Run::new();
    run.hold(Consumer::Recording, screen(), 3);
    run.hold(Consumer::Live, screen(), 3);
    run.report.recording.framed = true;
    run.report.live.framed = true;
    run.playing(3, (1920, 1080));
    let key = Key::Monitor(SCREEN.into());
    run.report.took = true;
    run.report.changes = vec![hub_change(CONSUMERS.to_vec(), key.clone(), What::Missing)];
    assert_eq!(
        run.handle(Event::Screen {
            number: 3,
            event: ScreenEvent::Lost
        }),
        [
            changed(Consumer::Recording, Change::Missing),
            changed(Consumer::Live, Change::Missing)
        ]
    );
    // Listed again: its new session, then its first frame.
    run.report.changes = vec![hub_change(
        CONSUMERS.to_vec(),
        key.clone(),
        What::Reopened { number: 8 },
    )];
    assert_eq!(
        run.handle(Event::Tick),
        [
            changed(Consumer::Recording, Change::Reopened),
            changed(Consumer::Live, Change::Reopened)
        ]
    );
    assert_eq!(run.held(Consumer::Live).expect("held").number, 8);
    run.report.changes = vec![hub_change(CONSUMERS.to_vec(), key, What::Back)];
    assert_eq!(
        run.handle(Event::Frame { number: 8 }),
        [
            changed(Consumer::Recording, Change::Back),
            changed(Consumer::Live, Change::Back)
        ]
    );
}

#[test]
fn a_window_minimized_and_restored_reaches_its_holder_only() {
    let mut run = Run::new();
    run.hold(Consumer::Live, window(), 4);
    run.hold(Consumer::Recording, screen(), 3);
    let key = Key::Window(WINDOW);
    run.report.changes = vec![
        hub_change(vec![Consumer::Live], key.clone(), What::Minimized),
        hub_change(vec![Consumer::Recording], key.clone(), What::Restored),
        hub_change(vec![Consumer::Live], key, What::Restored),
    ];
    assert_eq!(
        run.handle(Event::Tick),
        [
            changed(Consumer::Live, Change::Minimized(true)),
            changed(Consumer::Live, Change::Minimized(false))
        ]
    );
}

#[test]
fn the_portal_s_answer_saves_its_token_and_opens_the_stream() {
    let mut run = Run::new();
    let mut hold = Hold::new(
        Target::Portal,
        ShownName::Screen,
        (PORTAL_SIZE.0, PORTAL_SIZE.1, 0),
        InputMemory::System,
        (None, None),
    );
    hold.cast_serial = Some(11);
    assert!(
        run.handle(Event::Held {
            consumer: Consumer::Live,
            hold: Box::new(hold)
        })
        .is_empty()
    );
    assert_eq!(run.stage(Consumer::Live), Stage::Casting);
    assert_eq!(run.source.next_wake(), None);
    // Another portal session's answer is left out.
    let news = |token: Option<&str>| CastNews::Started {
        name: ShownName::Window,
        window: true,
        size: (1280, 720),
        token: token.map(str::to_string),
    };
    assert!(
        run.handle(Event::Cast {
            serial: 10,
            news: news(Some("old"))
        })
        .is_empty()
    );
    let outs = run.handle(Event::Cast {
        serial: 11,
        news: news(Some("new")),
    });
    assert_eq!(
        outs,
        [
            Out::Save(Edit::Token(Consumer::Live, "new".into())),
            Out::Do(Command::Open {
                consumer: Consumer::Live,
                key: None,
                size: run.held(Consumer::Live).expect("held").size()
            })
        ]
    );
    let held = run.held(Consumer::Live).expect("held");
    assert_eq!((held.size().width, held.size().height), (1280, 720));
    assert_eq!(
        (&held.name, held.token.as_str(), held.portal_token()),
        (&ShownName::Window, "new", Some("new"))
    );
    assert_eq!(held.stage, Stage::Opening(run.now + OPEN_WAIT));
    let mut settings = settings::Settings::default();
    Edit::Token(Consumer::Live, "new".into()).apply(&mut settings);
    Edit::Token(Consumer::Recording, "rec".into()).apply(&mut settings);
    assert_eq!(
        (
            settings.live.portal_token.as_str(),
            settings.recording.portal_token.as_str()
        ),
        ("new", "rec")
    );
}

#[test]
fn the_portal_s_picker_closed_unavailable_failed_or_stopped() {
    let held = |run: &mut Run| {
        let mut hold = Hold::new(
            Target::Portal,
            ShownName::Screen,
            (1920, 1080, 0),
            InputMemory::System,
            (None, None),
        );
        hold.cast_serial = Some(11);
        hold.number = 6;
        hold.stage = Stage::Opening(run.now + OPEN_WAIT);
        run.handle(Event::Held {
            consumer: Consumer::Recording,
            hold: Box::new(hold),
        });
    };
    let cast = |run: &mut Run, news| run.handle(Event::Cast { serial: 11, news });
    let mut run = Run::new();
    held(&mut run);
    assert_eq!(
        cast(&mut run, CastNews::Cancelled),
        [changed(Consumer::Recording, Change::Cancelled)]
    );
    for news in [CastNews::Unavailable, CastNews::Failed("denied".into())] {
        let mut run = Run::new();
        held(&mut run);
        assert_eq!(cast(&mut run, news), [changed(Consumer::Recording, Change::Failed)]);
    }
    // Closed while it runs: the sharing stopped, nothing to hand back to the panel.
    let mut run = Run::new();
    held(&mut run);
    run.ready(Consumer::Recording, 6);
    assert_eq!(
        cast(&mut run, CastNews::Closed),
        [changed(Consumer::Recording, Change::Stopped)]
    );
    assert!(run.held(Consumer::Recording).expect("held").cast_ended);
}

#[test]
fn the_wake_is_the_earliest_wait_or_the_hub_s_check() {
    let mut run = Run::new();
    let check = run.now + std::time::Duration::from_millis(250);
    run.report.wake = Some(check);
    run.hold(Consumer::Recording, screen(), 3);
    assert_eq!(run.source.next_wake(), Some(check));
    // The hub has nothing more to check.
    assert!(run.handle(Event::Tick).is_empty());
    assert_eq!(run.source.next_wake(), Some(run.now + OPEN_WAIT));
}

#[test]
fn a_hold_tells_its_video_and_native_from_its_own_size_and_choices() {
    let hold = Hold::new(
        screen(),
        ShownName::Screen,
        (2561, 1441, 144),
        InputMemory::D3d12,
        (Some(720), Some(60)),
    );
    assert_eq!((hold.width, hold.height), (2560, 1440));
    assert_eq!(hold.native(), Native { height: 1440, fps: 144 });
    let out = hold.video();
    assert_eq!((out.height, out.fps), (720, 60));
    assert_eq!(hold.size().height, 720);
    assert_eq!(hold.portal_token(), None);
    let mut holds = Holds::default();
    let mut portal = hold.clone();
    portal.target = Target::Portal;
    portal.cast_serial = Some(4);
    holds.live = Some(portal);
    holds.recording = Some(hold);
    assert_eq!(holds.by_serial(4), Some(Consumer::Live));
    assert_eq!(holds.by_serial(5), None);
}

#[test]
fn a_built_pipeline_is_fed_by_the_source_held_and_the_live_s_pages_hear_a_minimized_window() {
    let mut run = Run::new();
    // Nothing held: the live's pages show the live (a device after a minimized window).
    assert_eq!(
        run.handle(Event::Feed(Consumer::Live)),
        [Out::Tell(Note::LiveMinimized(false))]
    );
    assert!(run.handle(Event::Feed(Consumer::Recording)).is_empty());
    assert!(run.handle(Event::Unfeed(Consumer::Live)).is_empty());
    run.hold(Consumer::Live, window(), 3);
    run.report.live = Probe {
        minimized: true,
        alone: true,
        ..Probe::default()
    };
    assert_eq!(
        run.handle(Event::Feed(Consumer::Live)),
        [
            Out::Do(Command::Feed {
                consumer: Consumer::Live,
                framed: false
            }),
            Out::Tell(Note::LiveMinimized(true)),
        ]
    );
    assert_eq!(
        run.handle(Event::Unfeed(Consumer::Live)),
        [Out::Do(Command::Detach(Consumer::Live))]
    );
    run.hold(Consumer::Recording, window(), 4);
    run.report.recording.framed = true;
    assert_eq!(
        run.handle(Event::Feed(Consumer::Recording)),
        [Out::Do(Command::Feed {
            consumer: Consumer::Recording,
            framed: true
        })]
    );
}

#[test]
fn the_view_tap_is_made_on_the_held_source_only() {
    let mut run = Run::new();
    assert!(run.handle(Event::View(Consumer::Live, true)).is_empty());
    run.hold(Consumer::Live, screen(), 3);
    assert_eq!(
        run.handle(Event::View(Consumer::Live, true)),
        [Out::Do(Command::View {
            consumer: Consumer::Live,
            key: screen().key(),
            on: true
        })]
    );
    assert_eq!(
        run.handle(Event::View(Consumer::Live, false)),
        [Out::Do(Command::View {
            consumer: Consumer::Live,
            key: screen().key(),
            on: false
        })]
    );
}

#[test]
fn the_live_s_source_opens_again_through_the_executor_and_waits_for_it() {
    // An Apply at another size (direct link FR-006): the live asks, the executor opens the session
    // again and answers `Held`, whose hold waits for the new session.
    let mut run = Run::new();
    run.hold(Consumer::Live, screen(), 3);
    run.ready(Consumer::Live, 3);
    let mut again = run.held(Consumer::Live).expect("held");
    assert!(again.reapply((1920, 1080, 60), (Some(720), None), true));
    again.stage = Stage::Opening(run.now + OPEN_WAIT);
    let asked = run.handle(Event::Reopen {
        consumer: Consumer::Live,
        hold: Box::new(again.clone()),
    });
    assert_eq!(
        asked,
        [Out::Do(Command::Reopen {
            consumer: Consumer::Live,
            hold: Box::new(again.clone()),
        })]
    );
    again.number = 4;
    assert!(
        run.handle(Event::Held {
            consumer: Consumer::Live,
            hold: Box::new(again),
        })
        .is_empty()
    );
    let held = run.held(Consumer::Live).expect("held");
    assert_eq!((held.number, held.video().height, held.waiting()), (4, 720, true));
}

#[test]
fn a_capture_held_at_about_60_is_told_when_it_begins_and_when_it_is_let_go() {
    let told = |outs: &Outs| outs.contains(&Out::Tell(Note::CaptureCapped));
    let mut run = Run::new();
    run.hold(Consumer::Recording, screen(), 3);
    assert!(!told(&run.playing(3, (1920, 1080))));
    // It opened the other way: the hub says so from here on.
    run.report.recording.capped = true;
    assert!(told(&run.handle(Event::Frame { number: 4 })));
    assert!(run.held(Consumer::Recording).expect("held").capped);
    run.report.recording.capped = true;
    assert!(!told(&run.handle(Event::Tick)), "told once");
    assert!(told(&run.handle(Event::Release(Consumer::Recording))));
}
