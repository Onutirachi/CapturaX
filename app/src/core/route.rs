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
        // Until the screenshot, the recording and the live move, their actions run in `App`.
        Note::HotkeyPressed(action) => vec![Msg::Legacy(UserEvent::HotkeyPressed(action))],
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
    fn a_notice_reaches_the_notices() {
        let msgs = route(Note::ShowNotice(notices::EventNotice::NotLive));
        assert!(matches!(
            msgs.as_slice(),
            [Msg::Notices(notices::Event::Show(notices::EventNotice::NotLive))]
        ));
    }
}
