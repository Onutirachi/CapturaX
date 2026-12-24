use std::time::{Instant, SystemTime};

use record::pipeline::InputMemory;

use super::*;
use crate::core::Os;
use crate::features::screen_source::logic::{Hold, Holds, Target};

struct Run {
    tabs: SourceTabs,
    now: Instant,
    settings: settings::Settings,
    facts: Facts,
}

impl Run {
    fn new() -> Self {
        Self {
            tabs: SourceTabs::default(),
            now: Instant::now(),
            settings: settings::Settings::default(),
            facts: Facts::default(),
        }
    }

    fn handle(&mut self, event: Event) -> Outs {
        let ctx = Ctx {
            now: self.now,
            wall: SystemTime::UNIX_EPOCH,
            settings: &self.settings,
            facts: &self.facts,
            os: Os::Windows,
        };
        self.tabs.handle(event, &ctx)
    }

    /// The view handled, without the panels told what shows (its last out, checked on its own).
    fn view(&mut self, view: View) -> Outs {
        let mut outs = self.handle(Event::Viewed(view));
        let told = outs.pop();
        assert!(matches!(told, Some(Out::Tell(Note::PanelsViewed { .. }))), "{told:?}");
        outs
    }

    fn casts(&self) -> Casts {
        let mut facts = Facts::default();
        self.tabs.publish(&mut facts);
        facts.source_tabs
    }

    /// The commands of `outs`, without the cards shown.
    fn commands(outs: &Outs) -> Vec<&Command> {
        outs.iter()
            .filter_map(|out| match out {
                Out::Do(Command::ShowCards(_) | Command::ShowCast(..)) => None,
                Out::Do(command) => Some(command),
                _ => None,
            })
            .collect()
    }

    /// The panel's Screen or window tab shows, with `token` saved, and the restore is answered.
    fn restored(&mut self, panel: Panel, token: &str) -> Outs {
        self.settings.recording.portal_token = token.into();
        self.settings.live.portal_token = token.into();
        self.view(cast_view(panel));
        self.handle(Event::Cast {
            panel,
            asked: true,
            news: started(None),
        })
    }
}

fn screen(path: &str, left: i32) -> Screen {
    Screen {
        path: path.into(),
        model: format!("model {path}"),
        left,
        top: 0,
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        handle: 1,
    }
}

fn window(handle: u64, app: &str, minimized: bool) -> Window {
    Window {
        handle,
        process_id: 1,
        app: app.into(),
        title: format!("{app} window"),
        icon: None,
        width: 800,
        height: 600,
        minimized,
        screen: 1,
    }
}

fn rgba() -> Rgba {
    Rgba {
        width: 2,
        height: 2,
        pixels: vec![0; 16],
    }
}

fn cards_view(panel: Panel, tab: SourceTab) -> View {
    View {
        cards: Some((panel, tab)),
        ..View::default()
    }
}

fn cast_view(panel: Panel) -> View {
    View {
        record_cast: panel == Panel::Record,
        stream_cast: panel == Panel::Stream,
        ..View::default()
    }
}

fn started(token: Option<&str>) -> CastNews {
    CastNews::Started {
        name: ShownName::Given("Game".into()),
        window: false,
        size: (2560, 1440),
        token: token.map(Into::into),
    }
}

fn shown_cards(outs: &Outs) -> Option<&Cards> {
    outs.iter().find_map(|out| match out {
        Out::Do(Command::ShowCards(cards)) => Some(cards),
        _ => None,
    })
}

fn shown_cast(outs: &Outs, panel: Panel) -> Option<Option<CastCard>> {
    outs.iter().find_map(|out| match out {
        Out::Do(Command::ShowCast(shown, card)) if *shown == panel => Some(card.clone()),
        _ => None,
    })
}

