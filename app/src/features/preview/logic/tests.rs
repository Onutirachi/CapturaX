use std::time::SystemTime;

use capture::mode::Format;
use capture::{DeviceError, Failure, Matrix, PixelFormat};

use super::*;
use crate::core::Os;

const SECOND: Duration = Duration::from_secs(1);

fn mode(width: u32, height: u32, fps: i32) -> Mode {
    Mode {
        width,
        height,
        fps: (fps, 1),
        format: Format::Nv12,
        manual_only: false,
    }
}

fn card() -> Device {
    Device::described(
        "card",
        "ezcap Live GAMER ULTRA",
        vec![mode(1920, 1080, 60), mode(1280, 720, 60)],
    )
}

fn webcam() -> Device {
    Device::described(
        "cam",
        "HD Pro Webcam C920",
        vec![mode(1920, 1080, 30), mode(640, 480, 30)],
    )
}

/// A preview driven as the router drives it: the settings take its edits, the camera access and
/// the clocks are the test's.
struct Run {
    preview: Preview,
    settings: Settings,
    start: Instant,
    /// The time from the start of the next event.
    at: Duration,
    /// How long the PC has slept.
    suspended: Duration,
    camera: Access,
    refused: Vec<BlockedCamera>,
}

impl Run {
    fn new(preview_hidden: bool) -> Self {
        let start = Instant::now();
        Self {
            preview: Preview::new(preview_hidden, start),
            settings: Settings::default(),
            start,
            at: Duration::ZERO,
            suspended: Duration::ZERO,
            camera: Access::Allowed,
            refused: Vec::new(),
        }
    }

    fn handle(&mut self, event: Event) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: self.start + self.at,
            wall: SystemTime::UNIX_EPOCH + self.at,
            settings: &self.settings,
            facts: &facts,
            os: Os::Windows,
        };
        let input = Input {
            event,
            camera: self.camera,
            refused: self.refused.clone(),
            suspended: self.suspended,
        };
        let outs = self.preview.handle(input, &ctx);
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(&mut self.settings);
            }
        }
        outs
    }

    /// `event` at `at` from the start.
    fn handle_at(&mut self, event: Event, at: Duration) -> Outs {
        self.at = at;
        self.handle(event)
    }

    fn facts(&self) -> Facts {
        let mut facts = Facts::default();
        self.preview.publish(&mut facts);
        facts
    }

    /// Started with `devices` listed; the first one's session acquired as hub number 7.
    fn listed(devices: Vec<Device>) -> Self {
        let mut run = Self::new(false);
        run.handle(Event::Started);
        let outs = run.handle(Event::Monitor(MonitorEvent::Listed(devices)));
        if let Some(session) = opened(&outs) {
            run.handle(Event::Acquired {
                session,
                number: 7,
                joined: None,
            });
        }
        run
    }

    /// The row of the device or mode menu last shown that picks `pick`.
    fn row(&self, modes: bool, pick: &Pick) -> i32 {
        let (devices, mode_rows) = self.preview.menus.as_ref().expect("menus shown");
        let rows = if modes { mode_rows } else { devices };
        let index = rows
            .iter()
            .position(|row| row.pick.as_ref() == Some(pick))
            .expect("row");
        i32::try_from(index).unwrap()
    }
}

fn commands(outs: &Outs) -> Vec<&Command> {
    outs.iter()
        .filter_map(|out| match out {
            Out::Do(command) => Some(command),
            _ => None,
        })
        .collect()
}

fn notes(outs: &Outs) -> Vec<&Note> {
    outs.iter()
        .filter_map(|out| match out {
            Out::Tell(note) => Some(note),
            _ => None,
        })
        .collect()
}

fn edits(outs: &Outs) -> Vec<&Edit> {
    outs.iter()
        .filter_map(|out| match out {
            Out::Save(edit) => Some(edit),
            _ => None,
        })
        .collect()
}

/// The preview's session number of the `Open` in `outs`.
fn opened(outs: &Outs) -> Option<u64> {
    commands(outs).into_iter().find_map(|command| match command {
        Command::Open { session, .. } => Some(*session),
        _ => None,
    })
}

fn opened_device(outs: &Outs) -> Option<(String, Mode)> {
    commands(outs).into_iter().find_map(|command| match command {
        Command::Open { device, mode, .. } => Some((device.id.clone(), mode.clone())),
        _ => None,
    })
}

fn has(outs: &Outs, command: &Command) -> bool {
    commands(outs).contains(&command)
}

