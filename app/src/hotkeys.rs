//! The app's hotkeys (screenshot spec FR-012–FR-015, data-model.md "Hotkey binding", research
//! R8): the bindings read from the settings, the platform's `hotkeys` thread that takes them, and
//! where global keys cannot work (Wayland without the portal) the window's own key events matched
//! against them while it has the focus.

use platform::{Hotkey, HotkeyEvent, Key, Modifier, Modifiers};
use winit::event::KeyEvent;
use winit::keyboard::{KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

/// The screenshot action (FR-013).
pub const SCREENSHOT: &str = "screenshot";
/// The recording screenshot action (recording FR-036): the recording's next frame as a PNG.
pub const RECORDING_SCREENSHOT: &str = "recording_screenshot";
/// The Record action (recording FR-035): starts or stops a recording.
pub const RECORD: &str = "record";
/// The live screenshot action (direct link FR-036): the live's next frame as a PNG.
pub const LIVE_SCREENSHOT: &str = "live_screenshot";
/// The Live action (direct link FR-032): starts, cancels or stops a live.
pub const LIVE: &str = "live";

/// Every action with its default key (`""`: none), in the settings table's order, which is also
/// the order a shared key runs them in (recording FR-036, data-model.md "Hotkey binding"): the
/// screenshots first, so a key shared with Record or Live takes its picture before they stop.
const ACTIONS: [(&str, &str); 5] = [
    (SCREENSHOT, settings::DEFAULT_SCREENSHOT_KEY),
    (RECORDING_SCREENSHOT, ""),
    (LIVE_SCREENSHOT, ""),
    (RECORD, settings::DEFAULT_RECORD_KEY),
    (LIVE, settings::DEFAULT_LIVE_KEY),
];

/// The action's key text in the settings (`""`: no key).
fn setting<'a>(hotkeys: &'a settings::Hotkeys, action: &str) -> &'a str {
    match action {
        SCREENSHOT => &hotkeys.screenshot,
        RECORDING_SCREENSHOT => &hotkeys.recording_screenshot,
        LIVE_SCREENSHOT => &hotkeys.live_screenshot,
        RECORD => &hotkeys.record,
        LIVE => &hotkeys.live,
        _ => "",
    }
}

/// Each action's key from the settings (contracts/settings-file.md rule 2): `""` is no key; an
/// invalid or not allowed text takes the default (logged). Two actions may share a key (recording
/// rule 7).
pub fn read(hotkeys: &settings::Hotkeys) -> Vec<(&'static str, Option<Hotkey>)> {
    resolve(
        ACTIONS
            .iter()
            .map(|&(action, default)| (action, default, setting(hotkeys, action))),
    )
}

