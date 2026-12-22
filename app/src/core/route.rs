//! The routing table: which features hear a [`Note`], in which order (FR-008, research R8). One
//! pure function, so every flow between features can be read in one place and is tested.

use super::{Msg, Note};
use crate::app::UserEvent;
use crate::features::{appearance, bubbles, hotkeys, notices, preview, tray, view};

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
    use super::*;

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
}