#[test]
fn starting_runs_the_monitor_and_a_hidden_preview_shows_its_state_at_once() {
    let mut run = Run::new(false);
    assert_eq!(run.handle(Event::Started), [Out::Do(Command::StartMonitor)]);
    assert!(run.facts().preview.monitor());
    // Its failure shows No source (the executor does) and nothing is read again.
    assert!(run.handle(Event::MonitorFailed).is_empty());
    assert!(!run.facts().preview.monitor());

    let mut hidden = Run::new(true);
    assert_eq!(
        hidden.handle(Event::Started),
        [
            Out::Do(Command::StartMonitor),
            Out::Do(Command::ShowColor {
                choice: ColorChoice::default(),
                in_use: None
            }),
            Out::Do(Command::ShowButton(preview_button(&PreviewState::Hidden, true))),
            Out::Tell(Note::PreviewState { plays: false }),
        ]
    );
    assert!(hidden.facts().preview.preview_hidden());
}

#[test]
fn a_listed_device_opens_through_the_hub_and_its_frames_and_sound_follow_once_acquired() {
    let mut run = Run::new(false);
    run.handle(Event::Started);
    let outs = run.handle(Event::Monitor(MonitorEvent::Listed(vec![card()])));
    // The video area lets the old frames go before the new session is asked for.
    let closed = outs
        .iter()
        .position(|out| {
            *out == Out::Tell(Note::PreviewClosed {
                session: None,
                sound: true,
            })
        })
        .unwrap();
    let open = outs
        .iter()
        .position(|out| matches!(out, Out::Do(Command::Open { .. })))
        .unwrap();
    assert!(closed < open);
    assert_eq!(opened_device(&outs), Some(("card".into(), mode(1920, 1080, 60))));
    assert!(notes(&outs).contains(&&Note::PreviewState { plays: false }));
    assert!(notes(&outs).contains(&&Note::PreviewChanged));
    assert!(commands(&outs).iter().any(|c| matches!(c, Command::ShowMenus(_))));
    assert_eq!(run.facts().preview.previewed(), Some(("card", 1)));
    assert_eq!(run.facts().preview.state(), PreviewState::Opening("card".into()));

    let outs = run.handle(Event::Acquired {
        session: 1,
        number: 7,
        joined: None,
    });
    assert_eq!(
        outs,
        [Out::Tell(Note::PreviewOpened {
            session: 1,
            device: card(),
            feed: Feed {
                session: 7,
                fps: 60.0,
                gpu_performance: true
            },
        })]
    );

    let outs = run.handle(Event::Session {
        session: 1,
        event: SessionEvent::FirstFrame,
    });
    assert!(notes(&outs).contains(&&Note::PreviewState { plays: true }));
    assert_eq!(run.facts().preview.state(), PreviewState::Playing);
    // The start device was not chosen: nothing is remembered.
    assert!(edits(&outs).is_empty());
}

#[test]
fn the_source_line_comes_with_the_range_in_use_once_the_session_plays() {
    let mut run = Run::listed(vec![card()]);
    let playing = SessionEvent::Playing {
        format: PixelFormat::Nv12,
        matrix: Matrix::Bt709,
    };
    run.handle(Event::Session {
        session: 1,
        event: playing,
    });
    let source = run.facts().preview.source().unwrap();
    assert_eq!((source.id.as_str(), source.playing.is_some()), ("card", true));
    let outs = run.handle(Event::Session {
        session: 1,
        event: SessionEvent::Range(Range::Limited),
    });
    let line = commands(&outs).into_iter().find_map(|c| match c {
        Command::Stats(line) => Some(line.clone()),
        _ => None,
    });
    assert_eq!(line.as_deref(), source.line(Range::Limited, true).as_deref());
    assert_eq!(run.facts().preview.color(), ColorChoice::default());
}

#[test]
fn a_device_added_reaches_the_hub_before_the_preview_opens_it() {
    // Research R8 case 2: a session the recording keeps opens again before the preview sees the
    // device.
    let mut run = Run::listed(Vec::new());
    let outs = run.handle(Event::Monitor(MonitorEvent::Added(card())));
    assert_eq!(outs.first(), Some(&Out::Do(Command::Added(card()))));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
}

#[test]
fn a_device_removed_is_told_so_it_is_not_tried_again() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::Monitor(MonitorEvent::Removed("card".into())));
    assert_eq!(notes(&outs).last(), Some(&&Note::DeviceRemoved("card".into())));
    let outs = run.handle(Event::Monitor(MonitorEvent::Added(card())));
    assert!(!notes(&outs).contains(&&Note::DeviceRemoved("card".into())));
}