#[test]
fn a_card_tab_that_shows_shows_its_cards_and_reads_its_list_then_again_on_time() {
    let mut run = Run::new();
    assert_eq!(run.tabs.next_wake(), None);
    let outs = run.view(cards_view(Panel::Record, SourceTab::Screens));
    assert!(shown_cards(&outs).is_some());
    assert_eq!(Run::commands(&outs), [&Command::List(SourceTab::Screens)]);
    assert_eq!(run.tabs.next_wake(), Some(run.now + SCREENS_EVERY));

    // The list came: its images are wanted, the cards show it by place.
    let outs = run.handle(Event::Screens(vec![screen("b", 1920), screen("a", 0)]));
    let cards = shown_cards(&outs).expect("cards");
    let paths: Vec<&str> = cards.record.screens.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["a", "b"]);
    assert_eq!(cards.record.screens, cards.stream.screens);
    let wanted = vec![Thumbnail::Screen("a".into()), Thumbnail::Screen("b".into())];
    assert_eq!(
        Run::commands(&outs),
        [&Command::Prune(wanted.clone()), &Command::Thumbnails(wanted)]
    );

    // A tick before its time reads nothing; at its time the list is read again.
    assert!(run.handle(Event::Tick).is_empty());
    run.now += SCREENS_EVERY;
    assert_eq!(
        Run::commands(&run.handle(Event::Tick)),
        [&Command::List(SourceTab::Screens)]
    );
    // While it is read, a tick only schedules the next.
    run.now += SCREENS_EVERY;
    assert!(run.handle(Event::Tick).is_empty());
    assert_eq!(run.tabs.next_wake(), Some(run.now + SCREENS_EVERY));
    // A worker that did not start lets the next tick read it.
    assert!(run.handle(Event::ListFailed).is_empty());
    run.now += SCREENS_EVERY;
    assert_eq!(
        Run::commands(&run.handle(Event::Tick)),
        [&Command::List(SourceTab::Screens)]
    );

    // A new list keeps the cards' places: the screen gone is dropped, a new one goes last.
    let outs = run.handle(Event::Screens(vec![screen("c", -1920), screen("b", 1920)]));
    let paths: Vec<&str> = shown_cards(&outs)
        .expect("cards")
        .record
        .screens
        .iter()
        .map(|c| c.path.as_str())
        .collect();
    assert_eq!(paths, ["b", "c"]);
}

#[test]
fn a_card_tab_that_stops_showing_stops_its_list_and_images() {
    let mut run = Run::new();
    run.view(cards_view(Panel::Record, SourceTab::Windows));
    run.handle(Event::Windows(vec![window(1, "game", false), window(2, "chat", true)]));
    // The other panel on the same tab keeps the list and its schedule.
    let outs = run.view(cards_view(Panel::Stream, SourceTab::Windows));
    assert!(Run::commands(&outs).is_empty());
    let outs = run.view(View::default());
    assert_eq!(Run::commands(&outs), [&Command::Thumbnails(Vec::new())]);
    assert_eq!(run.tabs.next_wake(), None);
    run.now += WINDOWS_EVERY;
    assert!(run.handle(Event::Tick).is_empty());
}

#[test]
fn the_windows_tab_wants_images_of_windows_not_minimized_and_keeps_their_icons() {
    let mut run = Run::new();
    run.view(cards_view(Panel::Stream, SourceTab::Windows));
    let outs = run.handle(Event::Windows(vec![window(1, "game", false), window(2, "chat", true)]));
    assert_eq!(
        Run::commands(&outs),
        [
            &Command::Icons(vec![(1, None), (2, None)]),
            &Command::Prune(vec![Thumbnail::Window(1), Thumbnail::Window(2)]),
            &Command::Thumbnails(vec![Thumbnail::Window(1)]),
        ]
    );
    assert_eq!(shown_cards(&outs).expect("cards").stream.windows.len(), 2);
}

#[test]
fn an_image_is_kept_only_for_an_item_listed_and_wanted() {
    let mut run = Run::new();
    run.view(cards_view(Panel::Stream, SourceTab::Windows));
    run.handle(Event::Windows(vec![window(1, "game", false), window(2, "chat", true)]));
    let outs = run.handle(Event::Image(Thumbnail::Window(1), rgba()));
    assert_eq!(
        Run::commands(&outs),
        [&Command::KeepImage {
            item: Thumbnail::Window(1),
            rgba: rgba(),
            panel: Panel::Stream,
        }]
    );
    assert!(shown_cards(&outs).is_some());
    // Minimized (not wanted), not listed, or taken after the tab closed: dropped.
    assert!(run.handle(Event::Image(Thumbnail::Window(2), rgba())).is_empty());
    assert!(run.handle(Event::Image(Thumbnail::Window(9), rgba())).is_empty());
    run.view(View::default());
    assert!(run.handle(Event::Image(Thumbnail::Window(1), rgba())).is_empty());
}

