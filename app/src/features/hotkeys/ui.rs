//! The hotkeys' interface: the Hotkeys category's controls and rows, the buttons' tooltips, the
//! actions' and keys' names from the catalog, and the window's key events as the hotkeys read them.

use platform::{Hotkey, Key, Modifier, Modifiers};
use slint::{ComponentHandle, Global};
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

use super::logic::{Action, Event, Refusal, Shown, Typed, View, WindowKey};
use crate::core::Proxy;
use crate::ui::{AppWindow, HotkeyRowData, Prefs, Texts};

/// Binds the Hotkeys category's controls (FR-016).
pub fn bind(app: &AppWindow, proxy: &Proxy) {
    let prefs = app.global::<Prefs>();
    let send = {
        let proxy = proxy.clone();
        move |name: &str, event: fn(Action) -> Event| match Action::from_name(name) {
            Some(action) => {
                let _ = proxy.send_event(event(action));
            }
            None => log::warn!("hotkeys: no action {name}"),
        }
    };
    let on = send.clone();
    prefs.on_hotkey_record(move |action| on(&action, Event::RecordClicked));
    let on = proxy.clone();
    prefs.on_hotkey_cancel(move || {
        let _ = on.send_event(Event::CancelRecording);
    });
    let on = send.clone();
    prefs.on_hotkey_clear(move |action| on(&action, Event::Clear));
    prefs.on_hotkey_reset(move |action| send(&action, Event::Reset));
}

/// Shows the keys: the Hotkeys category's rows (FR-016) and the buttons' tooltips (FR-011).
pub fn show(app: &AppWindow, view: &View) {
    let texts = Texts::get(app);
    let shown = |key: &Shown| match key {
        Shown::Key(key) => key_text(&texts, *key),
        Shown::Desktop(key) => key.clone().unwrap_or_default(),
    };
    let rows: Vec<HotkeyRowData> = view
        .rows
        .iter()
        .map(|row| HotkeyRowData {
            action: row.action.name().into(),
            name: description(&texts, row.action).into(),
            key: shown(&row.key).into(),
            default_key: key_text(&texts, row.default).into(),
            is_default: row.is_default,
            recording: row.recording,
            refusal: row
                .refusal
                .map(|refusal| refusal_text(&texts, refusal))
                .unwrap_or_default()
                .into(),
        })
        .collect();
    let prefs = app.global::<Prefs>();
    prefs.set_hotkeys(slint::ModelRc::new(slint::VecModel::from(rows)));
    prefs.set_hotkeys_window_only(view.window_only);
    prefs.set_hotkeys_unsupported(view.unsupported);
    prefs.set_hotkeys_by_desktop(view.by_desktop);
    let tooltip = |action: Action| {
        view.rows
            .iter()
            .find(|row| row.action == action)
            .map(|row| shown(&row.key))
            .unwrap_or_default()
    };
    app.set_screenshot_key(tooltip(Action::Screenshot).into());
    app.set_record_key(tooltip(Action::Record).into());
    app.set_live_key(tooltip(Action::Live).into());
}

/// Shows whether the desktop offers no shortcut settings to open.
pub fn show_dialog_missing(app: &AppWindow, missing: bool) {
    app.global::<Prefs>().set_hotkeys_desktop_dialog_missing(missing);
}

/// The actions' names in the language shown, for the desktop's shortcut list.
pub fn descriptions(app: &AppWindow) -> impl Fn(Action) -> String {
    let texts = Texts::get(app);
    let names = Action::ALL.map(|action| (action, description(&texts, action)));
    move |action| {
        names
            .iter()
            .find(|(name, _)| *name == action)
            .map(|(_, text)| text.clone())
            .unwrap_or_default()
    }
}

/// A hotkey action's name in the current language.
fn description(texts: &Texts<'_>, action: Action) -> String {
    match action {
        Action::Screenshot => texts.get_hotkey_screenshot(),
        Action::RecordingScreenshot => texts.get_hotkey_recording_screenshot(),
        Action::Record => texts.get_hotkey_record(),
        Action::LiveScreenshot => texts.get_hotkey_live_screenshot(),
        Action::Live => texts.get_hotkey_live(),
    }
    .into()
}

/// A key as the UI shows it, with the platform's modifier names and the locale's key names (`""`:
/// no key).
fn key_text(texts: &Texts<'_>, key: Option<Hotkey>) -> String {
    let Some(key) = key else {
        return String::new();
    };
    super::logic::shown(key, platform::IS_WINDOWS, |key| {
        match key {
            Key::Space => texts.get_key_space(),
            Key::Insert => texts.get_key_insert(),
            Key::Delete => texts.get_key_delete(),
            Key::Home => texts.get_key_home(),
            Key::End => texts.get_key_end(),
            Key::PageUp => texts.get_key_page_up(),
            Key::PageDown => texts.get_key_page_down(),
            Key::Up => texts.get_key_up(),
            Key::Down => texts.get_key_down(),
            Key::Left => texts.get_key_left(),
            Key::Right => texts.get_key_right(),
            Key::Pause => texts.get_key_pause(),
            Key::PrintScreen => texts.get_key_print_screen(),
            other => other.name().into(),
        }
        .into()
    })
}

/// Why a key was refused, for its row (FR-016).
fn refusal_text(texts: &Texts<'_>, refusal: Refusal) -> String {
    match refusal {
        Refusal::NotAllowed => texts
            .invoke_hotkey_not_allowed(if platform::IS_WINDOWS { "Win" } else { "Super" }.into())
            .into(),
    }
}

