//! The app's hotkeys (screenshot spec FR-012–FR-018, data-model.md "Hotkey binding", research R8,
//! R14): each action's key read from the settings, what the platform registers, the key recorder
//! of the Hotkeys category, and where global keys cannot work (Wayland without the portal) the
//! window's own key presses matched against the keys while it has the focus. A press runs its
//! actions as notes ([`Note::HotkeyPressed`]).

use platform::{Hotkey, HotkeyEvent, Key, Modifier, Modifiers};
use settings::Settings;

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};

/// What a key runs. The variants are in the settings table's order, which is also the order a
/// shared key runs them in (recording FR-036, data-model.md "Hotkey binding"): the screenshots
/// first, so a key shared with Record or Live takes its picture before they stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The preview's screenshot (FR-013).
    Screenshot,
    /// The recording's next frame as a PNG (recording FR-036).
    RecordingScreenshot,
    /// The live's next frame as a PNG (direct link FR-036).
    LiveScreenshot,
    /// Starts or stops a recording (recording FR-035).
    Record,
    /// Starts, cancels or stops a live (direct link FR-032).
    Live,
}

impl Action {
    /// Every action in the table's order.
    pub const ALL: [Self; 5] = [
        Self::Screenshot,
        Self::RecordingScreenshot,
        Self::LiveScreenshot,
        Self::Record,
        Self::Live,
    ];

    /// The action's name for the platform and the interface (`screenshot`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Screenshot => "screenshot",
            Self::RecordingScreenshot => "recording_screenshot",
            Self::LiveScreenshot => "live_screenshot",
            Self::Record => "record",
            Self::Live => "live",
        }
    }

    /// The action named `name`, if any.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }

    /// The default key's text (`""`: none).
    fn default_text(self) -> &'static str {
        match self {
            Self::Screenshot => settings::DEFAULT_SCREENSHOT_KEY,
            Self::Record => settings::DEFAULT_RECORD_KEY,
            Self::Live => settings::DEFAULT_LIVE_KEY,
            Self::RecordingScreenshot | Self::LiveScreenshot => "",
        }
    }

    /// The action's default key.
    pub fn default_key(self) -> Option<Hotkey> {
        Hotkey::parse(self.default_text())
    }

    /// The action's key text in the settings (`""`: no key).
    fn setting(self, hotkeys: &settings::Hotkeys) -> &str {
        match self {
            Self::Screenshot => &hotkeys.screenshot,
            Self::RecordingScreenshot => &hotkeys.recording_screenshot,
            Self::LiveScreenshot => &hotkeys.live_screenshot,
            Self::Record => &hotkeys.record,
            Self::Live => &hotkeys.live,
        }
    }

    /// Writes the action's key into the settings (`""`: no key, FR-018).
    fn set_setting(self, hotkeys: &mut settings::Hotkeys, key: Option<Hotkey>) {
        let text = key.map(|key| key.to_string()).unwrap_or_default();
        match self {
            Self::Screenshot => hotkeys.screenshot = text,
            Self::RecordingScreenshot => hotkeys.recording_screenshot = text,
            Self::LiveScreenshot => hotkeys.live_screenshot = text,
            Self::Record => hotkeys.record = text,
            Self::Live => hotkeys.live = text,
        }
    }
}

/// Every action with its key (None: no key), in the table's order.
pub type Bindings = Vec<(Action, Option<Hotkey>)>;

/// Each action's key from the settings (contracts/settings-file.md rule 2): `""` is no key; an
/// invalid or not allowed text takes the default (logged). Two actions may share a key (recording
/// rule 7).
pub fn read(hotkeys: &settings::Hotkeys) -> Bindings {
    resolve(
        Action::ALL
            .into_iter()
            .map(|action| (action, action.default_text(), action.setting(hotkeys))),
    )
}