#[test]
fn a_card_picked_is_told_with_its_screen_or_window() {
    let mut run = Run::new();
    run.view(cards_view(Panel::Record, SourceTab::Screens));
    run.handle(Event::Screens(vec![screen("a", 0)]));
    run.handle(Event::Windows(vec![window(7, "game", false)]));
    assert_eq!(
        run.handle(Event::PickScreen(Panel::Record, 0)),
        [Out::Tell(Note::SourcePicked(Panel::Record, Pick::Screen("a".into())))]
    );
    assert_eq!(
        run.handle(Event::PickWindow(Panel::Stream, 0)),
        [Out::Tell(Note::SourcePicked(
            Panel::Stream,
            Pick::Window {
                handle: 7,
                app: "game".into()
            }
        ))]
    );
    // An index past the cards picks nothing.
    assert!(run.handle(Event::PickScreen(Panel::Record, 1)).is_empty());
    assert!(run.handle(Event::PickWindow(Panel::Record, 1)).is_empty());
}

#[test]
fn each_panel_s_cards_mark_its_own_choice() {
    let mut run = Run::new();
    run.settings.recording.source = settings::RecordSource::Screen;
    run.settings.recording.screen = "a".into();
    run.view(cards_view(Panel::Record, SourceTab::Screens));
    run.handle(Event::Screens(vec![screen("a", 0)]));
    run.handle(Event::Windows(vec![window(7, "game", false)]));
    let outs = run.handle(Event::Show);
    let cards = shown_cards(&outs).expect("cards");
    assert!(cards.record.screens[0].chosen);
    assert!(!cards.stream.screens[0].chosen);
    // The live's window picked in this run: its card is chosen, the recording's screen stays.
    run.facts.live.window = Some(7);
    let outs = run.handle(Event::Show);
    let cards = shown_cards(&outs).expect("cards");
    assert!(cards.record.screens[0].chosen && !cards.record.windows[0].chosen);
    assert!(cards.stream.windows[0].chosen);
    // The recording's window picked: its screen card is no longer chosen.
    run.facts.recording.window = Some(7);
    let outs = run.handle(Event::Show);
    let cards = shown_cards(&outs).expect("cards");
    assert!(!cards.record.screens[0].chosen && cards.record.windows[0].chosen);
}

#[test]
fn a_tab_that_shows_restores_its_saved_source_once_per_run() {
    for panel in PANELS {
        let mut run = Run::new();
        run.settings.recording.portal_token = "saved".into();
        run.settings.live.portal_token = "saved".into();
        let outs = run.view(cast_view(panel));
        assert_eq!(
            outs,
            [
                Out::Do(Command::Ask {
                    panel,
                    token: Some("saved".into()),
                    picker: false
                }),
                Out::Do(Command::ShowCasting(panel, true)),
            ]
        );
        // Its answer: the card, its image, the panel's Devices tab; the source stays as chosen.
        let outs = run.handle(Event::Cast {
            panel,
            asked: true,
            news: started(None),
        });
        assert_eq!(
            Run::commands(&outs),
            [
                &Command::Opened(panel),
                &Command::ClearCastImage(panel),
                &Command::TakeImage(panel),
                &Command::ShowCasting(panel, false),
            ]
        );
        assert!(outs.contains(&Out::Tell(Note::PanelCastChanged(panel))));
        assert!(!outs.iter().any(|out| matches!(out, Out::Save(_))));
        let card = shown_cast(&outs, panel).flatten().expect("card");
        assert_eq!((card.name.as_str(), card.size), ("Game", Some((2560, 1440))));
        let cast = run.casts();
        assert_eq!(
            cast.get(panel),
            &PanelCast {
                source: Some((ShownName::Given("Game".into()), (2560, 1440))),
                open: true,
            }
        );

        // Hidden: the stream closes, the card stays; shown again, nothing is restored.
        let outs = run.view(View::default());
        assert_eq!(
            outs,
            [
                Out::Do(Command::Close(panel)),
                Out::Do(Command::ShowCasting(panel, false))
            ]
        );
        assert!(!run.casts().get(panel).open);
        assert!(run.view(cast_view(panel)).is_empty());
    }
}