#[test]
fn joining_a_running_session_tells_what_it_reported_and_a_late_answer_tells_nothing() {
    // Research R8 case 3: what the joined session reported before reaches its listeners after
    // the preview took it, the preview's own events among them.
    let mut run = Run::new(false);
    run.handle(Event::Started);
    run.handle(Event::Monitor(MonitorEvent::Listed(vec![card()])));
    let seen = Seen {
        playing: Some((PixelFormat::Nv12, Matrix::Bt709)),
        range: Some(Range::Full),
        first_frame: true,
    };
    let outs = run.handle(Event::Acquired {
        session: 1,
        number: 4,
        joined: Some(seen),
    });
    assert!(matches!(
        notes(&outs).as_slice(),
        [Note::PreviewOpened { session: 1, .. }, Note::PreviewJoined { number: 4, seen: s }] if *s == seen
    ));

    // Closed before its answer came: the close told no session, and the answer tells nothing.
    let mut run = Run::new(false);
    run.handle(Event::Started);
    run.handle(Event::Monitor(MonitorEvent::Listed(vec![card()])));
    let outs = run.handle(Event::WindowHidden);
    assert!(notes(&outs).contains(&&Note::PreviewClosed {
        session: None,
        sound: true
    }));
    let late = run.handle(Event::Acquired {
        session: 1,
        number: 4,
        joined: None,
    });
    assert!(late.is_empty());
}

#[test]
fn the_tray_closes_the_session_and_its_sound_and_showing_opens_it_again() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::WindowHidden);
    assert!(has(&outs, &Command::Close));
    assert!(notes(&outs).contains(&&Note::PreviewClosed {
        session: Some(1),
        sound: true
    }));
    assert!(run.facts().preview.hidden());
    assert_eq!(run.facts().preview.previewed(), None);
    let outs = run.handle(Event::WindowShown);
    assert_eq!(opened(&outs), Some(2));
}

#[test]
fn picks_index_the_menus_last_shown_and_show_them_again() {
    let mut run = Run::listed(vec![card(), webcam()]);
    // Another device: its session is asked for, the card's sound closes (another device).
    let row = run.row(false, &Pick::Device("cam".into()));
    let outs = run.handle(Event::DevicePicked(row));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("cam"));
    assert!(notes(&outs).contains(&&Note::PreviewClosed {
        session: Some(1),
        sound: true
    }));
    assert!(commands(&outs).iter().any(|c| matches!(c, Command::ShowMenus(_))));
    assert_eq!(notes(&outs).last(), Some(&&Note::MenusPicked));
    run.handle(Event::Acquired {
        session: 2,
        number: 8,
        joined: None,
    });

    // Another mode of the same device: stored, and the sound plays on.
    let row = run.row(true, &Pick::Mode(ModeChoice::manual(&mode(640, 480, 30))));
    let outs = run.handle(Event::ModePicked(row));
    assert_eq!(opened_device(&outs), Some(("cam".into(), mode(640, 480, 30))));
    assert!(notes(&outs).contains(&&Note::PreviewClosed {
        session: Some(2),
        sound: false
    }));
    assert!(matches!(edits(&outs).as_slice(), [Edit::Mode { id, .. }] if id == "cam"));
    assert_eq!(run.settings.device("cam").map(|c| c.mode.as_str()), Some("640x480@30"));

    // A header picks nothing: the menus are shown again all the same.
    let outs = run.handle(Event::ModePicked(0));
    assert_eq!(opened(&outs), None);
    assert_eq!(notes(&outs).last(), Some(&&Note::MenusPicked));
    assert!(commands(&outs).iter().any(|c| matches!(c, Command::ShowMenus(_))));
}

#[test]
fn a_range_pick_applies_to_the_session_and_is_stored() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::RangePicked(1));
    let full = ColorChoice {
        range: RangeChoice::Full,
        ..ColorChoice::default()
    };
    assert!(has(&outs, &Command::SetColor(full)));
    assert!(has(
        &outs,
        &Command::ShowColor {
            choice: full,
            in_use: None
        }
    ));
    assert!(matches!(
        edits(&outs).as_slice(),
        [Edit::Range { id, range: RangeChoice::Full, .. }] if id == "card"
    ));
    assert_eq!(run.facts().preview.color().range, RangeChoice::Full);
}

