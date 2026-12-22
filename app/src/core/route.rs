//! The routing table: which features hear a [`Note`], in which order (FR-008, research R8). One
//! pure function, so every flow between features can be read in one place and is tested.

use super::{Msg, Note};
use crate::app::UserEvent;
use crate::features::{appearance, hotkeys, notices, tray};

/// The messages `note` becomes, in the order the listeners get them.
pub fn route(note: Note) -> Vec<Msg> {
    match note {
        // Every text Rust handed out is read again from the new catalog, the tray's first as before;
        // the appearance hears it last, to end the switch's timing once everything shows the
        // language (FR-022, FR-024).
        Note::LanguageChanged => vec![
            Msg::Tray(tray::Event::LanguageChanged),
            Msg::Hotkeys(hotkeys::Event::LanguageChanged),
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
        Note::WindowHidden => vec![Msg::Legacy(UserEvent::WindowHidden)],
        Note::WindowGone => vec![
            Msg::Notices(notices::Event::Focus(false)),
            Msg::Legacy(UserEvent::WindowGone),
        ],
        Note::QuitAsked => vec![Msg::Legacy(UserEvent::Quit)],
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
        assert!(matches!(
            route(Note::WindowHidden).as_slice(),
            [Msg::Legacy(UserEvent::WindowHidden)]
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
}