#[test]
fn no_restore_without_a_token_or_while_the_consumer_holds_its_own_cast() {
    let mut run = Run::new();
    assert!(run.view(cast_view(Panel::Record)).is_empty());

    let mut run = Run::new();
    run.settings.recording.portal_token = "saved".into();
    run.facts.screen_source = Holds {
        recording: Some(Hold::new(
            Target::Portal,
            ShownName::Screen,
            (1920, 1080, 0),
            InputMemory::System,
            (None, None),
        )),
        live: None,
    };
    assert!(run.view(cast_view(Panel::Record)).is_empty());
    // The live's tab is free.
    run.settings.live.portal_token = "saved".into();
    assert!(!run.view(cast_view(Panel::Stream)).is_empty());
}

#[test]
fn choose_opens_the_picker_once_and_its_choice_becomes_the_source_with_its_token() {
    let mut run = Run::new();
    run.view(cast_view(Panel::Stream));
    assert_eq!(
        run.handle(Event::Choose(Panel::Stream)),
        [
            Out::Do(Command::Ask {
                panel: Panel::Stream,
                token: None,
                picker: true
            }),
            Out::Do(Command::ShowCasting(Panel::Stream, true)),
        ]
    );
    assert!(run.handle(Event::Choose(Panel::Stream)).is_empty());
    let outs = run.handle(Event::Cast {
        panel: Panel::Stream,
        asked: true,
        news: started(Some("new")),
    });
    assert_eq!(outs[0], Out::Do(Command::Opened(Panel::Stream)));
    assert_eq!(outs[1], Out::Save(Edit::Token(Panel::Stream, "new".into())));
    assert!(outs.contains(&Out::Tell(Note::SourcePicked(Panel::Stream, Pick::Cast))));
    // The card shows chosen once the source is saved.
    run.settings.live.source = settings::RecordSource::Screen;
    let outs = run.handle(Event::Show);
    assert!(shown_cast(&outs, Panel::Stream).flatten().expect("card").chosen);
    assert_eq!(shown_cast(&outs, Panel::Record), Some(None));
    // A click on the card picks it again; no card, nothing.
    assert_eq!(
        run.handle(Event::CastPicked(Panel::Stream)),
        [Out::Tell(Note::SourcePicked(Panel::Stream, Pick::Cast))]
    );
    assert!(run.handle(Event::CastPicked(Panel::Record)).is_empty());
}

#[test]
fn a_picker_not_answered_keeps_the_source_and_one_without_a_portal_says_so() {
    for news in [CastNews::Cancelled, CastNews::Closed, CastNews::Failed("denied".into())] {
        let mut run = Run::new();
        run.view(cast_view(Panel::Record));
        run.handle(Event::Choose(Panel::Record));
        let outs = run.handle(Event::Cast {
            panel: Panel::Record,
            asked: true,
            news,
        });
        assert_eq!(
            outs,
            [
                Out::Do(Command::CloseAsking(Panel::Record)),
                Out::Do(Command::ShowCast(Panel::Record, None)),
                Out::Do(Command::ShowCasting(Panel::Record, false)),
            ]
        );
        assert_eq!(run.casts(), Casts::default());
    }
    let mut run = Run::new();
    run.handle(Event::Choose(Panel::Record));
    let outs = run.handle(Event::Cast {
        panel: Panel::Record,
        asked: true,
        news: CastNews::Unavailable,
    });
    assert_eq!(
        Run::commands(&outs),
        [
            &Command::CloseAsking(Panel::Record),
            &Command::Unavailable(Panel::Record),
            &Command::ShowCasting(Panel::Record, false),
        ]
    );
}