/// The modifiers held, as the hotkeys name them.
pub fn modifiers(state: ModifiersState) -> Modifiers {
    [
        (state.control_key(), Modifier::Ctrl),
        (state.alt_key(), Modifier::Alt),
        (state.shift_key(), Modifier::Shift),
        (state.super_key(), Modifier::Super),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, m)| *m)
    .collect()
}

/// A key event of the window as the hotkeys read it: the key as the layout types it without
/// modifiers, or the physical key for digits on layouts where they need Shift (AZERTY).
pub fn window_key(event: &KeyEvent) -> WindowKey {
    WindowKey {
        pressed: event.state == ElementState::Pressed,
        repeat: event.repeat,
        key: typed(&event.key_without_modifiers(), event.physical_key),
    }
}

/// [`window_key`]'s key from the key without modifiers and the physical key.
fn typed(key: &winit::keyboard::Key, physical: PhysicalKey) -> Typed {
    use winit::keyboard::Key as WinitKey;
    let found = match key {
        WinitKey::Named(NamedKey::Escape) => return Typed::Escape,
        WinitKey::Named(
            NamedKey::Control
            | NamedKey::Shift
            | NamedKey::Alt
            | NamedKey::AltGraph
            | NamedKey::Super
            | NamedKey::Meta
            | NamedKey::Hyper,
        ) => return Typed::Modifier,
        WinitKey::Named(named) => named_key(*named),
        WinitKey::Character(text) => match text.as_bytes() {
            [c] if c.is_ascii_alphabetic() => Some(Key::Letter(c.to_ascii_uppercase())),
            [c] if c.is_ascii_digit() => Some(Key::Digit(c - b'0')),
            [b' '] => Some(Key::Space),
            _ => None,
        },
        _ => None,
    };
    found
        .or_else(|| physical_digit(physical))
        .map_or(Typed::Other, Typed::Key)
}

/// The hotkey key for a winit named key.
fn named_key(named: NamedKey) -> Option<Key> {
    const F: [NamedKey; 24] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
    ];
    if let Some(index) = F.iter().position(|f| *f == named) {
        return Some(Key::F(index as u8 + 1));
    }
    Some(match named {
        NamedKey::Space => Key::Space,
        NamedKey::Insert => Key::Insert,
        NamedKey::Delete => Key::Delete,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::Pause => Key::Pause,
        NamedKey::PrintScreen => Key::PrintScreen,
        _ => return None,
    })
}

/// The digit of the top row's physical key.
fn physical_digit(physical: PhysicalKey) -> Option<Key> {
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    match physical {
        PhysicalKey::Code(code) => DIGITS.iter().position(|d| *d == code).map(|n| Key::Digit(n as u8)),
        PhysicalKey::Unidentified(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use winit::keyboard::{Key as WinitKey, SmolStr};

    use super::*;

    fn key(text: &str) -> Typed {
        Typed::Key(Hotkey::parse(text).unwrap().key)
    }

    fn character(text: &str) -> WinitKey {
        WinitKey::Character(SmolStr::new(text))
    }

    fn code(code: KeyCode) -> PhysicalKey {
        PhysicalKey::Code(code)
    }

    #[test]
    fn esc_and_modifiers_are_told_apart() {
        assert_eq!(
            typed(&WinitKey::Named(NamedKey::Escape), code(KeyCode::Escape)),
            Typed::Escape
        );
        for (named, physical) in [
            (NamedKey::Control, KeyCode::ControlLeft),
            (NamedKey::Shift, KeyCode::ShiftRight),
            (NamedKey::Alt, KeyCode::AltLeft),
            (NamedKey::AltGraph, KeyCode::AltRight),
            (NamedKey::Super, KeyCode::SuperLeft),
        ] {
            assert_eq!(
                typed(&WinitKey::Named(named), code(physical)),
                Typed::Modifier,
                "{named:?}"
            );
        }
        assert_eq!(
            typed(&WinitKey::Named(NamedKey::Enter), code(KeyCode::Enter)),
            Typed::Other
        );
    }

    #[test]
    fn window_keys_map_to_hotkey_keys() {
        let none = code(KeyCode::KeyQ);
        assert_eq!(typed(&WinitKey::Named(NamedKey::F8), none), key("F8"));
        assert_eq!(typed(&WinitKey::Named(NamedKey::F24), none), key("F24"));
        assert_eq!(typed(&character("s"), none), key("S"));
        assert_eq!(typed(&character("7"), none), key("7"));
        assert_eq!(typed(&WinitKey::Named(NamedKey::PageUp), none), key("PageUp"));
        assert_eq!(typed(&WinitKey::Named(NamedKey::Space), none), key("Space"));
        assert_eq!(typed(&character(" "), none), key("Space"));
    }

    #[test]
    fn a_digit_comes_from_the_physical_key_when_the_layout_types_a_symbol() {
        // AZERTY: the top row types `&` without Shift.
        assert_eq!(typed(&character("&"), code(KeyCode::Digit1)), key("1"));
        assert_eq!(typed(&character("é"), code(KeyCode::Digit2)), key("2"));
        assert_eq!(typed(&character(";"), code(KeyCode::Semicolon)), Typed::Other);
    }

    #[test]
    fn the_modifiers_held_are_read() {
        assert_eq!(
            modifiers(ModifiersState::CONTROL | ModifiersState::SHIFT),
            Hotkey::parse("Ctrl+Shift+A").unwrap().modifiers
        );
        assert_eq!(
            modifiers(ModifiersState::ALT | ModifiersState::SUPER),
            Hotkey::parse("Alt+Super+A").unwrap().modifiers
        );
        assert!(modifiers(ModifiersState::empty()).is_empty());
    }
}