/// The reading rules over `(action, default, text)` in the table's order.
fn resolve<'a>(
    actions: impl IntoIterator<Item = (&'static str, &'a str, &'a str)>,
) -> Vec<(&'static str, Option<Hotkey>)> {
    let mut bindings: Vec<(&'static str, Option<Hotkey>)> = Vec::new();
    for (action, default, text) in actions {
        let key = if text.trim().is_empty() {
            None
        } else if let Some(key) = Hotkey::parse(text).filter(Hotkey::allowed) {
            Some(key)
        } else {
            log::warn!("hotkeys: {action} key \"{text}\" is not valid, using {default}");
            Hotkey::parse(default)
        };
        bindings.push((action, key));
    }
    bindings
}

/// The hotkey a key press in the window makes, from the modifiers held, the key as the layout
/// types it without modifiers, and the physical key (digits on layouts where they need Shift,
/// such as AZERTY). None for a key that cannot be a hotkey (a modifier alone, a symbol).
pub fn from_window(modifiers: ModifiersState, key: &winit::keyboard::Key, physical: PhysicalKey) -> Option<Hotkey> {
    use winit::keyboard::Key as WinitKey;
    let key = match key {
        WinitKey::Named(named) => named_key(*named),
        WinitKey::Character(text) => match text.as_bytes() {
            [c] if c.is_ascii_alphabetic() => Some(Key::Letter(c.to_ascii_uppercase())),
            [c] if c.is_ascii_digit() => Some(Key::Digit(c - b'0')),
            [b' '] => Some(Key::Space),
            _ => None,
        },
        _ => None,
    }
    .or_else(|| physical_digit(physical))?;
    let held = [
        (modifiers.control_key(), Modifier::Ctrl),
        (modifiers.alt_key(), Modifier::Alt),
        (modifiers.shift_key(), Modifier::Shift),
        (modifiers.super_key(), Modifier::Super),
    ];
    let modifiers: Modifiers = held.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
    Some(Hotkey { modifiers, key })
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

/// The action's default key.
pub fn default_key(action: &str) -> Option<Hotkey> {
    ACTIONS
        .iter()
        .find(|(name, _)| *name == action)
        .and_then(|(_, default)| Hotkey::parse(default))
}

/// The key as the UI shows it (FR-023): the modifiers in the file's order with `Win` for Super on
/// Windows, then the key, whose name `named` gives for the keys that are not a letter, a digit or
/// F1–F24 (the locale's names, from the catalog).
pub fn shown(key: Hotkey, windows: bool, named: impl Fn(Key) -> String) -> String {
    let key_name = match key.key {
        Key::Letter(_) | Key::Digit(_) | Key::F(_) => key.key.name(),
        other => named(other),
    };
    let mut parts: Vec<String> = key
        .modifiers
        .iter()
        .map(|m| {
            if m == Modifier::Super && windows {
                "Win"
            } else {
                m.name()
            }
            .to_string()
        })
        .collect();
    parts.push(key_name);
    parts.join("+")
}

/// Writes the action's key into the settings (`""`: no key, FR-018).
pub fn set_setting(hotkeys: &mut settings::Hotkeys, action: &str, key: Option<Hotkey>) {
    let text = key.map(|key| key.to_string()).unwrap_or_default();
    match action {
        SCREENSHOT => hotkeys.screenshot = text,
        RECORDING_SCREENSHOT => hotkeys.recording_screenshot = text,
        LIVE_SCREENSHOT => hotkeys.live_screenshot = text,
        RECORD => hotkeys.record = text,
        LIVE => hotkeys.live = text,
        _ => log::warn!("hotkeys: no setting for action {action}"),
    }
}

/// A key press while recording, from the window (research R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Esc: cancels.
    Escape,
    /// A key that maps to a hotkey (allowed or not).
    Key(Hotkey),
    /// A key outside the closed list (a symbol, Enter…).
    Other,
}

/// The press a window key event makes while recording; None for what the recorder ignores: a
/// release, an auto-repeat, a modifier alone.
fn press(modifiers: ModifiersState, event: &KeyEvent) -> Option<Press> {
    if event.state != winit::event::ElementState::Pressed || event.repeat {
        return None;
    }
    press_of(modifiers, &event.key_without_modifiers(), event.physical_key)
}

/// [`press`] from the modifiers, the key without modifiers and the physical key.
fn press_of(modifiers: ModifiersState, key: &winit::keyboard::Key, physical: PhysicalKey) -> Option<Press> {
    use winit::keyboard::Key as WinitKey;
    match key {
        WinitKey::Named(NamedKey::Escape) => Some(Press::Escape),
        WinitKey::Named(
            NamedKey::Control
            | NamedKey::Shift
            | NamedKey::Alt
            | NamedKey::AltGraph
            | NamedKey::Super
            | NamedKey::Meta
            | NamedKey::Hyper,
        ) => None,
        _ => Some(from_window(modifiers, key, physical).map_or(Press::Other, Press::Key)),
    }
}

/// Why a key cannot be the action's (FR-016). Another action's key is allowed: a shared key runs
/// both (recording FR-036).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not a key the rules allow (a letter without Ctrl, Alt or Super, a key outside the list…).
    NotAllowed,
}

/// What a press did to the recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// The key is the action's now: save and register it (FR-018).
    Accepted { action: &'static str, key: Hotkey },
    /// Refused; still recording, the row shows why.
    Refused(Refusal),
    /// Esc: the key is unchanged.
    Cancelled,
}

/// Whether `key` can be an action's (FR-016): the rules only, another action may have it.
fn check(key: Hotkey) -> Result<(), Refusal> {
    if key.allowed() {
        Ok(())
    } else {
        Err(Refusal::NotAllowed)
    }
}