#[test]
fn a_standard_pick_applies_to_the_session_and_is_stored() {
    let mut run = Run::listed(vec![card()]);
    for (index, standard) in [
        (1, StandardChoice::Bt601),
        (2, StandardChoice::Bt709),
        (0, StandardChoice::Auto),
    ] {
        let outs = run.handle(Event::StandardPicked(index));
        let color = ColorChoice {
            standard,
            ..ColorChoice::default()
        };
        assert!(has(&outs, &Command::SetColor(color)));
        assert!(has(
            &outs,
            &Command::ShowColor {
                choice: color,
                in_use: None
            }
        ));
        assert!(matches!(
            edits(&outs).as_slice(),
            [Edit::Standard { id, standard: stored, .. }] if id == "card" && *stored == standard
        ));
        assert_eq!(run.facts().preview.color(), color);
    }
}

#[test]
fn the_preview_button_hides_and_shows_the_preview_and_saves_it() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::Toggled);
    assert!(has(&outs, &Command::Close));
    assert!(edits(&outs).contains(&&Edit::Hidden(true)));
    assert!(has(
        &outs,
        &Command::ShowButton(preview_button(&PreviewState::Hidden, true))
    ));
    assert!(run.settings.preview.hidden);
    let outs = run.handle(Event::Toggled);
    assert!(edits(&outs).contains(&&Edit::Hidden(false)));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
}

#[test]
fn try_again_and_a_notice_s_open_reach_the_machine() {
    let mut run = Run::listed(vec![card(), webcam()]);
    let outs = run.handle(Event::Session {
        session: 1,
        event: SessionEvent::Error(Failure::now(DeviceError::InUse, true)),
    });
    assert!(has(&outs, &Command::Close));
    // The running monitor may still list a device that left: one re-read.
    assert!(has(&outs, &Command::Relist { timer: false }));
    assert_eq!(run.facts().preview.state(), PreviewState::InUse("card".into()));
    let outs = run.handle(Event::TryAgain);
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));

    let outs = run.handle(Event::NoticeOpen("cam".into()));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("cam"));
}

#[test]
fn a_reconnecting_preview_tells_the_device_source_and_takes_its_tries() {
    let mut run = Run::listed(vec![card(), webcam()]);
    run.handle(Event::Session {
        session: 1,
        event: SessionEvent::FirstFrame,
    });
    run.handle(Event::Session {
        session: 1,
        event: SessionEvent::Error(Failure::now(DeviceError::Failed("read".into()), true)),
    });
    let outs = run.handle(Event::TryAgain);
    assert!(notes(&outs).contains(&&Note::TryDeviceAgain("card".into())));
    assert_eq!(opened_device(&run.handle(Event::TryDevice("cam".into()))), None);
    let outs = run.handle(Event::TryDevice("card".into()));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
    let outs = run.handle(Event::GaveUp("card".into()));
    assert!(notes(&outs).contains(&&Note::PreviewLeftDevice("card".into())));
    assert_eq!(run.facts().preview.state(), PreviewState::Failed("card".into()));
}

#[test]
fn a_device_back_for_a_recording_is_joined_after_the_preview_stopped() {
    let mut run = Run::listed(vec![card(), webcam()]);
    run.handle(Event::Session {
        session: 1,
        event: SessionEvent::Error(Failure::now(DeviceError::InUse, true)),
    });
    assert_eq!(opened_device(&run.handle(Event::DeviceBack("cam".into()))), None);
    let outs = run.handle(Event::DeviceBack("card".into()));
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
}

#[test]
fn the_recording_and_the_live_lock_the_toolbar_s_device() {
    let mut run = Run::listed(vec![card()]);
    let toolbar = |outs: &Outs| {
        commands(outs).into_iter().find_map(|c| match c {
            Command::ShowToolbar(toolbar) => Some(toolbar.lock),
            _ => None,
        })
    };
    let outs = run.handle(Event::Streamed(Some("card".into())));
    assert_eq!(toolbar(&outs), Some(Some(Lock::Live)));
    let outs = run.handle(Event::Recorded(Some("card".into())));
    assert_eq!(toolbar(&outs), Some(Some(Lock::Recording)));
    run.handle(Event::Streamed(None));
    let outs = run.handle(Event::Recorded(None));
    assert_eq!(toolbar(&outs), Some(None));
    // Locked: a range pick is refused.
    run.handle(Event::Recorded(Some("card".into())));
    let outs = run.handle(Event::RangePicked(2));
    assert!(!commands(&outs).iter().any(|c| matches!(c, Command::SetColor(_))));
}

