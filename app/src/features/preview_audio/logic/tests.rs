use std::time::{Duration, Instant, SystemTime};

use ::audio::choice::{AudioChoice, OutputChoice};
use capture::Device;
use platform::Access;
use platform::audio::{AudioError, AudioEvent, Endpoint, Flow, Format, SampleFormat, SessionEvent, Side, StreamMode};
use settings::Settings;

use super::*;

const CARD_VIDEO: &str = "mf:ezcap";
const CARD_INPUT: &str = "{0.0.1.00000000}.{card}";
const MIC_INPUT: &str = "{0.0.1.00000000}.{mic}";
const SPEAKERS: &str = "{0.0.0.00000000}.{speakers}";
const HEADSET: &str = "{0.0.0.00000000}.{headset}";
const CARD_LINK: &str = "6c1b7c3a-0d4e-4a7f-9b1e-2f3c4d5e6f70";

fn endpoint(id: &str, name: &str, flow: Flow, link: Option<&str>) -> Endpoint {
    Endpoint {
        id: id.into(),
        name: name.into(),
        base_name: name.into(),
        flow,
        link: link.map(Into::into),
        format: None,
    }
}

fn listed() -> Event {
    Event::Monitor(AudioEvent::Listed {
        inputs: vec![
            endpoint(MIC_INPUT, "Microphone", Flow::Input, None),
            endpoint(
                CARD_INPUT,
                "Digital Audio Interface (ezcap)",
                Flow::Input,
                Some(CARD_LINK),
            ),
        ],
        outputs: vec![
            endpoint(SPEAKERS, "Speakers", Flow::Output, None),
            endpoint(HEADSET, "Headset", Flow::Output, None),
        ],
        default_output: Some(SPEAKERS.into()),
    })
}

fn card() -> Device {
    Device::described(CARD_VIDEO, "ezcap Game Link", Vec::new())
}

fn opened(number: u64, side: Side) -> Event {
    Event::Session(SessionEvent::Opened {
        number,
        side,
        mode: StreamMode::Shared,
        format: Format {
            rate: 48000,
            channels: 2,
            sample: SampleFormat::F32,
        },
        period_ms: 10.0,
        reported_latency_ms: None,
    })
}

type Outs = Vec<Out<Command, Edit>>;

/// The logic as the router drives it: each `Save` applied before the next event, the facts
/// published after each.
struct Run {
    audio: PreviewAudio,
    settings: Settings,
    facts: Facts,
    now: Instant,
    microphone: Access,
}

impl Run {
    fn new() -> Self {
        Self::with(true, false)
    }

    fn with(enabled: bool, stats: bool) -> Self {
        let now = Instant::now();
        Self {
            audio: PreviewAudio::new(enabled, stats, Os::Windows, now),
            settings: Settings::default(),
            facts: Facts::default(),
            now,
            microphone: Access::Allowed,
        }
    }

    fn send(&mut self, event: Event) -> Outs {
        self.send_linked(event, None)
    }

    fn send_linked(&mut self, event: Event, link: Option<&str>) -> Outs {
        self.send_input(event, link, None)
    }

    /// [`Event::VideoChosen`] with the device the preview would open.
    fn send_chosen(&mut self, chosen: Option<Device>, link: Option<&str>) -> Outs {
        self.send_input(Event::VideoChosen, link, chosen)
    }