#[test]
fn the_system_s_stop_closes_the_stream_and_its_card() {
    let mut run = Run::new();
    run.restored(Panel::Record, "saved");
    // Another event of the open stream changes nothing.
    assert!(
        run.handle(Event::Cast {
            panel: Panel::Record,
            asked: false,
            news: CastNews::Cancelled,
        })
        .is_empty()
    );
    let outs = run.handle(Event::Cast {
        panel: Panel::Record,
        asked: false,
        news: CastNews::Closed,
    });
    assert_eq!(
        outs,
        [
            Out::Do(Command::CloseOpen(Panel::Record)),
            Out::Do(Command::ClearCastImage(Panel::Record)),
            Out::Do(Command::ShowCast(Panel::Record, None)),
        ]
    );
    assert_eq!(run.casts(), Casts::default());
}

#[test]
fn the_card_s_image_session_gives_its_size_and_first_frame() {
    let mut run = Run::new();
    run.restored(Panel::Stream, "saved");
    let outs = run.handle(Event::Shot {
        panel: Panel::Stream,
        number: 3,
        event: ScreenEvent::Playing {
            width: 1280,
            height: 720,
            fps: 60,
        },
    });
    assert_eq!(
        shown_cast(&outs, Panel::Stream).flatten().expect("card").size,
        Some((1280, 720))
    );
    assert_eq!(outs.last(), Some(&Out::Tell(Note::PanelCastChanged(Panel::Stream))));
    assert_eq!(
        run.casts().stream.source,
        Some((ShownName::Given("Game".into()), (1280, 720)))
    );
    let still = Still {
        width: 2,
        height: 1,
        rgb: vec![0; 6],
    };
    let outs = run.handle(Event::ShotFrame {
        panel: Panel::Stream,
        number: 3,
        still: Some(still.clone()),
    });
    assert_eq!(
        Run::commands(&outs),
        [
            &Command::CloseShot(Panel::Stream),
            &Command::KeepCastImage(Panel::Stream, still)
        ]
    );
    assert!(shown_cast(&outs, Panel::Stream).is_some());
    // A frame not read, or an error: the session closes, the card keeps no image.
    assert_eq!(
        run.handle(Event::ShotFrame {
            panel: Panel::Stream,
            number: 4,
            still: None,
        }),
        [Out::Do(Command::CloseShot(Panel::Stream))]
    );
    assert_eq!(
        run.handle(Event::Shot {
            panel: Panel::Stream,
            number: 4,
            event: ScreenEvent::Error("gone".into()),
        }),
        [Out::Do(Command::CloseShot(Panel::Stream))]
    );
}

#[test]
fn a_stream_taken_by_start_and_handed_back_stays_while_the_tab_shows() {
    let mut run = Run::new();
    run.restored(Panel::Record, "saved");
    assert_eq!(
        run.handle(Event::Lend(Panel::Record)),
        [Out::Do(Command::Lend(Panel::Record))]
    );
    assert!(!run.casts().record.open);
    // Another pick replaced a live's cast: what it let go of closes.
    assert_eq!(
        run.handle(Event::Discard(Panel::Stream)),
        [Out::Do(Command::Discard(Panel::Stream))]
    );
    // The recording let its source go: the executor takes back what the cast service keeps.
    assert_eq!(
        run.handle(Event::Return(Panel::Record)),
        [Out::Do(Command::TakeBack(Panel::Record))]
    );
    let stream = Stream {
        name: ShownName::Window,
        window: true,
        size: (0, 0),
    };
    // The card it had stays: no new image.
    let outs = run.handle(Event::HandedBack(Panel::Record, stream.clone()));
    assert_eq!(Run::commands(&outs), [&Command::KeepHandedBack(Panel::Record)]);
    assert!(run.casts().record.open);
    // Something already open: the one handed back closes.
    assert_eq!(
        run.handle(Event::HandedBack(Panel::Record, stream.clone())),
        [Out::Do(Command::CloseHandedBack(Panel::Record))]
    );

    // A tab that shows with no card makes one and takes its image.
    let mut run = Run::new();
    run.view(cast_view(Panel::Stream));
    let outs = run.handle(Event::HandedBack(Panel::Stream, stream.clone()));
    assert_eq!(
        Run::commands(&outs),
        [
            &Command::KeepHandedBack(Panel::Stream),
            &Command::TakeImage(Panel::Stream)
        ]
    );
    let card = shown_cast(&outs, Panel::Stream).flatten().expect("card");
    assert_eq!((card.name.as_str(), card.window, card.size), ("", true, None));
    // A tab that does not show: it closes.
    let mut run = Run::new();
    assert_eq!(
        run.handle(Event::HandedBack(Panel::Stream, stream)),
        [Out::Do(Command::CloseHandedBack(Panel::Stream))]
    );
}