/// The reading rules over `(action, default, text)` in the table's order.
fn resolve<'a>(actions: impl IntoIterator<Item = (Action, &'a str, &'a str)>) -> Bindings {
    let mut bindings = Bindings::new();
    for (action, default, text) in actions {
        let key = if text.trim().is_empty() {
            None
        } else if let Some(key) = Hotkey::parse(text).filter(Hotkey::allowed) {
            Some(key)
        } else {
            log::warn!(
                "hotkeys: {} key \"{text}\" is not valid, using {default}",
                action.name()
            );
            Hotkey::parse(default)
        };
        bindings.push((action, key));
    }
    bindings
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

/// A key event of the window, as the hotkeys read it (the interface makes it from winit's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowKey {
    /// A press, not a release.
    pub pressed: bool,
    /// An auto-repeat of a held key.
    pub repeat: bool,
    pub key: Typed,
}

/// The key of a [`WindowKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// Esc: cancels a recording.
    Escape,
    /// A modifier alone (Ctrl, Shift, Alt, AltGr, Super…).
    Modifier,
    /// A key that can be a hotkey's, with the modifiers held.
    Key(Key),
    /// A key outside the closed list (a symbol, Enter…).
    Other,
}

/// A key press while recording (research R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Esc: cancels.
    Escape,
    /// A key that maps to a hotkey (allowed or not).
    Key(Hotkey),
    /// A key outside the closed list (a symbol, Enter…).
    Other,
}

impl WindowKey {
    /// The press it makes while recording, with `modifiers` held; None for what the recorder
    /// ignores: a release, an auto-repeat, a modifier alone.
    fn press(self, modifiers: Modifiers) -> Option<Press> {
        if !self.pressed || self.repeat {
            return None;
        }
        match self.key {
            Typed::Escape => Some(Press::Escape),
            Typed::Modifier => None,
            Typed::Key(key) => Some(Press::Key(Hotkey { modifiers, key })),
            Typed::Other => Some(Press::Other),
        }
    }

    /// The hotkey of a press (repeats and releases ignored, FR-014), with `modifiers` held.
    fn hotkey(self, modifiers: Modifiers) -> Option<Hotkey> {
        match self.key {
            Typed::Key(key) if self.pressed && !self.repeat => Some(Hotkey { modifiers, key }),
            _ => None,
        }
    }
}

/// Which window key events the hotkeys take, so that neither Slint nor the window's own keys see
/// them (published for the window's key handling): every one while a key is recorded (Esc cancels
/// the recording, it does not close the panel), and where global keys do not work a press of a
/// bound key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowKeys {
    recording: bool,
    /// The bound keys, only where global keys do not work (elsewhere the system already reports
    /// the press; matching it too would run the actions twice).
    keys: Vec<Hotkey>,
    /// The modifiers held.
    modifiers: Modifiers,
}