/// What the platform registers (recording research R14): each distinct key once, on the first
/// action that has it in the table's order, the others sharing it with none. Where the desktop
/// owns the keys (`by_desktop`) every action goes as it is: the desktop decides.
fn registered(bindings: &[(&'static str, Option<Hotkey>)], by_desktop: bool) -> Vec<(&'static str, Option<Hotkey>)> {
    bindings
        .iter()
        .enumerate()
        .map(|(index, &(action, key))| {
            let shared = !by_desktop
                && bindings[..index]
                    .iter()
                    .any(|(_, earlier)| key.is_some() && *earlier == key);
            (action, if shared { None } else { key })
        })
        .collect()
}

/// The actions a press of `action`'s registered key runs (FR-036): every action with that key, in
/// the table's order; `action` alone where the desktop owns the keys (it reports each action's
/// press itself) or when it has no key.
fn actions_on(bindings: &[(&'static str, Option<Hotkey>)], action: &str, by_desktop: bool) -> Vec<&'static str> {
    let Some(&(name, key)) = bindings.iter().find(|(name, _)| *name == action) else {
        return Vec::new();
    };
    if by_desktop || key.is_none() {
        return vec![name];
    }
    bindings
        .iter()
        .filter(|(_, other)| *other == key)
        .map(|(name, _)| *name)
        .collect()
}

/// Gives `action` its new key in `bindings`.
fn assign(bindings: &mut [(&'static str, Option<Hotkey>)], action: &str, key: Option<Hotkey>) {
    if let Some(binding) = bindings.iter_mut().find(|(name, _)| *name == action) {
        binding.1 = key;
    }
}

/// The key recorder (FR-016, FR-017): which action is recording and the last refusal shown.
#[derive(Debug, Default)]
pub struct Recorder {
    recording: Option<(&'static str, Option<Refusal>)>,
}

impl Recorder {
    /// The action recording, if any, with the refusal of its last press.
    pub fn recording(&self) -> Option<(&'static str, Option<Refusal>)> {
        self.recording
    }

    /// Starts recording `action`'s key (a new start replaces another recording).
    fn start(&mut self, action: &'static str) {
        self.recording = Some((action, None));
    }

    /// Stops without a change (the panel closed, the window lost the focus).
    fn cancel(&mut self) -> bool {
        self.recording.take().is_some()
    }

    /// A press while recording; None when not recording.
    fn press(&mut self, press: Press) -> Option<Recorded> {
        let (action, _) = self.recording?;
        let outcome = match press {
            Press::Escape => Recorded::Cancelled,
            Press::Other => Recorded::Refused(Refusal::NotAllowed),
            Press::Key(key) => match check(key) {
                Ok(()) => Recorded::Accepted { action, key },
                Err(refusal) => Recorded::Refused(refusal),
            },
        };
        self.recording = match outcome {
            Recorded::Refused(refusal) => Some((action, Some(refusal))),
            Recorded::Accepted { .. } | Recorded::Cancelled => None,
        };
        Some(outcome)
    }
}

/// The running hotkeys: the bindings and the platform's `hotkeys` thread.
pub struct AppHotkeys {
    hotkeys: platform::Hotkeys,
    bindings: Vec<(&'static str, Option<Hotkey>)>,
    recorder: Recorder,
    /// The actions' descriptions for the platform, kept for re-registering after a change.
    descriptions: Vec<String>,
    /// No global keys: key presses in the window are matched here (research R8).
    window_only: bool,
    /// The modifiers held, from the window's events (for `window_only`).
    modifiers: ModifiersState,
    /// The key the system reported for each action (`Bound`): under Wayland the desktop's, shown
    /// instead of the setting's.
    reported: Vec<(&'static str, Option<String>)>,
}

impl AppHotkeys {
    /// Starts the `hotkeys` thread with the settings' keys; its events go to `send` (from that
    /// thread). `description` names an action for the desktop's shortcut list.
    pub fn start(
        hotkeys: &settings::Hotkeys,
        description: impl Fn(&str) -> String,
        send: impl Fn(HotkeyEvent) + Send + Sync + 'static,
    ) -> AppHotkeys {
        let mut app = AppHotkeys {
            hotkeys: platform::Hotkeys::start(send),
            bindings: read(hotkeys),
            recorder: Recorder::default(),
            descriptions: Vec::new(),
            window_only: false,
            modifiers: ModifiersState::empty(),
            reported: Vec::new(),
        };
        app.register(description);
        app
    }

    /// Gives the platform the keys again with the actions' descriptions (also after a language
    /// change: the portal's list shows them).
    pub fn register(&mut self, description: impl Fn(&str) -> String) {
        self.descriptions = self.bindings.iter().map(|(action, _)| description(action)).collect();
        self.send();
    }

    /// Gives the platform the bindings with the descriptions last registered, each shared key once
    /// ([`registered`]).
    fn send(&self) {
        let bindings = registered(&self.bindings, self.by_desktop())
            .into_iter()
            .zip(&self.descriptions)
            .map(|((action, key), description)| (action.to_string(), key, description.clone()))
            .collect();
        self.hotkeys.set(bindings);
    }

    /// Starts recording `action`'s key: every hotkey is released until it ends (FR-017). False
    /// for an unknown action, and where the desktop owns the keys.
    pub fn start_recording(&mut self, action: &str) -> bool {
        let Some(action) = self.action(action) else {
            return false;
        };
        if self.by_desktop() {
            return false;
        }
        log::info!("hotkeys: recording {action}'s key");
        self.recorder.start(action);
        self.hotkeys.suspend(true);
        true
    }

    /// The recording, if any: the action and the refusal of its last press.
    pub fn recording(&self) -> Option<(&'static str, Option<Refusal>)> {
        self.recorder.recording()
    }

    /// Ends a recording without a change (the panel closed, the window lost the focus).
    pub fn cancel_recording(&mut self) {
        if self.recorder.cancel() {
            log::info!("hotkeys: recording cancelled");
            self.hotkeys.suspend(false);
        }
    }

    /// A key event of the window while recording: what it did, None when not recording or when
    /// the recorder ignores it (a release, a repeat, a modifier alone). An accepted key is
    /// registered at once (FR-018); the caller saves it with [`set_setting`].
    pub fn record(&mut self, event: &KeyEvent) -> Option<Recorded> {
        self.recorder.recording()?;
        let outcome = self.recorder.press(press(self.modifiers, event)?)?;
        match outcome {
            Recorded::Accepted { action, key } => {
                log::info!("hotkeys: {action} key set to {key}");
                assign(&mut self.bindings, action, Some(key));
                self.send();
                self.hotkeys.suspend(false);
            }
            Recorded::Cancelled => {
                log::info!("hotkeys: recording cancelled");
                self.hotkeys.suspend(false);
            }
            Recorded::Refused(refusal) => log::info!("hotkeys: key refused ({refusal:?})"),
        }
        Some(outcome)
    }

    /// Leaves `action` with no key (FR-016, FR-018); the caller saves `None`.
    pub fn clear(&mut self, action: &str) {
        self.cancel_recording();
        if let Some(action) = self.action(action) {
            log::info!("hotkeys: {action} key cleared");
            assign(&mut self.bindings, action, None);
            self.send();
        }
    }

    /// Puts back `action`'s default key (also one another action has: they share it). The caller
    /// saves the key returned.
    pub fn reset(&mut self, action: &str) -> Option<Hotkey> {
        self.cancel_recording();
        let action = self.action(action)?;
        let key = default_key(action);
        log::info!("hotkeys: {action} key reset");
        assign(&mut self.bindings, action, key);
        self.send();
        key
    }

    /// A platform event; returns the actions to run for a press: every action on the pressed key,
    /// in the table's order (FR-036).
    pub fn event(&mut self, event: HotkeyEvent) -> Vec<&'static str> {
        match event {
            HotkeyEvent::Pressed(action) => {
                let found = actions_on(&self.bindings, &action, self.by_desktop());
                if found.is_empty() {
                    log::warn!("hotkeys: press of unknown action {action}");
                }
                found
            }
            HotkeyEvent::Bound { action, shown } => {
                match &shown {
                    Some(key) => log::info!("hotkeys: {action} on {key}"),
                    None => log::info!("hotkeys: {action} has no key"),
                }
                if let Some(action) = self.action(&action) {
                    self.reported.retain(|(name, _)| *name != action);
                    self.reported.push((action, shown));
                }
                Vec::new()
            }
            HotkeyEvent::WindowOnly => {
                log::info!("hotkeys: no global keys here, they work only while the window has the focus");
                self.window_only = true;
                Vec::new()
            }
        }
    }

    /// The modifiers held changed (window event).
    pub fn set_modifiers(&mut self, modifiers: ModifiersState) {
        self.modifiers = modifiers;
    }

    /// A key event of the focused window: the actions whose key it is, in the table's order, only
    /// where global keys do not work (elsewhere the system already reports the press; matching it
    /// too would run the actions twice). Once per press: repeats and releases are ignored (FR-014).
    /// Empty for any other key.
    pub fn window_key(&self, event: &KeyEvent) -> Vec<&'static str> {
        if !self.window_only
            || self.recorder.recording().is_some()
            || event.state != winit::event::ElementState::Pressed
            || event.repeat
        {
            return Vec::new();
        }
        let Some(pressed) = from_window(self.modifiers, &event.key_without_modifiers(), event.physical_key) else {
            return Vec::new();
        };
        self.bindings
            .iter()
            .filter(|(_, key)| *key == Some(pressed))
            .map(|(action, _)| *action)
            .collect()
    }

    /// The key bound to `action` in the settings, if any (shown in the dock button's tooltip,
    /// FR-011).
    pub fn key(&self, action: &str) -> Option<Hotkey> {
        self.bindings
            .iter()
            .find(|(name, _)| *name == action)
            .and_then(|(_, key)| *key)
    }

    /// Every action with its key, in the table's order (the Hotkeys category's rows).
    pub fn bindings(&self) -> &[(&'static str, Option<Hotkey>)] {
        &self.bindings
    }

    /// Keys work only while the window has the focus (FR-012).
    pub fn window_only(&self) -> bool {
        self.window_only
    }

    /// The desktop owns the keys (Wayland portal): they are changed in its settings, not here.
    pub fn by_desktop(&self) -> bool {
        self.hotkeys.changed_by_desktop()
    }

    /// The key the desktop uses for `action`, as it names it; None before it answered or when it
    /// has none.
    pub fn desktop_key(&self, action: &str) -> Option<&str> {
        self.reported
            .iter()
            .find(|(name, _)| *name == action)
            .and_then(|(_, shown)| shown.as_deref())
    }

    /// Opens the desktop's shortcut settings; false when it offers no way to.
    pub fn configure(&self) -> bool {
        self.hotkeys.configure()
    }

    fn action(&self, name: &str) -> Option<&'static str> {
        self.bindings
            .iter()
            .map(|(action, _)| *action)
            .find(|action| *action == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::{Key as WinitKey, SmolStr};

    fn keys(screenshot: &str) -> settings::Hotkeys {
        both(screenshot, settings::DEFAULT_RECORD_KEY)
    }

    fn both(screenshot: &str, record: &str) -> settings::Hotkeys {
        settings::Hotkeys {
            screenshot: screenshot.into(),
            recording_screenshot: String::new(),
            record: record.into(),
            ..settings::Hotkeys::default()
        }
    }

    /// The bindings with these two keys, Live on its default and no other key.
    fn bound(screenshot: Option<Hotkey>, record: Option<Hotkey>) -> Vec<(&'static str, Option<Hotkey>)> {
        vec![
            (SCREENSHOT, screenshot),
            (RECORDING_SCREENSHOT, None),
            (LIVE_SCREENSHOT, None),
            (RECORD, record),
            (LIVE, key("Ctrl+Shift+F9")),
        ]
    }

    /// The bindings with Record on its default key.
    fn with_record(screenshot: Option<Hotkey>) -> Vec<(&'static str, Option<Hotkey>)> {
        bound(screenshot, key("Ctrl+Shift+F10"))
    }

    fn key(text: &str) -> Option<Hotkey> {
        Hotkey::parse(text)
    }

    #[test]
    fn a_valid_key_is_kept() {
        assert_eq!(read(&keys("Ctrl+Shift+S")), with_record(key("Ctrl+Shift+S")));
        assert_eq!(read(&keys("F9")), with_record(key("F9")));
        assert_eq!(read(&both("F9", "Alt+R")), bound(key("F9"), key("Alt+R")));
    }

    #[test]
    fn an_empty_key_is_no_key() {
        assert_eq!(read(&keys("")), with_record(None));
        assert_eq!(read(&keys("  ")), with_record(None));
        assert_eq!(read(&both("Ctrl+F8", "")), bound(key("Ctrl+F8"), None));
    }

    #[test]
    fn an_invalid_or_refused_key_takes_the_default() {
        for text in ["Ctrl+", "Hyper+F8", "Banana", "Shift+A", "A", "Delete"] {
            assert_eq!(read(&keys(text)), with_record(key("Ctrl+Shift+F8")), "{text}");
            assert_eq!(read(&both("", text)), bound(None, key("Ctrl+Shift+F10")), "{text}");
        }
    }

    #[test]
    fn actions_may_share_a_key() {
        // Recording rule 7 (FR-036): every action keeps the key it was given.
        assert_eq!(
            read(&both("Ctrl+Shift+F10", "Ctrl+Shift+F10")),
            bound(key("Ctrl+Shift+F10"), key("Ctrl+Shift+F10"))
        );
        let bindings = resolve([
            ("screenshot", "Ctrl+F8", "Ctrl+F9"),
            ("record", "Ctrl+F10", "ctrl + f9"),
            ("live", "Ctrl+F9", "Banana"),
        ]);
        assert_eq!(
            bindings,
            vec![
                ("screenshot", key("Ctrl+F9")),
                ("record", key("Ctrl+F9")),
                ("live", key("Ctrl+F9"))
            ]
        );
        let shared = settings::Hotkeys {
            recording_screenshot: "Ctrl+Shift+F8".into(),
            ..settings::Hotkeys::default()
        };
        assert_eq!(read(&shared)[1], (RECORDING_SCREENSHOT, key("Ctrl+Shift+F8")));
    }

    #[test]
    fn a_shared_key_is_registered_once_and_runs_every_action_in_order() {
        let bindings = vec![
            (SCREENSHOT, key("Ctrl+Shift+F8")),
            (RECORDING_SCREENSHOT, key("Ctrl+Shift+F8")),
            (RECORD, key("Ctrl+Shift+F10")),
            ("live", None),
        ];
        // The platform takes each distinct key once, on its first action.
        assert_eq!(
            registered(&bindings, false),
            vec![
                (SCREENSHOT, key("Ctrl+Shift+F8")),
                (RECORDING_SCREENSHOT, None),
                (RECORD, key("Ctrl+Shift+F10")),
                ("live", None)
            ]
        );
        // The desktop (Wayland portal) gets every action as it is.
        assert_eq!(registered(&bindings, true), bindings);
        // A press of the shared key runs both screenshots, in the table's order.
        assert_eq!(
            actions_on(&bindings, SCREENSHOT, false),
            [SCREENSHOT, RECORDING_SCREENSHOT]
        );
        assert_eq!(actions_on(&bindings, RECORD, false), [RECORD]);
        // The desktop reports each action's press itself.
        assert_eq!(actions_on(&bindings, SCREENSHOT, true), [SCREENSHOT]);
        assert_eq!(actions_on(&bindings, "live", false), ["live"]);
        assert!(actions_on(&bindings, "unknown", false).is_empty());
        // All three on one key: one registration, three actions.
        let one = vec![
            (SCREENSHOT, key("F9")),
            (RECORDING_SCREENSHOT, key("F9")),
            (RECORD, key("F9")),
        ];
        assert_eq!(registered(&one, false).iter().filter(|(_, k)| k.is_some()).count(), 1);
        assert_eq!(
            actions_on(&one, SCREENSHOT, false),
            [SCREENSHOT, RECORDING_SCREENSHOT, RECORD]
        );
    }

    #[test]
    fn the_live_keys_are_in_the_table_s_order() {
        let all = settings::Hotkeys {
            screenshot: "F9".into(),
            recording_screenshot: "F9".into(),
            record: "F9".into(),
            live: "F9".into(),
            live_screenshot: "F9".into(),
        };
        let bindings = read(&all);
        assert_eq!(
            actions_on(&bindings, SCREENSHOT, false),
            [SCREENSHOT, RECORDING_SCREENSHOT, LIVE_SCREENSHOT, RECORD, LIVE]
        );
        assert_eq!(
            registered(&bindings, false).iter().filter(|(_, k)| k.is_some()).count(),
            1
        );
        // The live screenshot on the preview's key (direct link US5 scenario 4).
        let shared = settings::Hotkeys {
            live_screenshot: "Ctrl+Shift+F8".into(),
            ..settings::Hotkeys::default()
        };
        assert_eq!(
            actions_on(&read(&shared), SCREENSHOT, false),
            [SCREENSHOT, LIVE_SCREENSHOT]
        );
        assert_eq!(default_key(LIVE), key("Ctrl+Shift+F9"));
        assert_eq!(default_key(LIVE_SCREENSHOT), None);
    }

    fn pressed(text: &str) -> Press {
        Press::Key(key(text).unwrap())
    }

    /// Screenshot on Ctrl+F8, record on Ctrl+F10, live with no key.
    fn three() -> Vec<(&'static str, Option<Hotkey>)> {
        vec![
            ("screenshot", key("Ctrl+F8")),
            ("record", key("Ctrl+F10")),
            ("live", None),
        ]
    }

    #[test]
    fn an_allowed_key_is_accepted_and_ends_the_recording() {
        let mut recorder = Recorder::default();
        recorder.start("screenshot");
        assert_eq!(recorder.recording(), Some(("screenshot", None)));
        assert_eq!(
            recorder.press(pressed("Ctrl+Shift+S")),
            Some(Recorded::Accepted {
                action: "screenshot",
                key: key("Ctrl+Shift+S").unwrap()
            })
        );
        assert_eq!(recorder.recording(), None);
        assert_eq!(recorder.press(pressed("F9")), None);
    }

    #[test]
    fn the_action_s_own_key_is_accepted() {
        let mut recorder = Recorder::default();
        recorder.start("screenshot");
        assert!(matches!(
            recorder.press(pressed("Ctrl+F8")),
            Some(Recorded::Accepted { .. })
        ));
    }

    #[test]
    fn a_key_the_rules_refuse_keeps_recording() {
        let mut recorder = Recorder::default();
        recorder.start("screenshot");
        for press in [
            pressed("A"),
            pressed("Shift+A"),
            pressed("Delete"),
            pressed("Space"),
            Press::Other,
        ] {
            assert_eq!(
                recorder.press(press),
                Some(Recorded::Refused(Refusal::NotAllowed)),
                "{press:?}"
            );
            assert_eq!(recorder.recording(), Some(("screenshot", Some(Refusal::NotAllowed))));
        }
        assert!(matches!(
            recorder.press(pressed("Alt+A")),
            Some(Recorded::Accepted { .. })
        ));
    }

    #[test]
    fn a_key_of_another_action_is_accepted_to_share_it() {
        let mut recorder = Recorder::default();
        recorder.start("live");
        assert_eq!(
            recorder.press(pressed("Ctrl+F10")),
            Some(Recorded::Accepted {
                action: "live",
                key: key("Ctrl+F10").unwrap()
            })
        );
        assert_eq!(recorder.recording(), None);
    }

    #[test]
    fn esc_cancels_and_cancel_stops() {
        let mut recorder = Recorder::default();
        recorder.start("screenshot");
        recorder.press(pressed("A"));
        assert_eq!(recorder.press(Press::Escape), Some(Recorded::Cancelled));
        assert_eq!(recorder.recording(), None);
        assert!(!recorder.cancel());
        recorder.start("screenshot");
        assert!(recorder.cancel());
        assert_eq!(recorder.recording(), None);
    }

    #[test]
    fn clear_and_reset_change_the_binding() {
        let mut bindings = three();
        assign(&mut bindings, "screenshot", None);
        assert_eq!(bindings[0], ("screenshot", None));
        // A default another action has is allowed: they share it.
        assign(&mut bindings, "record", default_key("screenshot"));
        assert_eq!(check(default_key("screenshot").unwrap()), Ok(()));
        assert_eq!(check(key("A").unwrap()), Err(Refusal::NotAllowed));
        assert_eq!(default_key("unknown"), None);
        assert_eq!(default_key(RECORDING_SCREENSHOT), None);
        assert_eq!(default_key(RECORD), key("Ctrl+Shift+F10"));
    }

    #[test]
    fn the_setting_takes_the_file_form() {
        let mut hotkeys = keys("Ctrl+F8");
        set_setting(&mut hotkeys, SCREENSHOT, key("super + shift + s"));
        assert_eq!(hotkeys.screenshot, "Shift+Super+S");
        set_setting(&mut hotkeys, SCREENSHOT, None);
        assert_eq!(hotkeys.screenshot, "");
        assert_eq!(read(&hotkeys), with_record(None));
        set_setting(&mut hotkeys, RECORD, key("alt+r"));
        assert_eq!(hotkeys.record, "Alt+R");
        set_setting(&mut hotkeys, RECORD, None);
        assert_eq!(hotkeys.record, "");
        set_setting(&mut hotkeys, LIVE, key("alt+l"));
        assert_eq!(hotkeys.live, "Alt+L");
        set_setting(&mut hotkeys, LIVE_SCREENSHOT, key("ctrl+f8"));
        assert_eq!(hotkeys.live_screenshot, "Ctrl+F8");
    }

    #[test]
    fn window_presses_for_the_recorder() {
        let code = |code| PhysicalKey::Code(code);
        let ctrl = ModifiersState::CONTROL;
        assert_eq!(
            press_of(ctrl, &WinitKey::Named(NamedKey::Escape), code(KeyCode::Escape)),
            Some(Press::Escape)
        );
        assert_eq!(
            press_of(ctrl, &WinitKey::Named(NamedKey::F8), code(KeyCode::F8)),
            Some(pressed("Ctrl+F8"))
        );
        assert_eq!(
            press_of(ctrl | ModifiersState::SHIFT, &character("&"), code(KeyCode::Digit1)),
            Some(pressed("Ctrl+Shift+1"))
        );
        assert_eq!(
            press_of(ctrl, &WinitKey::Named(NamedKey::Enter), code(KeyCode::Enter)),
            Some(Press::Other)
        );
        for (named, physical) in [
            (NamedKey::Control, KeyCode::ControlLeft),
            (NamedKey::Shift, KeyCode::ShiftRight),
            (NamedKey::Alt, KeyCode::AltLeft),
            (NamedKey::AltGraph, KeyCode::AltRight),
            (NamedKey::Super, KeyCode::SuperLeft),
        ] {
            assert_eq!(
                press_of(ctrl, &WinitKey::Named(named), code(physical)),
                None,
                "{named:?}"
            );
        }
    }

    #[test]
    fn keys_are_shown_with_the_platform_s_and_the_locale_s_names() {
        let named = |key: Key| format!("<{}>", key.name());
        assert_eq!(shown(key("super+shift+s").unwrap(), true, named), "Shift+Win+S");
        assert_eq!(shown(key("super+shift+s").unwrap(), false, named), "Shift+Super+S");
        assert_eq!(shown(key("Ctrl+F8").unwrap(), true, named), "Ctrl+F8");
        assert_eq!(shown(key("Alt+7").unwrap(), true, named), "Alt+7");
        assert_eq!(shown(key("Ctrl+PageUp").unwrap(), true, named), "Ctrl+<PageUp>");
        assert_eq!(shown(key("Ctrl+Space").unwrap(), false, named), "Ctrl+<Space>");
    }

    fn character(text: &str) -> WinitKey {
        WinitKey::Character(SmolStr::new(text))
    }

    #[test]
    fn window_keys_map_to_hotkeys() {
        let none = PhysicalKey::Code(KeyCode::KeyQ);
        assert_eq!(
            from_window(ModifiersState::CONTROL, &WinitKey::Named(NamedKey::F8), none),
            key("Ctrl+F8")
        );
        assert_eq!(
            from_window(ModifiersState::empty(), &WinitKey::Named(NamedKey::F24), none),
            key("F24")
        );
        assert_eq!(
            from_window(ModifiersState::CONTROL | ModifiersState::SHIFT, &character("s"), none),
            key("Ctrl+Shift+S")
        );
        assert_eq!(
            from_window(ModifiersState::ALT | ModifiersState::SUPER, &character("7"), none),
            key("Alt+Super+7")
        );
        assert_eq!(
            from_window(ModifiersState::CONTROL, &WinitKey::Named(NamedKey::PageUp), none),
            key("Ctrl+PageUp")
        );
        assert_eq!(
            from_window(ModifiersState::CONTROL, &WinitKey::Named(NamedKey::Space), none),
            key("Ctrl+Space")
        );
    }

    #[test]
    fn a_digit_comes_from_the_physical_key_when_the_layout_types_a_symbol() {
        // AZERTY: the top row types `&` without Shift.
        assert_eq!(
            from_window(
                ModifiersState::CONTROL,
                &character("&"),
                PhysicalKey::Code(KeyCode::Digit1)
            ),
            key("Ctrl+1")
        );
    }

    #[test]
    fn other_keys_are_not_hotkeys() {
        let code = PhysicalKey::Code(KeyCode::ControlLeft);
        assert_eq!(
            from_window(ModifiersState::CONTROL, &WinitKey::Named(NamedKey::Control), code),
            None
        );
        assert_eq!(
            from_window(
                ModifiersState::CONTROL,
                &character("é"),
                PhysicalKey::Code(KeyCode::Digit2)
            ),
            key("Ctrl+2")
        );
        assert_eq!(
            from_window(
                ModifiersState::CONTROL,
                &character(";"),
                PhysicalKey::Code(KeyCode::Semicolon)
            ),
            None
        );
    }
}
