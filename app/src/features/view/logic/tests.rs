use std::time::{Instant, SystemTime};

use settings::Settings;

use super::*;
use crate::core::Os;

fn viewed(shows: Shows) -> Viewed {
    Viewed {
        number: 7,
        width: 2560,
        height: 1440,
        fps: 165,
        name: "LG ULTRAGEAR".into(),
        shows,
    }
}

const PREVIEW: Feed = Feed {
    session: 1,
    fps: 60.0,
    gpu_performance: false,
};

fn viewed_feed() -> Feed {
    Feed {
        session: 7,
        fps: 165.0,
        gpu_performance: true,
    }
}

/// The recording records a screen; the live, when `live`, streams a device the toolbar does not
/// show.
fn sources(live: bool) -> Sources {
    Sources {
        recording: Held {
            running: true,
            screen: true,
            device: None,
            viewed: Some(viewed(Shows::Video)),
        },
        live: Held {
            running: live,
            screen: false,
            device: Some("cam".into()),
            viewed: Some(Viewed {
                number: 9,
                width: 1280,
                height: 720,
                fps: 30,
                name: "C920".into(),
                shows: Shows::Video,
            }),
        },
        recording_continues: false,
    }
}

/// An event with these sources.
fn input(event: Event, sources: Sources) -> Input {
    Input { event, sources }
}

/// An event that reads no source.
impl From<Event> for Input {
    fn from(event: Event) -> Self {
        input(event, Sources::default())
    }
}

struct Run {
    view: View,
    settings: Settings,
    facts: Facts,
}

impl Run {
    fn new() -> Self {
        Self {
            view: View::default(),
            settings: Settings::default(),
            facts: Facts::default(),
        }
    }