#[test]
fn the_quit_closes_both_panels_portal_sessions() {
    let mut run = Run::new();
    run.restored(Panel::Record, "saved");
    assert_eq!(
        run.handle(Event::Exiting),
        [
            Out::Do(Command::Close(Panel::Record)),
            Out::Do(Command::ShowCasting(Panel::Record, false)),
            Out::Do(Command::Close(Panel::Stream)),
            Out::Do(Command::ShowCasting(Panel::Stream, false)),
        ]
    );
    assert!(!run.casts().record.open);
}

#[test]
fn a_token_is_saved_for_its_panel() {
    let mut saved = settings::Settings::default();
    Edit::Token(Panel::Record, "r".into()).apply(&mut saved);
    Edit::Token(Panel::Stream, "s".into()).apply(&mut saved);
    assert_eq!(
        (saved.recording.portal_token.as_str(), saved.live.portal_token.as_str()),
        ("r", "s")
    );
}

#[test]
fn the_cast_tab_asked_shows_in_the_source_category_and_the_window_when_it_opened() {
    let mut run = Run::new();
    // Asked: the Source category saved, the executor shows the tab.
    assert_eq!(
        run.handle(Event::CastTab(Panel::Record)),
        [
            Out::Save(Edit::SourceCategory(Panel::Record)),
            Out::Do(Command::ShowCastTab(Panel::Record))
        ]
    );
    let mut settings = settings::Settings::default();
    settings.recording.category = settings::RecordCategory::Audio;
    settings.live.category = settings::LiveCategory::Access;
    Edit::SourceCategory(Panel::Record).apply(&mut settings);
    Edit::SourceCategory(Panel::Stream).apply(&mut settings);
    assert_eq!(settings.recording.category, settings::RecordCategory::Source);
    assert_eq!(settings.live.category, settings::LiveCategory::Source);
    // Shown, the panel opened: the window shows, then the tab is followed as any view.
    run.settings.live.portal_token = "saved".into();
    let outs = run.handle(Event::CastTabShown {
        view: cast_view(Panel::Stream),
        window: true,
    });
    assert_eq!(outs.first(), Some(&Out::Tell(Note::WindowAsked)));
    assert!(outs.len() > 1);
    // The Record panel already open: no window asked.
    let mut run = Run::new();
    let outs = run.handle(Event::CastTabShown {
        view: cast_view(Panel::Record),
        window: false,
    });
    assert!(!outs.contains(&Out::Tell(Note::WindowAsked)));
}

#[test]
fn the_view_is_read_then_told_and_the_record_panel_locks_while_recording() {
    let mut run = Run::new();
    assert_eq!(run.handle(Event::ViewChanged), [Out::Do(Command::ReadView)]);
    let view = View {
        record_open: true,
        ..View::default()
    };
    let outs = run.handle(Event::Viewed(view));
    assert_eq!(
        outs.last(),
        Some(&Out::Tell(Note::PanelsViewed {
            record: true,
            stream: false
        }))
    );
    // While recording the Record panel's tabs pick nothing (FR-004); the Stream panel's still do.
    run.handle(Event::Screens(vec![screen("a", 0)]));
    run.facts.recording.phase = crate::features::recording::logic::Phase::Recording;
    for event in [
        Event::PickScreen(Panel::Record, 0),
        Event::PickWindow(Panel::Record, 0),
        Event::Choose(Panel::Record),
        Event::CastPicked(Panel::Record),
    ] {
        assert!(run.handle(event).is_empty());
    }
    assert!(!run.handle(Event::PickScreen(Panel::Stream, 0)).is_empty());
}