#[test]
fn a_language_change_shows_the_menus_again() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::LanguageChanged);
    assert!(commands(&outs).iter().any(|c| matches!(c, Command::ShowMenus(_))));
    assert_eq!(notes(&outs), [&Note::PreviewChanged]);
}

#[test]
fn after_a_sleep_the_device_opens_again() {
    let mut run = Run::listed(vec![card()]);
    assert_eq!(run.preview.next_wake(), Some(run.start));
    run.handle_at(Event::Tick, Duration::ZERO);
    assert_eq!(run.preview.next_wake(), Some(run.start + SECOND));
    // On time: nothing.
    let outs = run.handle_at(Event::Tick, SECOND);
    assert!(outs.is_empty());
    // The PC slept, however shortly: once per sleep.
    run.suspended = 3 * SECOND;
    let outs = run.handle_at(Event::Tick, 2 * SECOND);
    assert_eq!(opened(&outs), Some(2));
    assert!(notes(&outs).contains(&&Note::SystemWoke));
    // An error after the wake is a disconnect.
    let mut woken = Run::listed(vec![card()]);
    woken.handle_at(Event::Tick, Duration::ZERO);
    woken.suspended = 20 * SECOND;
    woken.handle_at(Event::Tick, SECOND);
    let error = |session| Event::Session {
        session,
        event: SessionEvent::Error(Failure::now(DeviceError::InUse, true)),
    };
    woken.handle_at(error(2), 2 * SECOND);
    assert_eq!(woken.facts().preview.state(), PreviewState::Disconnected("card".into()));
    // Once the wake's tries are over (30 s), an error shows as itself.
    for second in 3..=32 {
        run.handle_at(Event::Tick, second * SECOND);
    }
    run.handle_at(error(2), 33 * SECOND);
    assert_eq!(run.facts().preview.state(), PreviewState::InUse("card".into()));
}

#[test]
fn a_paused_app_is_not_a_sleep() {
    let mut run = Run::listed(vec![card()]);
    // A slow start, then a minute with no tick (a menu open, a busy PC).
    assert!(run.handle_at(Event::Tick, 20 * SECOND).is_empty());
    assert!(run.handle_at(Event::Tick, 80 * SECOND).is_empty());
    assert_eq!(run.preview.next_wake(), Some(run.start + 81 * SECOND));
    // Nor is the count of a sleep already seen.
    run.suspended = 20 * SECOND;
    assert_eq!(opened(&run.handle_at(Event::Tick, 81 * SECOND)), Some(2));
    assert_eq!(opened(&run.handle_at(Event::Tick, 200 * SECOND)), None);
}

#[test]
fn waiting_for_a_device_reads_the_list_every_3_s_one_read_at_a_time() {
    let mut run = Run::listed(Vec::new());
    assert_eq!(run.facts().preview.state(), PreviewState::NoDevices);
    assert!(run.handle_at(Event::Tick, 2 * SECOND).is_empty());
    let outs = run.handle_at(Event::Tick, 3 * SECOND);
    assert_eq!(outs, [Out::Do(Command::Relist { timer: true })]);
    // Still running at the next period: asked again once it is back.
    assert!(run.handle_at(Event::Tick, 6 * SECOND).is_empty());
    let outs = run.handle_at(
        Event::Relisted {
            devices: Vec::new(),
            timer: true,
        },
        7 * SECOND,
    );
    assert!(has(&outs, &Command::Relist { timer: true }));
    // A device the re-read finds opens.
    let outs = run.handle_at(
        Event::Relisted {
            devices: vec![card()],
            timer: true,
        },
        8 * SECOND,
    );
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
}

#[test]
fn camera_access_back_starts_the_monitor_again_or_reopens_the_blocked_device() {
    // Denied as the monitor starts: it lists nothing, and a new one is started once access is back.
    let mut run = Run::new(false);
    run.camera = Access::Denied;
    run.handle(Event::Started);
    run.handle(Event::Monitor(MonitorEvent::Listed(Vec::new())));
    assert_eq!(
        run.facts().preview.state(),
        PreviewState::Blocked {
            device: None,
            node: None
        }
    );
    run.camera = Access::Allowed;
    let outs = run.handle_at(Event::Tick, 3 * SECOND);
    assert_eq!(outs, [Out::Do(Command::RestartMonitor)]);

    // A listed device blocked: only camera access is read; off then on, it opens again (FR-021).
    let mut run = Run::listed(vec![card()]);
    run.camera = Access::Denied;
    run.handle(Event::Session {
        session: 1,
        event: SessionEvent::Error(Failure::now(DeviceError::Blocked { node: None }, true)),
    });
    run.handle(Event::Relisted {
        devices: vec![card()],
        timer: false,
    });
    run.camera = Access::Allowed;
    let outs = run.handle_at(Event::Tick, 3 * SECOND);
    assert_eq!(opened_device(&outs).map(|o| o.0).as_deref(), Some("card"));
}