    /// Handles `event` and publishes, as the router does.
    fn handle(&mut self, input: impl Into<Input>) -> Outs {
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings: &self.settings,
            facts: &self.facts,
            os: Os::Windows,
        };
        let outs = self.view.handle(input.into(), &ctx);
        self.view.publish(&mut self.facts);
        outs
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

fn controls(outs: &Outs) -> Controls {
    commands(outs)
        .into_iter()
        .find_map(|c| match c {
            Command::ShowControls(controls) => Some(controls.clone()),
            _ => None,
        })
        .expect("controls shown")
}

fn state(outs: &Outs) -> State {
    commands(outs)
        .into_iter()
        .find_map(|c| match c {
            Command::ShowState(state) => Some(state.clone()),
            _ => None,
        })
        .expect("state shown")
}

#[test]
fn only_video_feeds_the_video_thread() {
    assert_eq!(viewed(Shows::Video).feed(), Some(viewed_feed()));
    assert_eq!(viewed(Shows::Minimized).feed(), None);
    assert_eq!(viewed(Shows::Missing).feed(), None);
}

#[test]
fn the_viewed_mode_is_its_size_and_rate_once_known() {
    let mode = viewed(Shows::Video).mode().unwrap();
    assert_eq!((mode.width, mode.height, mode.fps), (2560, 1440, (165, 1)));
    let unknown = Viewed {
        width: 0,
        height: 0,
        ..viewed(Shows::Missing)
    };
    assert!(unknown.mode().is_none());
}

#[test]
fn nothing_is_viewed_while_nothing_records_or_streams() {
    let mut run = Run::new();
    let idle = Sources::default();
    assert!(
        run.handle(input(Event::Toggle(Consumer::Recording), idle.clone()))
            .is_empty()
    );
    assert!(
        run.handle(input(Event::End(Consumer::Recording), idle.clone()))
            .is_empty()
    );
    assert!(run.handle(input(Event::Changed(Consumer::Recording), idle)).is_empty());
    assert_eq!(run.facts.view.viewing, None);
}

#[test]
fn a_recorded_screen_takes_the_video_area_with_its_name_and_mode() {
    let mut run = Run::new();
    let outs = run.handle(input(Event::Toggle(Consumer::Recording), sources(false)));
    assert_eq!(
        commands(&outs)[..2],
        [&Command::SetSession(Some(viewed_feed())), &Command::ClearVideo]
    );
    assert_eq!(
        notes(&outs),
        [
            &Note::NewSource,
            &Note::InfoDue,
            &Note::StateShown,
            &Note::ViewTap(Consumer::Recording, true)
        ]
    );
    let shown = controls(&outs);
    assert!(shown.recording_can && shown.recording_viewing);
    assert!(!shown.live_can && !shown.live_viewing);
    assert_eq!(shown.source, "LG ULTRAGEAR");
    assert!(!shown.mode.is_empty());
    assert_eq!(
        state(&outs).message,
        Message::Viewed {
            shows: Shows::Video,
            name: "LG ULTRAGEAR".into()
        }
    );
    assert_eq!(run.facts.view.viewing, Some(Consumer::Recording));
    assert_eq!(shown_name(&run.facts), Some("LG ULTRAGEAR".into()));
    // Pressed again while it shows (**Back to preview**): the preview's own device again.
    let outs = run.handle(input(Event::Toggle(Consumer::Recording), sources(false)));
    assert!(notes(&outs).contains(&&Note::ViewTap(Consumer::Recording, false)));
    assert_eq!(run.facts.view.viewing, None);
}

#[test]
fn an_apply_s_new_source_shows_when_the_live_s_source_showed() {
    let mut run = Run::new();
    // Not viewed when the Apply began: the new source does not take the video area.
    run.handle(input(Event::Swap, sources(true)));
    assert!(run.handle(input(Event::Swapped, sources(true))).is_empty());
    assert_eq!(run.facts.view.viewing, None);
    // Viewed, and the release ended the view meanwhile: the new source shows.
    run.handle(input(Event::Toggle(Consumer::Live), sources(true)));
    run.handle(input(Event::Swap, sources(true)));
    run.handle(input(Event::End(Consumer::Live), sources(true)));
    run.handle(input(Event::Swapped, sources(true)));
    assert_eq!(run.facts.view.viewing, Some(Consumer::Live));
    // Still viewed (the session opened again): the view follows it, once.
    run.handle(input(Event::Swap, sources(true)));
    let outs = run.handle(input(Event::Swapped, sources(true)));
    assert_eq!(
        commands(&outs)[..2],
        [
            &Command::SetSession(Some(Feed {
                session: 9,
                fps: 30.0,
                gpu_performance: true
            })),
            &Command::ClearVideo
        ]
    );
    assert_eq!(run.facts.view.viewing, Some(Consumer::Live));
    run.handle(input(Event::End(Consumer::Live), sources(true)));
    assert!(run.handle(input(Event::Swapped, sources(true))).is_empty());
}

fn shown_name(facts: &Facts) -> Option<String> {
    shown(facts).map(|s| s.name)
}

#[test]
fn the_last_pressed_wins_and_a_viewed_device_presents_through_the_hub() {
    let mut run = Run::new();
    run.handle(input(Event::Toggle(Consumer::Live), sources(true)));
    let outs = run.handle(input(Event::Toggle(Consumer::Recording), sources(true)));
    // The live's device is let go before the recording's screen shows.
    assert_eq!(
        commands(&outs)[..3],
        [
            &Command::MarkDevice {
                id: "cam".into(),
                viewed: false
            },
            &Command::SetSession(Some(viewed_feed())),
            &Command::ClearVideo
        ]
    );
    assert_eq!(run.facts.view.viewing, Some(Consumer::Recording));
    let outs = run.handle(input(Event::Toggle(Consumer::Live), sources(true)));
    assert_eq!(
        commands(&outs)[0],
        &Command::MarkDevice {
            id: "cam".into(),
            viewed: true
        }
    );
    let shown = controls(&outs);
    assert!(shown.recording_can && !shown.recording_viewing);
    assert!(shown.live_can && shown.live_viewing);
}

#[test]
fn back_to_preview_returns_the_preview_s_feed() {
    let mut run = Run::new();
    assert_eq!(
        commands(&run.handle(Event::PreviewOpened(PREVIEW))),
        [&Command::SetSession(Some(PREVIEW))]
    );
    run.handle(input(Event::Toggle(Consumer::Live), sources(true)));
    // The preview's device opens again meanwhile: its frames wait.
    assert!(run.handle(Event::PreviewOpened(PREVIEW)).is_empty());
    let outs = run.handle(input(Event::End(Consumer::Live), sources(true)));
    assert_eq!(
        commands(&outs)[..3],
        [
            &Command::MarkDevice {
                id: "cam".into(),
                viewed: false
            },
            &Command::SetSession(Some(PREVIEW)),
            &Command::ClearVideo
        ]
    );
    assert_eq!(notes(&outs), [&Note::NewSource, &Note::InfoDue, &Note::StateShown]);
    let shown = controls(&outs);
    assert!(shown.live_can && !shown.live_viewing);
    assert!(shown.source.is_empty() && shown.mode.is_empty());
    assert_eq!(run.facts.view.viewing, None);
    // Ending the other one, not viewed: nothing.
    assert!(
        run.handle(input(Event::End(Consumer::Recording), sources(true)))
            .is_empty()
    );
}

#[test]
fn a_minimized_window_shows_its_state_instead_of_frames() {
    let mut run = Run::new();
    run.handle(input(Event::Toggle(Consumer::Recording), sources(false)));
    let mut minimized = sources(false);
    minimized.recording.viewed = Some(viewed(Shows::Minimized));
    let outs = run.handle(input(Event::Changed(Consumer::Recording), minimized));
    assert_eq!(commands(&outs)[..2], [&Command::SetSession(None), &Command::ClearVideo]);
    assert_eq!(
        state(&outs).message,
        Message::Viewed {
            shows: Shows::Minimized,
            name: "LG ULTRAGEAR".into()
        }
    );
    // The bubbles describe nothing while no frame shows.
    assert_eq!(shown_name(&run.facts), None);
    // Another consumer's change is not shown.
    assert!(
        run.handle(input(Event::Changed(Consumer::Live), sources(true)))
            .is_empty()
    );
}

#[test]
fn the_footers_show_who_can_view() {
    let mut run = Run::new();
    let shown = controls(&run.handle(input(Event::Show, sources(true))));
    assert_eq!(
        shown,
        Controls {
            recording_can: true,
            recording_viewing: false,
            live_can: true,
            live_viewing: false,
            source: String::new(),
            mode: String::new(),
        }
    );
}

#[test]
fn the_preview_s_state_shows_when_nothing_is_viewed() {
    let mut run = Run::new();
    let continues = Sources {
        recording_continues: true,
        ..Sources::default()
    };
    let outs = run.handle(input(Event::ShowState, continues));
    assert_eq!(
        state(&outs),
        State {
            message: Message::Preview {
                state: PreviewState::NoSource,
                name: String::new(),
                waiting: false
            },
            continues: false,
        }
    );
    assert_eq!(notes(&outs), [&Note::InfoDue, &Note::StateShown]);
    assert_eq!(shown_name(&run.facts), None);
}

#[test]
fn a_closed_preview_lets_its_frames_go_unless_another_source_shows() {
    let mut run = Run::new();
    run.handle(Event::PreviewOpened(PREVIEW));
    let outs = run.handle(Event::PreviewClosed);
    assert_eq!(commands(&outs), [&Command::SetSession(None), &Command::ClearVideo]);
    assert_eq!(notes(&outs), [&Note::NewSource]);
    run.handle(Event::PreviewOpened(PREVIEW));
    run.handle(input(Event::Toggle(Consumer::Recording), sources(false)));
    assert!(run.handle(Event::PreviewClosed).is_empty());
    // Back to the preview: no feed now.
    let outs = run.handle(input(Event::End(Consumer::Recording), sources(false)));
    assert_eq!(commands(&outs)[0], &Command::SetSession(None));
}

#[test]
fn the_screen_taps_follow_what_shows() {
    let mut run = Run::new();
    let mut screens = sources(true);
    screens.live.screen = true;
    screens.live.device = None;
    let taps = |outs: &Outs| -> Vec<Note> {
        notes(outs)
            .into_iter()
            .filter(|note| matches!(note, Note::ViewTap(..)))
            .cloned()
            .collect()
    };
    let outs = run.handle(input(Event::Toggle(Consumer::Live), screens.clone()));
    assert_eq!(taps(&outs), [Note::ViewTap(Consumer::Live, true)]);
    // The other one's tap goes before this one's is made, after the video thread's session.
    let outs = run.handle(input(Event::Toggle(Consumer::Recording), screens.clone()));
    assert_eq!(
        taps(&outs),
        [
            Note::ViewTap(Consumer::Live, false),
            Note::ViewTap(Consumer::Recording, true)
        ]
    );
    // Its session changed: the tap is made again; another consumer's change does nothing.
    let outs = run.handle(input(Event::Changed(Consumer::Recording), screens.clone()));
    assert_eq!(taps(&outs), [Note::ViewTap(Consumer::Recording, true)]);
    assert!(
        run.handle(input(Event::Changed(Consumer::Live), screens.clone()))
            .is_empty()
    );
    let outs = run.handle(input(Event::End(Consumer::Recording), screens.clone()));
    assert_eq!(taps(&outs), [Note::ViewTap(Consumer::Recording, false)]);
    // A viewed device has no tap, and plays for the screens-on rule.
    let outs = run.handle(input(Event::Toggle(Consumer::Live), sources(true)));
    assert!(taps(&outs).is_empty());
    assert!(run.facts.view.device_plays);
    run.handle(input(Event::End(Consumer::Live), sources(true)));
    assert!(!run.facts.view.device_plays);
}

#[test]
fn the_test_video_plays_as_the_preview_s_session_and_stops_at_the_exit() {
    let mut run = Run::new();
    let video = TestVideo {
        width: 1920,
        height: 1080,
        fps: 60,
        gpu_performance: false,
    };
    let feed = Feed {
        session: 0,
        fps: 60.0,
        gpu_performance: false,
    };
    assert_eq!(
        commands(&run.handle(Event::TestVideo(video))),
        [&Command::SetSession(Some(feed)), &Command::PlayTestVideo(video)]
    );
    assert_eq!(commands(&run.handle(Event::Exiting)), [&Command::CloseTestVideo]);
}
