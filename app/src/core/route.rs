//! The routing table: which features hear a [`Note`], in which order (FR-008, research R8). One
//! pure function, so every flow between features can be read in one place and is tested.

use std::time::Instant;

use super::{Msg, Note};
use crate::app::UserEvent;
use crate::features::{appearance, bubbles, hotkeys, notices, preview, screenshot, tray, view, window};

/// When each feature with a wake asks for its next tick ([`super::Logic::next_wake`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Wakes {
    pub window: Option<Instant>,
    pub screenshot: Option<Instant>,
    pub preview: Option<Instant>,
    pub bubbles: Option<Instant>,
}

impl Wakes {
    /// The earliest of them.
    pub fn earliest(&self) -> Option<Instant> {
        [self.window, self.screenshot, self.preview, self.bubbles]
            .into_iter()
            .flatten()
            .min()
    }
}

/// The ticks a [`Msg::Tick`] at `now` becomes: each feature whose wake came, in a fixed order
/// (research R8 case 7). The window first: its fullscreen leave came after the UI update and
/// before the screenshot's time in the loop's old order. The preview's relist, wake and access
/// checks come before `App`'s recording and live ticks, display hold and audio access check,
/// which run after the features' ticks until they move (an accepted difference, T019).
pub fn ticks(wakes: Wakes, now: Instant) -> Vec<Msg> {
    let due = |wake: Option<Instant>| wake.is_some_and(|at| at <= now);
    [
        due(wakes.window).then_some(Msg::Window(window::Event::Tick)),
        due(wakes.screenshot).then_some(Msg::Screenshot(screenshot::Event::Tick)),
        due(wakes.preview).then_some(Msg::Preview(preview::Event::Tick)),
        due(wakes.bubbles).then_some(Msg::Bubbles(bubbles::Event::Tick)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The messages `note` becomes, in the order the listeners get them.
pub fn route(note: Note) -> Vec<Msg> {
    match note {
        // Every text Rust handed out is read again from the new catalog, the tray's first as before;
        // the appearance hears it last, to end the switch's timing once everything shows the
        // language (FR-022, FR-024).
        Note::LanguageChanged => vec![
            Msg::Tray(tray::Event::LanguageChanged),
            Msg::Hotkeys(hotkeys::Event::LanguageChanged),
            Msg::Preview(preview::Event::LanguageChanged),
            Msg::Legacy(UserEvent::LanguageChanged),
            Msg::Notices(notices::Event::LanguageChanged),
            Msg::Appearance(appearance::Event::LanguageShown),
        ],
        Note::ShowNotice(notice) => vec![Msg::Notices(notices::Event::Show(notice))],
        // Until the preview, the recording and the live move, `App` runs the actions: it tells the
        // screenshot what they show.
        Note::HotkeyPressed(action) => vec![Msg::Legacy(UserEvent::HotkeyPressed(action))],
        // Until the event sounds and the preview move, `App` answers these.
        Note::PlaySound(sound) => vec![Msg::Legacy(UserEvent::PlaySound(sound))],
        Note::ScreenshotDue => vec![Msg::Legacy(UserEvent::ScreenshotDue)],
        // The notices first, as the window's focus reached them before the hotkeys.
        Note::WindowFocus(focused) => {
            let mut msgs = vec![Msg::Notices(notices::Event::Focus(focused))];
            if !focused {
                msgs.push(Msg::Hotkeys(hotkeys::Event::FocusLost));
            }
            msgs
        }
        // Until the power's inputs, the preview and the quit move, `App` answers these.
        Note::WindowShown => vec![Msg::Legacy(UserEvent::WindowShown)],
        // The screens-on rule reads the preview before it closes its device, as before.
        Note::WindowHidden => vec![
            Msg::Legacy(UserEvent::WindowHidden),
            Msg::Preview(preview::Event::WindowHidden),
        ],
        Note::WindowGone => vec![
            Msg::Notices(notices::Event::Focus(false)),
            Msg::Legacy(UserEvent::WindowGone),
        ],
        Note::QuitAsked => vec![Msg::Legacy(UserEvent::Quit)],
        // The video area's feed first, then the sound, which `App` answers until it moves.
        Note::PreviewClosed { session, sound } => vec![
            Msg::View(view::Event::PreviewClosed),
            Msg::Legacy(UserEvent::PreviewClosed { session, sound }),
        ],
        Note::PreviewOpened { session, device, feed } => vec![
            Msg::View(view::Event::PreviewOpened(feed)),
            Msg::Legacy(UserEvent::PreviewOpened { session, device }),
        ],
        // Until the sound and the recording and live panels move, `App` answers these.
        Note::PreviewJoined { number, seen } => vec![Msg::Legacy(UserEvent::PreviewJoined { number, seen })],
        // The bubbles' wait first: the state message shows them (or not) at once. Until the
        // recording and the live move, `App` hands the view their sources with the state message.
        Note::PreviewState { plays } => vec![
            Msg::Bubbles(bubbles::Event::PreviewState { plays }),
            Msg::Legacy(UserEvent::PreviewState),
        ],
        Note::PreviewChanged => vec![Msg::Legacy(UserEvent::PreviewChanged)],
        Note::MenusPicked => vec![Msg::Legacy(UserEvent::MenusPicked)],
        // The bubbles read what the video area shows themselves.
        Note::InfoDue => vec![Msg::Bubbles(bubbles::Event::Show)],
        Note::NewSource => vec![Msg::Bubbles(bubbles::Event::NewSource)],
        // Until the sound and the power move, `App` shows the audio state and tells the power.
        Note::StateShown => vec![Msg::Legacy(UserEvent::StateShown)],
        #[cfg(test)]
        Note::Probe(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use settings::Store;

    use super::*;
    use crate::core::router::{Features, Router, Turn};
    use crate::core::{Ctx, Facts, Logic as _};

    #[test]
    fn a_probe_reaches_no_feature() {
        assert!(route(Note::Probe(1)).is_empty());
    }

    #[test]
    fn a_language_change_reaches_the_tray_and_the_hotkeys_first_and_the_appearance_last() {
        let msgs = route(Note::LanguageChanged);
        assert!(matches!(
            msgs.as_slice(),
            [
                Msg::Tray(tray::Event::LanguageChanged),
                Msg::Hotkeys(hotkeys::Event::LanguageChanged),
                Msg::Preview(preview::Event::LanguageChanged),
                Msg::Legacy(UserEvent::LanguageChanged),
                Msg::Notices(notices::Event::LanguageChanged),
                Msg::Appearance(appearance::Event::LanguageShown)
            ]
        ));
    }

    #[test]
    fn a_hotkey_press_runs_its_action_in_the_app() {
        let msgs = route(Note::HotkeyPressed(hotkeys::Action::Record));
        assert!(matches!(
            msgs.as_slice(),
            [Msg::Legacy(UserEvent::HotkeyPressed(hotkeys::Action::Record))]
        ));
    }

    #[test]
    fn the_screenshot_s_asks_reach_the_app() {
        let sound = audio::sound::Sound::Screenshot;
        assert!(matches!(
            route(Note::PlaySound(sound)).as_slice(),
            [Msg::Legacy(UserEvent::PlaySound(audio::sound::Sound::Screenshot))]
        ));
        assert!(matches!(
            route(Note::ScreenshotDue).as_slice(),
            [Msg::Legacy(UserEvent::ScreenshotDue)]
        ));
    }

    #[test]
    fn the_window_s_focus_reaches_the_notices_and_its_loss_the_hotkeys() {
        assert!(matches!(
            route(Note::WindowFocus(true)).as_slice(),
            [Msg::Notices(notices::Event::Focus(true))]
        ));
        assert!(matches!(
            route(Note::WindowFocus(false)).as_slice(),
            [
                Msg::Notices(notices::Event::Focus(false)),
                Msg::Hotkeys(hotkeys::Event::FocusLost)
            ]
        ));
    }

    #[test]
    fn the_window_s_changes_reach_the_app() {
        assert!(matches!(
            route(Note::WindowShown).as_slice(),
            [Msg::Legacy(UserEvent::WindowShown)]
        ));
        // Hidden: the screens-on rule reads the preview before it closes its device.
        assert!(matches!(
            route(Note::WindowHidden).as_slice(),
            [
                Msg::Legacy(UserEvent::WindowHidden),
                Msg::Preview(preview::Event::WindowHidden)
            ]
        ));
        assert!(matches!(
            route(Note::QuitAsked).as_slice(),
            [Msg::Legacy(UserEvent::Quit)]
        ));
        // Gone: event notices go to the system before the window is dropped.
        assert!(matches!(
            route(Note::WindowGone).as_slice(),
            [
                Msg::Notices(notices::Event::Focus(false)),
                Msg::Legacy(UserEvent::WindowGone)
            ]
        ));
    }

    #[test]
    fn a_notice_reaches_the_notices() {
        let msgs = route(Note::ShowNotice(notices::EventNotice::NotLive));
        assert!(matches!(
            msgs.as_slice(),
            [Msg::Notices(notices::Event::Show(notices::EventNotice::NotLive))]
        ));
    }

    #[test]
    fn the_preview_s_notes_reach_the_view_and_the_app_in_order() {
        assert!(matches!(
            route(Note::PreviewClosed {
                session: Some(3),
                sound: false
            })
            .as_slice(),
            [
                Msg::View(view::Event::PreviewClosed),
                Msg::Legacy(UserEvent::PreviewClosed {
                    session: Some(3),
                    sound: false
                })
            ]
        ));
        let feed = crate::render::Feed {
            session: 9,
            fps: 60.0,
            gpu_performance: true,
        };
        let device = capture::Device::described("v4l2:1", "Card", Vec::new());
        assert!(matches!(
            route(Note::PreviewOpened {
                session: 3,
                device,
                feed
            })
            .as_slice(),
            [
                Msg::View(view::Event::PreviewOpened(crate::render::Feed { session: 9, .. })),
                Msg::Legacy(UserEvent::PreviewOpened { session: 3, .. })
            ]
        ));
        let seen = crate::sources::Seen::default();
        assert!(matches!(
            route(Note::PreviewJoined { number: 9, seen }).as_slice(),
            [Msg::Legacy(UserEvent::PreviewJoined { number: 9, .. })]
        ));
        assert!(matches!(
            route(Note::PreviewState { plays: true }).as_slice(),
            [
                Msg::Bubbles(bubbles::Event::PreviewState { plays: true }),
                Msg::Legacy(UserEvent::PreviewState)
            ]
        ));
        assert!(matches!(
            route(Note::PreviewChanged).as_slice(),
            [Msg::Legacy(UserEvent::PreviewChanged)]
        ));
        assert!(matches!(
            route(Note::MenusPicked).as_slice(),
            [Msg::Legacy(UserEvent::MenusPicked)]
        ));
    }

    #[test]
    fn the_bubbles_show_what_the_video_area_shows() {
        assert!(matches!(
            route(Note::InfoDue).as_slice(),
            [Msg::Bubbles(bubbles::Event::Show)]
        ));
        assert!(matches!(
            route(Note::NewSource).as_slice(),
            [Msg::Bubbles(bubbles::Event::NewSource)]
        ));
    }

    #[test]
    fn the_view_s_state_message_reaches_the_app() {
        assert!(matches!(
            route(Note::StateShown).as_slice(),
            [Msg::Legacy(UserEvent::StateShown)]
        ));
    }

    #[test]
    fn a_tick_reaches_the_due_features_window_first_then_screenshot_preview_bubbles() {
        // Research R8 case 7, the part moved so far.
        let now = Instant::now();
        let all = Wakes {
            window: Some(now),
            screenshot: Some(now - Duration::from_secs(1)),
            preview: Some(now),
            bubbles: Some(now),
        };
        assert!(matches!(
            ticks(all, now).as_slice(),
            [
                Msg::Window(window::Event::Tick),
                Msg::Screenshot(screenshot::Event::Tick),
                Msg::Preview(preview::Event::Tick),
                Msg::Bubbles(bubbles::Event::Tick)
            ]
        ));
        assert_eq!(all.earliest(), Some(now - Duration::from_secs(1)));

        // Only the features whose wake came; a feature with no wake never ticks.
        let some = Wakes {
            window: None,
            screenshot: Some(now + Duration::from_secs(1)),
            preview: Some(now),
            bubbles: Some(now - Duration::from_millis(1)),
        };
        assert!(matches!(
            ticks(some, now).as_slice(),
            [Msg::Preview(preview::Event::Tick), Msg::Bubbles(bubbles::Event::Tick)]
        ));
        assert!(ticks(Wakes::default(), now).is_empty());
        assert_eq!(Wakes::default().earliest(), None);
    }

    /// The real router and routing table with the preview's real logic; its executor is a fake
    /// hub, which answers an open at once, and every other feature only records what reached it.
    struct PreviewRun {
        preview: preview::Preview,
        /// The preview's commands, in the order its executor ran them.
        ran: Vec<preview::logic::Command>,
        /// Every message for another feature, in the order it came.
        others: Vec<Msg>,
        /// What the fake hub answers to an open: the session was running, with what it reported.
        joined: Option<crate::sources::Seen>,
    }

    impl PreviewRun {
        fn new(joined: Option<crate::sources::Seen>) -> Self {
            Self {
                preview: preview::Preview::new(false, Instant::now()),
                ran: Vec::new(),
                others: Vec::new(),
                joined,
            }
        }

        /// Queues `events` for the preview and drains.
        fn drain(&mut self, router: &mut Router<Msg>, store: &Store, events: Vec<preview::Event>) {
            for event in events {
                router.queue(Msg::Preview(event));
            }
            router.drain(self, store);
        }
    }

    impl Features for PreviewRun {
        type Msg = Msg;

        fn spread(&self, msg: &Msg, now: Instant) -> Option<Vec<Msg>> {
            match msg {
                Msg::Tick => Some(ticks(
                    Wakes {
                        preview: self.preview.next_wake(),
                        ..Wakes::default()
                    },
                    now,
                )),
                Msg::Quit => Some(Vec::new()),
                _ => None,
            }
        }

        fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
            let Msg::Preview(event) = msg else {
                self.others.push(msg);
                return;
            };
            let input = preview::Input {
                event,
                camera: capture::Access::Allowed,
            };
            // As `features::Bound` drives it: its answers are events, its input carries the access.
            let outs = self.preview.handle(input, ctx);
            let (ran, joined) = (&mut self.ran, self.joined);
            turn.perform(
                outs,
                |command| {
                    let answers = match &command {
                        preview::logic::Command::Open { session, .. } => vec![preview::Event::Acquired {
                            session: *session,
                            number: 4,
                            joined,
                        }],
                        _ => Vec::new(),
                    };
                    ran.push(command);
                    answers
                },
                Msg::Preview,
            );
        }

        fn publish(&self, facts: &mut Facts) {
            self.preview.publish(facts);
        }

        fn next_wake(&self) -> Option<Instant> {
            self.preview.next_wake()
        }

        fn quit_ready(&self) -> bool {
            true
        }
    }

    fn card() -> capture::Device {
        let mode = capture::Mode {
            width: 1920,
            height: 1080,
            fps: (60, 1),
            format: capture::mode::Format::Nv12,
        };
        capture::Device::described("card", "ezcap Live GAMER ULTRA", vec![mode])
    }

    fn store() -> Store {
        Store::new(Default::default(), None, &[])
    }

    #[test]
    fn a_new_device_reaches_the_hub_before_the_preview_opens_it() {
        // Research R8 case 2: the router runs a turn's commands in order, at once, so a session
        // the recording keeps opens again before the preview's open takes it.
        let store = store();
        let mut router = Router::new(route);
        let mut run = PreviewRun::new(None);
        run.drain(
            &mut router,
            &store,
            vec![
                preview::Event::Started,
                preview::Event::Monitor(capture::MonitorEvent::Listed(Vec::new())),
            ],
        );
        run.ran.clear();
        run.drain(
            &mut router,
            &store,
            vec![preview::Event::Monitor(capture::MonitorEvent::Added(card()))],
        );
        let added = run
            .ran
            .iter()
            .position(|command| *command == preview::logic::Command::Added(card()));
        let open = run
            .ran
            .iter()
            .position(|command| matches!(command, preview::logic::Command::Open { device, .. } if device.id == "card"));
        assert!(
            matches!((added, open), (Some(added), Some(open)) if added < open),
            "{:?}",
            run.ran
        );
        // The open's answer came back through the queue in the same drain.
        assert!(
            run.others
                .iter()
                .any(|msg| matches!(msg, Msg::Legacy(UserEvent::PreviewOpened { .. })))
        );
    }

    #[test]
    fn the_preview_joining_a_session_opens_its_sound_then_replays_what_it_reported() {
        // Research R8 case 3: once nested (`joined` → `session_event` → `preview_event`), now
        // queued notes in the same drain, in the old order: the video area's feed, the sound, then
        // the session's earlier events, which `App` hands back to the preview.
        let seen = crate::sources::Seen {
            playing: Some((capture::PixelFormat::Nv12, capture::Matrix::Bt709)),
            range: Some(capture::Range::Full),
            first_frame: true,
        };
        let store = store();
        let mut router = Router::new(route);
        let mut run = PreviewRun::new(Some(seen));
        run.drain(
            &mut router,
            &store,
            vec![
                preview::Event::Started,
                preview::Event::Monitor(capture::MonitorEvent::Listed(vec![card()])),
            ],
        );
        let session = run.others.iter().filter(|msg| {
            matches!(
                msg,
                Msg::View(view::Event::PreviewOpened(_))
                    | Msg::Legacy(UserEvent::PreviewOpened { .. } | UserEvent::PreviewJoined { .. })
            )
        });
        assert!(matches!(
            session.collect::<Vec<_>>().as_slice(),
            [
                Msg::View(view::Event::PreviewOpened(crate::render::Feed { session: 4, .. })),
                Msg::Legacy(UserEvent::PreviewOpened { session: 1, .. }),
                Msg::Legacy(UserEvent::PreviewJoined { number: 4, seen: s })
            ] if *s == seen
        ));
        // The same end state: the preview holds the joined session as its own.
        assert_eq!(router.facts().preview.previews_device(), Some("card"));
    }
}