impl WindowKeys {
    /// Whether the hotkeys take `key` ([`Event::WindowKey`]).
    pub fn takes(&self, key: WindowKey) -> bool {
        self.recording
            || key
                .hotkey(self.modifiers)
                .is_some_and(|pressed| self.keys.contains(&pressed))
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
enum Recorded {
    /// The key is the action's now: save and register it (FR-018).
    Accepted { action: Action, key: Hotkey },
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
/// action that has it in the table's order, the others sharing it with none. Also where the desktop
/// owns the keys: KDE runs one action per key, so a key proposed twice would show on an action it
/// does not run.
fn registered(bindings: &[(Action, Option<Hotkey>)]) -> Bindings {
    bindings
        .iter()
        .enumerate()
        .map(|(index, &(action, key))| {
            let shared = bindings[..index]
                .iter()
                .any(|(_, earlier)| key.is_some() && *earlier == key);
            (action, if shared { None } else { key })
        })
        .collect()
}

/// The actions a press of `action`'s registered key runs (FR-036): every action with that key, in
/// the table's order; `action` alone where the desktop owns the keys (it reports each action's
/// press itself) or when it has no key.
fn actions_on(bindings: &[(Action, Option<Hotkey>)], action: Action, by_desktop: bool) -> Vec<Action> {
    let Some(&(_, key)) = bindings.iter().find(|(name, _)| *name == action) else {
        return Vec::new();
    };
    if by_desktop || key.is_none() {
        return vec![action];
    }
    bindings
        .iter()
        .filter(|(_, other)| *other == key)
        .map(|(name, _)| *name)
        .collect()
}

/// Gives `action` its new key in `bindings`.
fn assign(bindings: &mut [(Action, Option<Hotkey>)], action: Action, key: Option<Hotkey>) {
    if let Some(binding) = bindings.iter_mut().find(|(name, _)| *name == action) {
        binding.1 = key;
    }
}

/// The key recorder (FR-016, FR-017): which action is recording and the last refusal shown.
#[derive(Debug, Default)]
struct Recorder {
    recording: Option<(Action, Option<Refusal>)>,
}

impl Recorder {
    /// The action recording, if any, with the refusal of its last press.
    fn recording(&self) -> Option<(Action, Option<Refusal>)> {
        self.recording
    }

    /// Starts recording `action`'s key (a new start replaces another recording).
    fn start(&mut self, action: Action) {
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

/// The running hotkeys: the bindings, the recorder and what the system reported.
#[derive(Debug, Default)]
pub struct Hotkeys {
    /// Started once the window exists; before, nothing is shown or registered.
    started: bool,
    bindings: Bindings,
    recorder: Recorder,
    /// No global keys: key presses in the window are matched here (research R8).
    window_only: bool,
    /// Because the desktop has no global shortcuts (compatibility FR-030).
    unsupported: bool,
    /// The desktop owns the keys (Wayland portal): they are changed in its settings, not here.
    by_desktop: bool,
    /// The modifiers held, from the window's events (for `window_only` and the recorder).
    modifiers: Modifiers,
    /// The key the system reported for each action (`Bound`): under Wayland the desktop's, shown
    /// instead of the setting's.
    reported: Vec<(Action, Option<String>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The window exists (also when the app starts hidden in the tray, FR-015): the keys are
    /// taken from the settings.
    Started,
    /// The `hotkeys` thread's events (FR-012).
    System(HotkeyEvent),
    /// A click on an action's key in the Hotkeys category: starts recording it, stops when it is
    /// recording; where the desktop owns the keys, opens its shortcut settings.
    RecordClicked(Action),
    /// Another category, or the panel closed: a recording ends without a change.
    CancelRecording,
    /// The action's key is cleared (FR-016).
    Clear(Action),
    /// The action's default key is put back.
    Reset(Action),
    /// A key event of the window that [`WindowKeys::takes`].
    WindowKey(WindowKey),
    /// The modifiers held changed (window event).
    Modifiers(Modifiers),
    /// The window lost the focus: a key being recorded is left as it was (FR-016).
    FocusLost,
    /// The interface language changed: the desktop's list shows the actions' names, and the rows
    /// the locale's key names.
    LanguageChanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Starts the `hotkeys` thread with these keys (each shared key once, on its first action).
    Start(Bindings),
    /// Gives the platform these keys again, with the actions' names in the language shown.
    Register(Bindings),
    /// Releases every key while one is recorded (FR-017); `false` takes them again.
    Suspend(bool),
    /// Opens the desktop's shortcut settings, shown as missing when it offers no way to.
    Configure,
    Show(View),
}

/// What the Hotkeys category and the buttons' tooltips show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Every action, in the table's order.
    pub rows: Vec<Row>,
    /// Keys work only while the window has the focus (FR-012).
    pub window_only: bool,
    /// Because the desktop has no global shortcuts, not for another cause.
    pub unsupported: bool,
    /// The desktop owns the keys: they are changed in its settings.
    pub by_desktop: bool,
}

/// One action's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub action: Action,
    /// The key shown, also on the buttons' tooltips (FR-011).
    pub key: Shown,
    pub default: Option<Hotkey>,
    pub is_default: bool,
    pub recording: bool,
    /// Why the last key pressed while recording was refused.
    pub refusal: Option<Refusal>,
}

/// A key as shown: the one the user set, also when the system refused it (FR-011), or where the
/// desktop owns the keys (Wayland portal) the desktop's as it names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Key(Option<Hotkey>),
    Desktop(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// The action's key (None: no key, FR-018).
    Key(Action, Option<Hotkey>),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match *self {
            Self::Key(action, key) => action.set_setting(&mut settings.hotkeys, key),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

impl Hotkeys {
    fn view(&self) -> View {
        let recording = self.recorder.recording();
        let rows = self
            .bindings
            .iter()
            .map(|&(action, key)| {
                let default = action.default_key();
                Row {
                    action,
                    key: if self.by_desktop {
                        Shown::Desktop(self.desktop_key(action))
                    } else {
                        Shown::Key(key)
                    },
                    default,
                    is_default: key == default,
                    recording: recording.is_some_and(|(recorded, _)| recorded == action),
                    refusal: match recording {
                        Some((recorded, refusal)) if recorded == action => refusal,
                        _ => None,
                    },
                }
            })
            .collect();
        View {
            rows,
            window_only: self.window_only,
            unsupported: self.unsupported,
            by_desktop: self.by_desktop,
        }
    }

    fn show(&self) -> Out<Command, Edit> {
        Out::Do(Command::Show(self.view()))
    }

    /// The key the desktop uses for `action`, as it names it; None before it answered or when it
    /// has none.
    fn desktop_key(&self, action: Action) -> Option<String> {
        self.reported
            .iter()
            .find(|(name, _)| *name == action)
            .and_then(|(_, shown)| shown.clone())
    }

    fn register(&self) -> Out<Command, Edit> {
        Out::Do(Command::Register(registered(&self.bindings)))
    }

    /// Ends a recording without a change.
    fn cancel_recording(&mut self, outs: &mut Outs) {
        if self.recorder.cancel() {
            log::info!("hotkeys: recording cancelled");
            outs.push(Out::Do(Command::Suspend(false)));
        }
    }

    /// Runs `actions`, in order.
    fn run(actions: Vec<Action>) -> Outs {
        actions
            .into_iter()
            .map(|action| {
                log::info!("hotkeys: {} pressed", action.name());
                Out::Tell(Note::HotkeyPressed(action))
            })
            .collect()
    }

    /// A platform event: a press runs every action on the pressed key, in the table's order
    /// (FR-036); the others change what the category shows.
    fn system(&mut self, event: HotkeyEvent) -> Outs {
        match event {
            HotkeyEvent::Pressed(name) => {
                let found = Action::from_name(&name)
                    .map(|action| actions_on(&self.bindings, action, self.by_desktop))
                    .unwrap_or_default();
                if found.is_empty() {
                    log::warn!("hotkeys: press of unknown action {name}");
                }
                Self::run(found)
            }
            HotkeyEvent::Bound { action, shown } => {
                match &shown {
                    Some(key) => log::info!("hotkeys: {action} on {key}"),
                    None => log::info!("hotkeys: {action} has no key"),
                }
                if let Some(action) = Action::from_name(&action) {
                    self.reported.retain(|(name, _)| *name != action);
                    self.reported.push((action, shown));
                }
                vec![self.show()]
            }
            HotkeyEvent::DesktopOwned => {
                self.by_desktop = true;
                vec![self.show()]
            }
            HotkeyEvent::WindowOnly { unsupported } => {
                log::info!("hotkeys: no global keys here, they work only while the window has the focus");
                self.window_only = true;
                self.unsupported = unsupported;
                // Where the portal failed, the desktop no longer owns the keys.
                self.by_desktop = false;
                vec![self.show()]
            }
        }
    }

    /// A window key event: while recording it goes to the recorder (an accepted key is registered
    /// and saved at once, FR-018); else, where global keys do not work, it runs the actions whose
    /// key it is.
    fn window_key(&mut self, key: WindowKey) -> Outs {
        if self.recorder.recording().is_none() {
            if !self.window_only {
                return Vec::new();
            }
            let Some(pressed) = key.hotkey(self.modifiers) else {
                return Vec::new();
            };
            return Self::run(
                self.bindings
                    .iter()
                    .filter(|(_, key)| *key == Some(pressed))
                    .map(|(action, _)| *action)
                    .collect(),
            );
        }
        let mut outs = Vec::new();
        match key.press(self.modifiers).and_then(|press| self.recorder.press(press)) {
            Some(Recorded::Accepted { action, key }) => {
                log::info!("hotkeys: {} key set to {key}", action.name());
                assign(&mut self.bindings, action, Some(key));
                outs.push(self.register());
                outs.push(Out::Do(Command::Suspend(false)));
                outs.push(Out::Save(Edit::Key(action, Some(key))));
            }
            Some(Recorded::Cancelled) => {
                log::info!("hotkeys: recording cancelled");
                outs.push(Out::Do(Command::Suspend(false)));
            }
            Some(Recorded::Refused(refusal)) => log::info!("hotkeys: key refused ({refusal:?})"),
            None => {}
        }
        outs.push(self.show());
        outs
    }
}

impl Logic for Hotkeys {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        if !self.started && event != Event::Started && !matches!(event, Event::Modifiers(_)) {
            return Vec::new();
        }
        let mut outs = Vec::new();
        match event {
            Event::Started => {
                self.started = true;
                self.bindings = read(&ctx.settings.hotkeys);
                outs.push(Out::Do(Command::Start(registered(&self.bindings))));
            }
            Event::System(event) => return self.system(event),
            Event::RecordClicked(_) if self.by_desktop => outs.push(Out::Do(Command::Configure)),
            Event::RecordClicked(action) => {
                if self
                    .recorder
                    .recording()
                    .is_some_and(|(recorded, _)| recorded == action)
                {
                    self.cancel_recording(&mut outs);
                } else {
                    log::info!("hotkeys: recording {}'s key", action.name());
                    self.recorder.start(action);
                    outs.push(Out::Do(Command::Suspend(true)));
                }
            }
            Event::CancelRecording => self.cancel_recording(&mut outs),
            Event::Clear(action) => {
                self.cancel_recording(&mut outs);
                log::info!("hotkeys: {} key cleared", action.name());
                assign(&mut self.bindings, action, None);
                outs.push(self.register());
                outs.push(Out::Save(Edit::Key(action, None)));
            }
            // Also a default another action has: they share it.
            Event::Reset(action) => {
                self.cancel_recording(&mut outs);
                let key = action.default_key();
                log::info!("hotkeys: {} key reset", action.name());
                assign(&mut self.bindings, action, key);
                outs.push(self.register());
                outs.push(Out::Save(Edit::Key(action, key)));
            }
            Event::WindowKey(key) => return self.window_key(key),
            Event::Modifiers(modifiers) => {
                self.modifiers = modifiers;
                return outs;
            }
            Event::FocusLost => {
                if self.recorder.recording().is_none() {
                    return outs;
                }
                self.cancel_recording(&mut outs);
            }
            Event::LanguageChanged => outs.push(self.register()),
        }
        outs.push(self.show());
        outs
    }

    fn publish(&self, facts: &mut Facts) {
        facts.window_keys = WindowKeys {
            recording: self.recorder.recording().is_some(),
            keys: if self.window_only {
                self.bindings.iter().filter_map(|(_, key)| *key).collect()
            } else {
                Vec::new()
            },
            modifiers: self.modifiers,
        };
    }
}

#[cfg(test)]
mod tests;