#[test]
fn a_device_allowed_again_starts_the_monitor_again_once() {
    let card_refused = BlockedCamera {
        node: "/dev/video0".into(),
        id: "card".into(),
        name: "ezcap Live GAMER ULTRA".into(),
    };
    let mut run = Run::new(false);
    run.camera = Access::Unknown;
    run.refused = vec![card_refused];
    run.handle(Event::Started);
    run.handle(Event::Monitor(MonitorEvent::Listed(Vec::new())));
    let relisted = Event::Relisted {
        devices: Vec::new(),
        timer: true,
    };
    // Refused: the list is only read again.
    let outs = run.handle_at(Event::Tick, 3 * SECOND);
    assert_eq!(outs, [Out::Do(Command::Relist { timer: true })]);
    run.handle(relisted.clone());
    // Allowed: the running monitor would never list it.
    run.refused.clear();
    let outs = run.handle_at(Event::Tick, 6 * SECOND);
    assert_eq!(outs, [Out::Do(Command::RestartMonitor)]);
    let outs = run.handle(Event::Monitor(MonitorEvent::Listed(Vec::new())));
    assert!(!has(&outs, &Command::RestartMonitor));
    let outs = run.handle_at(Event::Tick, 9 * SECOND);
    assert_eq!(outs, [Out::Do(Command::Relist { timer: true })], "once");
}

#[test]
fn exiting_closes_the_session_and_stops_the_monitor() {
    let mut run = Run::listed(vec![card()]);
    let outs = run.handle(Event::Exiting);
    assert_eq!(
        outs,
        [
            Out::Do(Command::Close),
            Out::Tell(Note::PreviewClosed {
                session: Some(1),
                sound: true
            }),
            Out::Do(Command::StopMonitor),
        ]
    );
    assert!(!run.facts().preview.monitor());
}

#[test]
fn edits_write_their_settings() {
    let mut settings = Settings::default();
    Edit::Remember {
        id: "card".into(),
        name: "ezcap".into(),
    }
    .apply(&mut settings);
    assert_eq!(settings.preview.device.as_deref(), Some("card"));
    assert_eq!(settings.preview.recent, ["card"]);
    Edit::Mode {
        id: "card".into(),
        name: "ezcap".into(),
        choice: ModeChoice::manual(&mode(1280, 720, 60)),
    }
    .apply(&mut settings);
    Edit::Range {
        id: "card".into(),
        name: "ezcap".into(),
        range: RangeChoice::Limited,
    }
    .apply(&mut settings);
    Edit::Standard {
        id: "card".into(),
        name: "ezcap".into(),
        standard: StandardChoice::Bt601,
    }
    .apply(&mut settings);
    let device = settings.device("card").unwrap();
    assert_eq!(device.color_standard, settings::ColorStandard::Bt601);
    assert_eq!(device.mode, "1280x720@60");
    assert_eq!(device.color_range, settings::ColorRange::Limited);
    Edit::Hidden(true).apply(&mut settings);
    assert!(settings.preview.hidden);
}

#[test]
fn a_saved_device_that_moved_to_the_newer_interface_opens_with_its_choices() {
    let old = r"mf:@device:sw:{860bb310}\{a3fce0f5}";
    let mut run = Run::new(false);
    run.settings.remember_device(old, "ezcap Live GAMER ULTRA");
    run.settings.touch_device(old, "ezcap Live GAMER ULTRA").mode = "1280x720@60".into();
    run.handle(Event::Started);
    let out = run.handle(Event::Monitor(MonitorEvent::Listed(vec![webcam(), card()])));
    let opened = out.iter().find_map(|out| match out {
        Out::Do(Command::Open { device, mode, .. }) => Some((device.id.as_str(), mode.width)),
        _ => None,
    });
    assert_eq!(opened, Some(("card", 1280)));
    assert_eq!(run.settings.preview.device.as_deref(), Some("card"));
    assert!(run.settings.device(old).is_none());
}