    fn send_input(&mut self, event: Event, link: Option<&str>, chosen: Option<Device>) -> Outs {
        let ctx = Ctx {
            now: self.now,
            wall: SystemTime::UNIX_EPOCH,
            settings: &self.settings,
            facts: &self.facts,
            os: Os::Windows,
        };
        let input = Input {
            event,
            microphone: self.microphone,
            link: link.map(Into::into),
            chosen,
        };
        let outs = self.audio.handle(input, &ctx);
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(&mut self.settings);
            }
        }
        self.audio.publish(&mut self.facts);
        outs
    }

    /// Listed, and the card's video session opened (its audio session 1 asked for).
    fn playing_card() -> Self {
        let mut run = Self::new();
        run.send(listed());
        run.send_linked(
            Event::VideoOpened {
                session: 7,
                device: card(),
            },
            Some(CARD_LINK),
        );
        run
    }

    /// The menu of the last `Show` in `outs`.
    fn shown(outs: &Outs) -> Option<&Menus> {
        outs.iter().rev().find_map(|out| match out {
            Out::Do(Command::Show(menus)) => Some(menus),
            _ => None,
        })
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

fn told(outs: &Outs) -> bool {
    outs.contains(&Out::Tell(Note::PreviewAudioChanged))
}

fn open_on(outs: &Outs) -> Option<(&str, f32)> {
    commands(outs).into_iter().find_map(|command| match command {
        Command::Open { request, gain } => Some((request.input.as_deref()?, *gain)),
        _ => None,
    })
}

/// The row of `menus` that picks `pick`, as the Audio select sends it.
fn row(menus: &Menus, pick: &Pick) -> i32 {
    let index = menus
        .menu
        .iter()
        .position(|item| item.pick.as_ref() == Some(pick))
        .expect("the menu has the row");
    i32::try_from(index).unwrap()
}

#[test]
fn started_starts_the_monitor_and_shows_nothing_yet() {
    let mut run = Run::new();
    assert_eq!(run.send(Event::Started), [Out::Do(Command::StartMonitor)]);
}

#[test]
fn the_list_reaches_the_inputs_first_then_shows_and_publishes_the_inputs() {
    let mut run = Run::new();
    let outs = run.send(listed());
    assert!(matches!(
        outs[0],
        Out::Tell(Note::AudioMonitor(AudioEvent::Listed { .. }))
    ));
    assert!(Run::shown(&outs).is_some());
    assert!(told(&outs));
    let inputs: Vec<&str> = run.facts.preview_audio.inputs().iter().map(|e| e.id.as_str()).collect();
    assert_eq!(inputs, [MIC_INPUT, CARD_INPUT]);
    assert_eq!(run.facts.preview_audio.sound_output(), None, "the system default");
    // The same list again changes nothing shown or published.
    let outs = run.send(listed());
    assert!(Run::shown(&outs).is_none());
    assert!(!told(&outs));
}

#[test]
fn a_video_session_opens_its_paired_input_at_the_saved_volume() {
    let mut run = Run::new();
    run.settings.audio.volume = 50;
    run.send(listed());
    let video = Event::VideoOpened {
        session: 7,
        device: card(),
    };
    // The link is read for a video session's device only.
    assert_eq!(run.audio.wants_link(&video, None), Some(CARD_VIDEO));
    let outs = run.send_linked(video, Some(CARD_LINK));
    assert_eq!(open_on(&outs), Some((CARD_INPUT, ::audio::volume::gain(50, false))));
    assert_eq!(run.facts.preview_audio.preview_input(), Some(CARD_INPUT));
    assert!(told(&outs));
}

#[test]
fn the_session_s_sides_reach_the_inputs_and_the_event_sounds() {
    let mut run = Run::playing_card();
    let outs = run.send(opened(1, Side::Input));
    assert!(outs.contains(&Out::Tell(Note::PreviewInputLive(CARD_INPUT.into()))));
    let outs = run.send(opened(1, Side::Output));
    let format = ::audio::resample::Format {
        rate: 48000,
        channels: 2,
    };
    assert!(outs.contains(&Out::Tell(Note::PreviewOutput(OutputState::Open))));
    assert_eq!(run.facts.preview_audio.output(), Some(format));
    // An older session's sides are not heard.
    let outs = run.send(opened(9, Side::Output));
    assert!(!outs.contains(&Out::Tell(Note::PreviewOutput(OutputState::Open))));
    // The output failing on the default: the sounds go elsewhere.
    let failed = Event::Session(SessionEvent::Error {
        number: 1,
        side: Side::Output,
        error: AudioError::InUse,
    });
    assert!(
        run.send(failed)
            .contains(&Out::Tell(Note::PreviewOutput(OutputState::Closed)))
    );
    // The input leaving: the inputs lose it, the session closes.
    let gone = Event::Session(SessionEvent::Error {
        number: 1,
        side: Side::Input,
        error: AudioError::Gone,
    });
    let outs = run.send(gone);
    assert_eq!(
        outs[..3],
        [
            Out::Tell(Note::PreviewInputLost),
            Out::Tell(Note::PreviewAudioClosing(Some(1))),
            Out::Do(Command::Close)
        ]
    );
    assert_eq!(run.facts.preview_audio.output(), None);
    // Its `Closed`: heard, and it holds no new session back.
    let closed = run.send(Event::Session(SessionEvent::Closed { number: 1 }));
    assert_eq!(
        closed[..2],
        [
            Out::Do(Command::SessionClosed(1)),
            Out::Tell(Note::PreviewAudioClosed(1))
        ]
    );
}

#[test]
fn the_video_closing_closes_the_sound() {
    let mut run = Run::playing_card();
    let outs = run.send(Event::VideoClosed { session: 7 });
    assert!(commands(&outs).contains(&&Command::Close));
    assert_eq!(run.facts.preview_audio.preview_input(), None);
}

#[test]
fn a_chosen_device_s_link_is_read_only_when_it_changes() {
    let mut run = Run::new();
    run.send(listed());
    let card = card();
    assert_eq!(run.audio.wants_link(&Event::VideoChosen, Some(&card)), Some(CARD_VIDEO));
    let outs = run.send_chosen(Some(card.clone()), Some(CARD_LINK));
    assert!(open_on(&outs).is_none(), "a chosen device opens nothing");
    assert_eq!(run.audio.wants_link(&Event::VideoChosen, Some(&card)), None);
    assert_eq!(run.audio.wants_link(&Event::VideoChosen, None), None);
    // Its choices show: Auto names its paired input.
    let menus = Run::shown(&outs).expect("shown");
    assert_eq!(
        menus.value,
        Some(Label::Auto(Some("Digital Audio Interface (ezcap)".into())))
    );
    assert!(
        run.send_chosen(None, None)
            .iter()
            .all(|out| !matches!(out, Out::Do(Command::Open { .. })))
    );
}

#[test]
fn a_picked_input_is_saved_before_the_controller_hears_it() {
    // Research R8 case 5: `audio_picked` wrote the settings, then handed over the pick; the save
    // comes first and the controller reads the settings it leaves.
    let mut run = Run::playing_card();
    let menus = Run::shown(&run.send(Event::MenusReset)).expect("shown again").clone();
    let mic = AudioChoice::Input(MIC_INPUT.into());
    let outs = run.send(Event::Picked(row(&menus, &Pick::Input(mic.clone()))));
    assert_eq!(
        outs[0],
        Out::Save(Edit::Input {
            device: CARD_VIDEO.into(),
            name: "ezcap Game Link".into(),
            choice: mic,
            endpoint: Some((MIC_INPUT.into(), "Microphone".into())),
        })
    );
    assert_eq!(
        outs[1..3],
        [Out::Tell(Note::PreviewAudioClosing(Some(1))), Out::Do(Command::Close)]
    );
    assert_eq!(open_on(&outs).map(|(input, _)| input), Some(MIC_INPUT));
    assert_eq!(run.settings.device(CARD_VIDEO).unwrap().audio, MIC_INPUT);
    assert_eq!(run.settings.audio_device(MIC_INPUT).unwrap().name, "Microphone");
    // The select marked the row itself: the menus show again.
    assert!(Run::shown(&outs).is_some());
}

#[test]
fn a_picked_output_reopens_only_the_output() {
    let mut run = Run::playing_card();
    let menus = Run::shown(&run.send(Event::MenusReset)).expect("shown again").clone();
    let headset = OutputChoice::Device(HEADSET.into());
    let outs = run.send(Event::Picked(row(&menus, &Pick::Output(headset.clone()))));
    assert!(matches!(&outs[0], Out::Save(Edit::Output { choice, .. }) if *choice == headset));
    assert!(commands(&outs).contains(&&Command::ReopenOutput {
        output: Some(HEADSET.into()),
        exclusive: false
    }));
    assert_eq!(run.facts.preview_audio.sound_output(), Some(HEADSET));
    // A row that picks nothing (a header) saves nothing, and shows the menus again.
    let outs = run.send(Event::Picked(0));
    assert!(outs.iter().all(|out| !matches!(out, Out::Save(_))));
    assert!(Run::shown(&outs).is_some());
}

#[test]
fn an_exclusive_box_is_saved_and_reopens_the_side_playing_on_it() {
    let mut run = Run::playing_card();
    let outs = run.send(Event::Exclusive {
        id: CARD_INPUT.into(),
        on: true,
    });
    assert_eq!(
        outs[0],
        Out::Save(Edit::Exclusive {
            id: CARD_INPUT.into(),
            name: "Digital Audio Interface (ezcap)".into(),
            on: true,
        })
    );
    assert!(commands(&outs).contains(&&Command::ReopenInput {
        input: CARD_INPUT.into(),
        exclusive: true
    }));
    assert!(Run::shown(&outs).is_some(), "the box shows the saved value");
}

#[test]
fn the_volume_is_saved_shown_and_given_to_the_open_bridge() {
    let mut run = Run::playing_card();
    let outs = run.send(Event::Volume {
        level: 50,
        muted: false,
    });
    assert_eq!(
        outs[0],
        Out::Save(Edit::Volume {
            level: 50,
            muted: false
        })
    );
    assert_eq!(outs[1], Out::Do(Command::ShowIcon("medium")));
    assert_eq!(outs[2], Out::Do(Command::SetGain(::audio::volume::gain(50, false))));
    assert_eq!((run.settings.audio.volume, run.settings.audio.muted), (50, false));
}

#[test]
fn the_wheel_moves_the_volume_by_whole_notches_and_unmutes() {
    let mut run = Run::new();
    run.send(listed());
    run.settings.audio.volume = 50;
    run.settings.audio.muted = true;
    assert!(run.send(Event::Wheel(25.0)).is_empty(), "less than a notch");
    let moved = ::audio::volume::wheel(50, 1);
    let outs = run.send(Event::Wheel(35.0));
    assert_eq!(outs[0], Out::Do(Command::ShowVolume(moved)));
    assert_eq!(
        outs[1],
        Out::Save(Edit::Volume {
            level: moved,
            muted: false
        })
    );
}

#[test]
fn without_sound_only_the_volume_button_works() {
    let mut run = Run::with(false, false);
    assert!(run.send(Event::Started).is_empty());
    assert!(run.send(listed()).is_empty());
    let video = Event::VideoOpened {
        session: 1,
        device: card(),
    };
    assert_eq!(run.audio.wants_link(&video, None), None);
    assert!(run.send(video).is_empty());
    let outs = run.send(Event::Volume { level: 0, muted: false });
    assert_eq!(
        outs,
        [
            Out::Save(Edit::Volume { level: 0, muted: false }),
            Out::Do(Command::ShowIcon("off"))
        ]
    );
    assert!(run.send(Event::Exiting).is_empty());
}

#[test]
fn the_menus_show_when_they_change_and_again_after_a_reset() {
    let mut run = Run::new();
    run.microphone = Access::Denied;
    run.send(listed());
    run.send_linked(
        Event::VideoOpened {
            session: 7,
            device: card(),
        },
        Some(CARD_LINK),
    );
    assert!(Run::shown(&run.send(Event::StateShown)).is_none(), "unchanged");
    let menus = Run::shown(&run.send(Event::MenusReset)).expect("shown again").clone();
    // The input is Blocked, but the video area shows a video state (the preview has no device
    // here): the audio's notice, action and tag stay out of the Audio select (FR-018).
    assert_eq!(run.audio.controller.tag(), Some(StateTag::Blocked));
    assert!(
        menus
            .menu
            .iter()
            .all(|i| !matches!(i.text, Label::Notice(_) | Label::Action(_)))
    );
    assert_eq!(menus.tag, None);
}

#[test]
fn the_audio_lines_count_from_the_video_thread_s_start_while_a_session_is_open() {
    let mut run = Run::with(true, true);
    run.now += Duration::from_secs(2);
    assert!(run.send(Event::VideoStarted).is_empty());
    run.send(listed());
    run.send_linked(
        Event::VideoOpened {
            session: 7,
            device: card(),
        },
        Some(CARD_LINK),
    );
    assert_eq!(run.audio.next_wake(), None, "no line before the session opens");
    assert!(run.send(Event::Opened).is_empty());
    assert_eq!(run.audio.next_wake(), Some(run.now + STATS_EVERY));
    // Both sides opened: the `[audio-source]` line.
    run.send(opened(1, Side::Input));
    let outs = run.send(opened(1, Side::Output));
    assert!(
        commands(&outs)
            .iter()
            .any(|c| matches!(c, Command::Stats(line) if line.starts_with("[audio-source] session=1")))
    );
    run.now += STATS_EVERY;
    let outs = run.send(Event::Tick);
    assert!(commands(&outs).contains(&&Command::AudioLine { t: 1 }));
    // A close stops the lines.
    run.send(Event::VideoClosed { session: 7 });
    assert_eq!(run.audio.next_wake(), None);
}

#[test]
fn a_queued_session_opens_on_its_wake_or_on_a_release() {
    let mut run = Run::playing_card();
    let at = run.now + Duration::from_millis(400);
    // Tried at once on the answer, then on its wake.
    assert_eq!(run.send(Event::Queued(Some(at))), [Out::Do(Command::OpenQueued)]);
    assert_eq!(run.audio.next_wake(), Some(at));
    // A session of the inputs or the sounds closed: the queued one may open.
    assert!(commands(&run.send(Event::Released)).contains(&&Command::OpenQueued));
    run.now = at;
    assert!(commands(&run.send(Event::Tick)).contains(&&Command::OpenQueued));
    run.send(Event::Queued(None));
    assert_eq!(run.audio.next_wake(), None);
    assert!(!commands(&run.send(Event::Released)).contains(&&Command::OpenQueued));
}

#[test]
fn the_inputs_and_the_event_sounds_hear_an_open_before_the_executor_tries_it() {
    // Research R8: `Sound` gave up an exclusive input its capture stream held, and closed its own
    // output-only session, before the executor decided whether the session waits. The notes are queued before the executor's `Queued`
    // answer, which tries the session only then.
    let mut run = Run::playing_card();
    let menus = Run::shown(&run.send(Event::MenusReset)).expect("shown again").clone();
    let mic = AudioChoice::Input(MIC_INPUT.into());
    let outs = run.send(Event::Picked(row(&menus, &Pick::Input(mic))));
    let open = outs
        .iter()
        .position(|out| matches!(out, Out::Do(Command::Open { .. })))
        .expect("opens");
    assert_eq!(
        outs[open - 2..open],
        [
            Out::Tell(Note::PreviewAudioClosing(None)),
            Out::Tell(Note::PreviewInputAsked {
                input: Some(MIC_INPUT.into()),
                exclusive: false,
            }),
        ],
        "the closing session was asked to close just before (the Close above)"
    );
    assert!(outs[..open].contains(&Out::Tell(Note::PreviewAudioClosing(Some(1)))));
    assert!(outs[..open].contains(&Out::Tell(Note::PreviewOutput(OutputState::Opening))));
    assert!(
        !commands(&outs).contains(&&Command::OpenQueued),
        "no try before the answer"
    );
    // Something else of the preview audio handled before the answer does not try it either.
    assert!(!commands(&run.send(Event::Released)).contains(&&Command::OpenQueued));
    let answer = run.send(Event::Queued(Some(run.now)));
    assert_eq!(answer, [Out::Do(Command::OpenQueued)]);
}

#[test]
fn a_reopened_input_is_told_to_the_inputs() {
    let mut run = Run::playing_card();
    run.send(opened(1, Side::Input));
    let outs = run.send(Event::Exclusive {
        id: CARD_INPUT.into(),
        on: true,
    });
    let reopen = outs
        .iter()
        .position(|out| matches!(out, Out::Do(Command::ReopenInput { .. })))
        .expect("reopens");
    assert_eq!(
        outs[reopen - 1],
        Out::Tell(Note::PreviewInputAsked {
            input: Some(CARD_INPUT.into()),
            exclusive: true,
        })
    );
}

#[test]
fn a_blocked_input_reads_the_microphone_access_every_3_s_until_it_is_back() {
    let mut run = Run::new();
    run.microphone = Access::Denied;
    run.send(listed());
    let outs = run.send_linked(
        Event::VideoOpened {
            session: 7,
            device: card(),
        },
        Some(CARD_LINK),
    );
    assert!(open_on(&outs).is_none(), "blocked");
    assert_eq!(run.audio.next_wake(), Some(run.now));
    assert!(open_on(&run.send(Event::Tick)).is_none());
    assert_eq!(run.audio.next_wake(), Some(run.now + ACCESS_EVERY));
    run.microphone = Access::Allowed;
    run.now += ACCESS_EVERY;
    assert_eq!(
        open_on(&run.send(Event::Tick)).map(|(input, _)| input),
        Some(CARD_INPUT)
    );
    assert_eq!(run.audio.next_wake(), None);
}

#[test]
fn exiting_closes_every_session() {
    let mut run = Run::playing_card();
    assert_eq!(run.send(Event::Exiting), [Out::Do(Command::Quit)]);
}

#[test]
fn the_edits_write_the_choices_and_the_endpoint_names() {
    let mut settings = Settings::default();
    Edit::Input {
        device: CARD_VIDEO.into(),
        name: "ezcap".into(),
        choice: AudioChoice::None,
        endpoint: None,
    }
    .apply(&mut settings);
    assert_eq!(
        settings.device(CARD_VIDEO).unwrap().audio,
        AudioChoice::None.to_string()
    );
    Edit::Output {
        choice: OutputChoice::Device(HEADSET.into()),
        endpoint: Some((HEADSET.into(), "Headset".into())),
    }
    .apply(&mut settings);
    assert_eq!(settings.audio.output, HEADSET);
    assert_eq!(settings.audio_device(HEADSET).unwrap().name, "Headset");
    Edit::Exclusive {
        id: HEADSET.into(),
        name: "Headset".into(),
        on: true,
    }
    .apply(&mut settings);
    assert!(settings.audio_device(HEADSET).unwrap().exclusive);
    Edit::Volume { level: 30, muted: true }.apply(&mut settings);
    assert_eq!((settings.audio.volume, settings.audio.muted), (30, true));
}

// Reliability FR-004: the logic's timer makes the tries.
#[test]
fn a_reset_output_is_reopened_when_its_try_is_due() {
    let mut run = Run::new();
    run.send(listed());
    run.send_linked(
        Event::VideoOpened {
            session: 1,
            device: card(),
        },
        Some(CARD_LINK),
    );
    run.send(opened(1, Side::Input));
    run.send(opened(1, Side::Output));
    run.send(Event::Session(SessionEvent::Error {
        number: 1,
        side: Side::Output,
        error: AudioError::Reset,
    }));
    let reopen = Out::Do(Command::ReopenOutput {
        output: None,
        exclusive: false,
    });
    assert!(!run.send(Event::Tick).contains(&reopen));
    let due = run.now + Duration::from_secs(1);
    assert_eq!(run.audio.next_wake(), Some(due));
    run.now = due;
    let outs = run.send(Event::Tick);
    assert!(outs.contains(&reopen));
    assert!(outs.contains(&Out::Tell(Note::PreviewOutput(OutputState::Opening))));
}
