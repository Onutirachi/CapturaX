//! The preview's sound: which audio session is open and what the Audio dropdown shows
//! (data-model.md "Audio session", "Audio state", "Audio choice per video device", "Output
//! choice"). Pure, as the preview's machine (`features/preview/logic/machine.rs`): monitor
//! events, session events, the user's picks and the video session's open and close go in,
//! commands for the executor come out. No platform call, no settings write: the choices are read
//! from the settings, which the feature's logic edits before it hands over the pick, and the
//! microphone access comes with each event ([`AudioController::set_access`]).

use std::collections::HashMap;
use std::time::Instant;

use ::audio::choice::{self, AudioChoice, OutputChoice, Resolved};
use ::audio::pairing::{self, VideoKey};
use ::audio::volume::VolumeIcon;
use platform::{
    Access, audio::AudioError, audio::AudioEvent, audio::Endpoint, audio::Flow, audio::SessionEvent,
    audio::SessionRequest, audio::Side, audio::StreamMode,
};
use settings::Settings;

use crate::core::backoff::{Backoff, PREVIEW_LIMIT};

/// What the Audio dropdown shows (data-model.md "Audio state"); never shown while no video device
/// is open (FR-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioState {
    /// No video device open, or nothing to play (No audio).
    Off,
    /// The session was asked for (or waits for the audio list); no sound yet.
    Opening,
    /// Both sides run.
    Playing,
    /// Both sides run, but this endpoint was marked exclusive and refused it, so it plays shared
    /// (Windows); exclusive is asked again at its next open.
    InUse(String),
    /// Auto and no input pairs with the video device.
    NoPair,
    /// The chosen or paired input is missing or left, by its last known name; it opens when it
    /// returns.
    Disconnected(String),
    /// Windows microphone privacy refuses the input; it opens when the switch is read on again.
    Blocked,
    /// This endpoint's stream was cut off while it stayed (Windows): it is tried again by itself,
    /// or at once on **Try again** (reliability FR-004).
    Reconnecting(String),
    /// Another app holds this endpoint alone (Windows); **Try again** reopens.
    Held(String),
    /// This endpoint failed to open or to play; **Try again** reopens.
    Failed(String),
    /// Linux: there is no connection to PipeWire, whatever is chosen; the sound comes back by
    /// itself with it (reliability FR-016).
    Unavailable,
    /// Linux: PipeWire is there but the system's sound does not go through it, whatever is chosen
    /// (compatibility FR-026).
    NoSound,
}

/// The tag before the Audio select's value (FR-017, FR-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateTag {
    Disconnected,
    Reconnecting,
    InUse,
    Blocked,
    Failed,
    Unavailable,
}

/// What the top of the Audio menu says (FR-017, FR-022): a title and a detail line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// `No paired audio` / `Choose an input`.
    NoPair,
    /// `Device disconnected` / `{}` / `Waiting to reconnect`.
    Disconnected(String),
    /// `Access blocked` / `Desktop app permission is off`.
    Blocked,
    /// `Device in use` / `{}` / `Exclusive mode unavailable`: it plays shared.
    InUse(String),
    /// `Reconnecting` / `{}`, with `Try again`; the name as in [`Notice::Failed`].
    Reconnecting(String),
    /// `Device in use` / `{}`, with `Try again`.
    Held(String),
    /// `Cannot open` / `{}`, with `Try again`; the name is empty for a system default output
    /// without a name.
    Failed(String),
    /// `Device disconnected` / `{}` / `Using the system default`: the chosen output.
    Fallback(String),
    /// `Audio unavailable` / `Waiting for PipeWire`.
    Unavailable,
    /// `Audio unavailable` / `PipeWire required`.
    NoSound,
}

/// The action under the menu's notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// `Try again`: a new session.
    TryAgain,
    /// `Open privacy settings`: the system's microphone privacy page.
    OpenPrivacy,
}

/// The video device whose sound is wanted, as the app read it when its session opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoDevice {
    pub id: String,
    /// The system's name, without the app's " (2)" numbering.
    pub base_name: String,
    /// `platform::audio::video_link` of the device; None when the system gives none.
    pub link: Option<String>,
}

/// What goes into [`AudioController::handle`].
#[derive(Debug, Clone)]
pub enum Event {
    Monitor(AudioEvent),
    Session(SessionEvent),
    /// A video session started (preview states Opening, Playing, No signal follow it).
    VideoOpened {
        session: u64,
        device: VideoDevice,
    },
    /// The video session ended.
    VideoClosed {
        session: u64,
    },
    /// While no video session is open, the video device whose choices the Audio select shows and a
    /// pick stores (the preview hidden, preview extras FR-010a); None otherwise. Opens nothing.
    VideoChosen(Option<VideoDevice>),
    /// The user set the preview's volume (0–100) or mute (FR-011); the settings already hold it.
    Volume {
        level: u8,
        muted: bool,
    },
    /// The user picked the open video device's input (FR-008); the settings already hold it.
    Input(AudioChoice),
    /// The user picked the output (FR-009); the settings already hold it.
    Output(OutputChoice),
    /// The user changed this endpoint's exclusive box (FR-014); the settings already hold it.
    Exclusive(String),
    /// The user pressed **Try again** in the Audio menu.
    TryAgain,
    /// Every 3 s while [`AudioController::watches_access`]: microphone access is read, and once
    /// it was read off and then no longer is, the input opens again.
    AccessCheck,
    /// [`AudioController::wake_at`] came: a try of a cut off side is due, or its tries end.
    TriesDue,
}

impl Event {
    /// A short description for the log line of a state change (the event's reason).
    pub fn reason(&self) -> String {
        match self {
            Self::Monitor(AudioEvent::Listed { inputs, outputs, .. }) => {
                format!("audio list, {} inputs, {} outputs", inputs.len(), outputs.len())
            }
            Self::Monitor(AudioEvent::Added(endpoint)) => format!("{} added", endpoint.id),
            Self::Monitor(AudioEvent::Removed(id)) => format!("{id} removed"),
            Self::Monitor(AudioEvent::DefaultOutput(id)) => format!("default output {id:?}"),
            Self::Monitor(AudioEvent::Connected(connected)) => format!("sound service connected: {connected}"),
            Self::Monitor(AudioEvent::NoSound(no_sound)) => format!("sound service without sound: {no_sound}"),
            Self::Session(event) => format!("audio session: {event:?}"),
            Self::VideoOpened { session, device } => format!("video session {session} opened on {}", device.id),
            Self::VideoClosed { session } => format!("video session {session} closed"),
            Self::VideoChosen(device) => format!("video device {:?} chosen", device.as_ref().map(|d| &d.id)),
            Self::Volume { level, muted } => format!("volume {level} muted {muted}"),
            Self::Input(choice) => format!("input {choice} picked"),
            Self::Output(choice) => format!("output {choice} picked"),
            Self::Exclusive(id) => format!("{id} exclusive changed"),
            Self::TryAgain => "try again".into(),
            Self::AccessCheck => "microphone access read".into(),
            Self::TriesDue => "reconnection tries".into(),
        }
    }
}

/// What the app does for the preview's sound. Every command returns at once (research R9).
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Open this session; a session still open is closed first by [`Command::Close`].
    Open(SessionRequest),
    /// Reopen the open session's input on this endpoint (the bridge restarts empty).
    ReopenInput { input: String, exclusive: bool },
    /// Reopen the open session's output (None: the system default).
    ReopenOutput { output: Option<String>, exclusive: bool },
    /// Close the open session.
    Close,
    /// Set the open bridge's gain (`audio::volume::gain`), at once and without a reopen.
    SetGain(f32),
}

/// One row of the Audio dropdown's menu. Texts that need a catalog are named, not written, as
/// `preview::Item`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub text: Label,
    /// The choice in use.
    pub current: bool,
    /// What picking the row does; None for headers.
    pub pick: Option<Pick>,
    /// A chosen (or Auto's paired) endpoint that is missing: shown with `Disconnected`.
    pub missing: bool,
    /// Its endpoint has the exclusive switch on (Auto: the pair; System default: the default):
    /// shown with the `Exclusive` tag (FR-022).
    pub exclusive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    /// The header of the inputs, `Input`.
    Inputs,
    /// The header of the outputs, `Output`.
    Outputs,
    /// `Auto ({})` with the paired input's name, `Auto (none)` without.
    Auto(Option<String>),
    /// `No audio`.
    NoAudio,
    /// `System default ({})` with the default output's name; None when the system has none.
    SystemDefault(Option<String>),
    /// An endpoint's (numbered) name, or the id of a chosen one never seen.
    Plain(String),
    /// The state's title and detail, the menu's first row; not picked.
    Notice(Notice),
    /// The state's action, the row after the notice.
    Action(Action),
}

impl Label {
    pub fn is_header(&self) -> bool {
        matches!(self, Self::Inputs | Self::Outputs)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Input(AudioChoice),
    Output(OutputChoice),
    Action(Action),
}

/// The volume button's icon in `main.slint` (`volume-icon`) for a level and mute.
pub fn icon_name(level: u8, muted: bool) -> &'static str {
    match ::audio::volume::icon(level, muted) {
        VolumeIcon::Off => "off",
        VolumeIcon::Low => "low",
        VolumeIcon::Medium => "medium",
        VolumeIcon::High => "high",
    }
}

/// The audio session asked for.
#[derive(Debug, Clone)]
struct Open {
    number: u64,
    /// The input asked for, as the last open said.
    input_id: String,
    /// The output asked for, as the last open or reopen said; None: the system default.
    output_id: Option<String>,
    /// The sides that reported `Opened` since their last open, with the mode they run in.
    input: Option<StreamMode>,
    output: Option<StreamMode>,
    /// The output side failed while playing on the system default, and the state it shows: it
    /// reopens when `DefaultOutput` names an output (Linux after PipeWire restarts, research R7).
    output_failed: Option<AudioState>,
    /// The tries of a side cut off while its endpoint stayed, each side its own (reliability
    /// FR-004).
    input_lost: Option<Backoff>,
    output_lost: Option<Backoff>,
}

/// Whether a side that stopped with `error` is tried again by itself: a running stream that was cut
/// off, or a try (`lost`) that failed. A device in use, blocked or gone ends the tries.
fn reconnects(error: &AudioError, lost: bool) -> bool {
    match error {
        AudioError::Reset => true,
        AudioError::Format | AudioError::Unsupported | AudioError::Failed(_) => lost,
        AudioError::Gone | AudioError::InUse | AudioError::Blocked => false,
    }
}

/// The side stopped and is tried again: its tries start now, or go on after the one that failed.
fn keep_trying(lost: &mut Option<Backoff>, now: Instant) {
    lost.get_or_insert_with(|| Backoff::new(now, Some(PREVIEW_LIMIT)))
        .try_failed();
}

/// The open video device's choice, the output choice: [`choice`]'s types read from the settings.
fn input_choice(settings: &Settings, video: &VideoDevice) -> AudioChoice {
    settings
        .device(&video.id)
        .map_or(AudioChoice::Auto, |c| AudioChoice::parse(&c.audio))
}

fn output_choice(settings: &Settings) -> OutputChoice {
    OutputChoice::parse(&settings.audio.output)
}

/// The endpoint's exclusive box (FR-014); the platform ignores it on Linux.
fn exclusive(settings: &Settings, id: Option<&str>) -> bool {
    id.and_then(|id| settings.audio_device(id)).is_some_and(|d| d.exclusive)
}

/// One endpoint in the settings panel's Audio category (FR-014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusiveRow {
    pub id: String,
    pub name: String,
    pub exclusive: bool,
    /// The preview plays on it now (the `Preview` tag).
    pub in_use: bool,
}

#[derive(Debug)]
pub struct AudioController {
    /// Without a connection or without sound in it, what the sound waits for: [`Self::state`] says
    /// Unavailable or NoSound.
    state: Option<AudioState>,
    /// There is a connection to the sound service; false only on Linux.
    connected: bool,
    /// The sound service has no input and no output; true only on Linux.
    no_sound: bool,
    /// The monitor's first list arrived.
    listed: bool,
    inputs: Vec<Endpoint>,
    outputs: Vec<Endpoint>,
    default_output: Option<String>,
    /// The shown name of every endpoint seen since start, by id: a chosen endpoint that left is
    /// still named.
    names: HashMap<String, String>,
    /// The open video session and its device.
    video: Option<(u64, VideoDevice)>,
    /// The video device chosen while no session is open ([`Event::VideoChosen`]).
    chosen: Option<VideoDevice>,
    open: Option<Open>,
    /// The chosen output plays on the system default because it is missing or failed
    /// (data-model.md "Output fallback"): its id, until the output opens on it again.
    fallback: Option<String>,
    /// A `DefaultOutput` change reopens an output that follows the default: Windows; on Linux
    /// PipeWire moves the stream itself (contracts/platform.md).
    reopens_on_default: bool,
    /// Audio session numbers handed out so far.
    sessions: u64,
    /// The microphone privacy switch, read for the event being handled ([`Self::set_access`]).
    access: Access,
    /// Microphone access was read off since the state became Blocked: the input opens once it no
    /// longer is.
    access_was_denied: bool,
}

impl AudioController {
    /// `reopens_on_default`: the system leaves an output on the old default (Windows).
    pub fn new(reopens_on_default: bool) -> Self {
        Self {
            access: Access::Unknown,
            access_was_denied: false,
            state: None,
            connected: true,
            no_sound: false,
            listed: false,
            inputs: Vec::new(),
            outputs: Vec::new(),
            default_output: None,
            names: HashMap::new(),
            video: None,
            chosen: None,
            open: None,
            fallback: None,
            reopens_on_default,
            sessions: 0,
        }
    }

    /// The microphone access read for the event about to be handled.
    pub fn set_access(&mut self, access: Access) {
        self.access = access;
    }

    /// What the Audio dropdown shows.
    pub fn state(&self) -> AudioState {
        if !self.connected && self.video.is_some() {
            return AudioState::Unavailable;
        }
        if self.no_sound && self.video.is_some() {
            return AudioState::NoSound;
        }
        self.state.clone().unwrap_or(AudioState::Off)
    }

    /// The number of the audio session open or opening; events and samples of others are dropped.
    pub fn session(&self) -> Option<u64> {
        self.open.as_ref().map(|o| o.number)
    }

    /// The open video device, else the chosen one ([`Event::VideoChosen`]): its input choice the
    /// Audio select shows and a pick stores.
    pub fn video(&self) -> Option<&VideoDevice> {
        self.video.as_ref().map(|(_, video)| video).or(self.chosen.as_ref())
    }

    /// The video device chosen while no session is open.
    pub fn chosen(&self) -> Option<&VideoDevice> {
        self.chosen.as_ref()
    }

    /// The system default output's id, as the monitor last said.
    #[cfg(test)]
    pub fn default_output(&self) -> Option<&str> {
        self.default_output.as_deref()
    }

    /// The shown name of a listed endpoint; `output` None names the system default output.
    pub fn endpoint_name(&self, id: Option<&str>) -> Option<&str> {
        let id = id.or(self.default_output.as_deref())?;
        self.inputs
            .iter()
            .chain(&self.outputs)
            .find(|e| e.id == id)
            .map(|e| e.name.as_str())
    }

    /// The name of an endpoint seen since start, else its id.
    /// The name of an endpoint seen in this run or stored with a choice; None when unknown.
    pub fn known_name(&self, id: &str) -> Option<&str> {
        self.names.get(id).map(String::as_str)
    }

    fn name_of(&self, id: &str) -> String {
        self.names.get(id).cloned().unwrap_or_else(|| id.to_string())
    }

    /// The chosen output's name while the sound plays on the system default instead
    /// (`Device disconnected` / `{}` / `Using the system default`); None otherwise.
    pub fn fallback(&self) -> Option<String> {
        self.open.as_ref()?;
        self.fallback.as_deref().map(|id| self.name_of(id))
    }

    /// The tag before the Audio select's value; None while the sound plays as expected.
    pub fn tag(&self) -> Option<StateTag> {
        match self.state() {
            AudioState::Disconnected(_) => Some(StateTag::Disconnected),
            AudioState::Reconnecting(_) => Some(StateTag::Reconnecting),
            AudioState::InUse(_) | AudioState::Held(_) => Some(StateTag::InUse),
            AudioState::Blocked => Some(StateTag::Blocked),
            AudioState::Failed(_) => Some(StateTag::Failed),
            AudioState::Unavailable | AudioState::NoSound => Some(StateTag::Unavailable),
            AudioState::Off | AudioState::Opening | AudioState::Playing | AudioState::NoPair => None,
        }
    }

    /// The settings panel's Audio category (FR-014): every input and every output with its
    /// exclusive switch, marked when the preview plays on it; those first, then the system's
    /// order.
    pub fn exclusive_rows(&self, settings: &Settings) -> (Vec<ExclusiveRow>, Vec<ExclusiveRow>) {
        let (input, output) = match &self.open {
            Some(open) => (
                open.input.is_some().then_some(open.input_id.as_str()),
                open.output
                    .and(open.output_id.as_deref().or(self.default_output.as_deref())),
            ),
            None => (None, None),
        };
        let rows = |list: &[Endpoint], used: Option<&str>| {
            let mut rows: Vec<ExclusiveRow> = list
                .iter()
                .map(|e| ExclusiveRow {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    exclusive: exclusive(settings, Some(&e.id)),
                    in_use: used == Some(e.id.as_str()),
                })
                .collect();
            rows.sort_by_key(|r| !r.in_use);
            rows
        };
        (rows(&self.inputs, input), rows(&self.outputs, output))
    }

    /// Every audio input of the computer, in the system's order (the Record panel's **+ Add**,
    /// recording FR-017).
    pub fn inputs(&self) -> &[Endpoint] {
        &self.inputs
    }

    /// The sound service has no input and no output, or there is none (compatibility FR-026).
    pub fn no_sound(&self) -> bool {
        self.no_sound || !self.connected
    }

    /// The top of the Audio menu: the state's notice and its action, else the output fallback.
    fn notice(&self) -> Option<(Notice, Option<Action>)> {
        Some(match self.state() {
            AudioState::NoPair => (Notice::NoPair, None),
            AudioState::Disconnected(name) => (Notice::Disconnected(name), None),
            AudioState::Blocked => (Notice::Blocked, Some(Action::OpenPrivacy)),
            AudioState::InUse(name) => (Notice::InUse(name), None),
            AudioState::Reconnecting(name) => (Notice::Reconnecting(name), Some(Action::TryAgain)),
            AudioState::Held(name) => (Notice::Held(name), Some(Action::TryAgain)),
            AudioState::Failed(name) => (Notice::Failed(name), Some(Action::TryAgain)),
            AudioState::Unavailable => (Notice::Unavailable, None),
            AudioState::NoSound => (Notice::NoSound, None),
            AudioState::Playing => (Notice::Fallback(self.fallback()?), None),
            AudioState::Off | AudioState::Opening => return None,
        })
    }

    /// Microphone access is read every 3 s ([`Event::AccessCheck`]): the input is Blocked.
    pub fn watches_access(&self) -> bool {
        self.video.is_some() && self.state() == AudioState::Blocked
    }

    /// When [`Event::TriesDue`] has something to do: a side's next try, or the end of its tries.
    pub fn wake_at(&self) -> Option<Instant> {
        let open = self.open.as_ref()?;
        [&open.input_lost, &open.output_lost]
            .into_iter()
            .flatten()
            .flat_map(|lost| [lost.next_try(), lost.gives_up_at()])
            .flatten()
            .min()
    }

    /// The input paired with the open video device, among the present inputs.
    fn pair(&self, video: &VideoDevice) -> Option<String> {
        let endpoints: Vec<pairing::Endpoint> = self
            .inputs
            .iter()
            .map(|e| pairing::Endpoint {
                id: e.id.clone(),
                name: e.base_name.clone(),
                link: e.link.clone(),
            })
            .collect();
        let key = VideoKey {
            link: video.link.clone(),
            name: video.base_name.clone(),
        };
        pairing::pair(&key, &endpoints).map(str::to_string)
    }

    /// The input the preview plays with the open video device (its choice, `Auto` its paired
    /// input), when one is present: the live's first audio source (direct link US1 #1).
    pub fn preview_input(&self, settings: &Settings) -> Option<String> {
        match self.resolved(self.video()?, settings) {
            Resolved::Play(id) => Some(id),
            _ => None,
        }
    }

    /// What the open video device's choice gives with the inputs present now.
    fn resolved(&self, video: &VideoDevice, settings: &Settings) -> Resolved {
        let pair = self.pair(video);
        let ids: Vec<&str> = self.inputs.iter().map(|e| e.id.as_str()).collect();
        choice::resolve(&input_choice(settings, video), pair.as_deref(), &ids)
    }

    /// The output the app's event sounds play on when the preview plays none (screenshot research
    /// R10): the preview's, with the missing-output rule (None: the system default).
    pub fn sound_output(&self, settings: &Settings) -> Option<String> {
        self.output_to_open(settings).0
    }

    /// The output to open for the output choice and the chosen output when it is missing.
    fn output_to_open(&self, settings: &Settings) -> (Option<String>, Option<String>) {
        let choice = output_choice(settings);
        let ids: Vec<&str> = self.outputs.iter().map(|e| e.id.as_str()).collect();
        let (output, fallback) = choice::output_for(&choice, &ids);
        let missing = match choice {
            OutputChoice::Device(id) if fallback => Some(id),
            _ => None,
        };
        (output, missing)
    }

    /// The Audio select's value: the open (or chosen) video device's input choice (FR-008); None
    /// without one.
    pub fn value(&self, settings: &Settings) -> Option<Label> {
        let video = self.video()?;
        Some(match input_choice(settings, video) {
            AudioChoice::Auto => Label::Auto(self.auto_name(video, settings)),
            AudioChoice::None => Label::NoAudio,
            AudioChoice::Input(id) => Label::Plain(self.name_of(&id)),
        })
    }

    /// The name Auto shows: the paired input, or the one that left while it is Disconnected (also
    /// under Unavailable). With another choice the Disconnected input is the chosen one, not Auto's.
    fn auto_name(&self, video: &VideoDevice, settings: &Settings) -> Option<String> {
        if let Some(id) = self.pair(video) {
            return Some(self.name_of(&id));
        }
        match &self.state {
            Some(AudioState::Disconnected(name)) if input_choice(settings, video) == AudioChoice::Auto => {
                Some(name.clone())
            }
            _ => None,
        }
    }

    /// The Audio dropdown's menu: the state's notice and action when there is one, the `Input`
    /// group (Auto, every input, No audio) while a video device is open or chosen, then the
    /// `Output` group; the choices in use marked. A chosen endpoint that
    /// is missing stays in its group, marked and `missing`, until it returns or another is picked
    /// (Auto names its paired input that left the same way).
    pub fn menu(&self, settings: &Settings) -> Vec<Item> {
        let header = |text| Item {
            text,
            current: false,
            pick: None,
            missing: false,
            exclusive: false,
        };
        let mut items = Vec::new();
        if let Some((notice, action)) = self.notice() {
            items.push(header(Label::Notice(notice)));
            if let Some(action) = action {
                items.push(Item {
                    text: Label::Action(action),
                    current: false,
                    pick: Some(Pick::Action(action)),
                    missing: false,
                    exclusive: false,
                });
            }
        }
        if let Some(video) = self.video() {
            let choice = input_choice(settings, video);
            items.push(header(Label::Inputs));
            let auto = choice == AudioChoice::Auto;
            items.push(Item {
                text: Label::Auto(self.auto_name(video, settings)),
                current: auto,
                pick: Some(Pick::Input(AudioChoice::Auto)),
                missing: auto && self.pair(video).is_none() && matches!(self.state(), AudioState::Disconnected(_)),
                exclusive: exclusive(settings, self.pair(video).as_deref()),
            });
            for input in &self.inputs {
                let pick = AudioChoice::Input(input.id.clone());
                items.push(Item {
                    text: Label::Plain(input.name.clone()),
                    current: choice == pick,
                    pick: Some(Pick::Input(pick)),
                    missing: false,
                    exclusive: exclusive(settings, Some(&input.id)),
                });
            }
            if let AudioChoice::Input(id) = &choice
                && !self.inputs.iter().any(|e| &e.id == id)
            {
                items.push(Item {
                    text: Label::Plain(self.name_of(id)),
                    current: true,
                    pick: Some(Pick::Input(choice.clone())),
                    missing: true,
                    exclusive: exclusive(settings, Some(id)),
                });
            }
            items.push(Item {
                text: Label::NoAudio,
                current: choice == AudioChoice::None,
                pick: Some(Pick::Input(AudioChoice::None)),
                missing: false,
                exclusive: false,
            });
        }
        items.push(header(Label::Outputs));
        items.extend(self.output_items(settings));
        items
    }

    /// The output choices (System default, every output), the one in use marked: the `Output`
    /// group of the menu.
    fn output_items(&self, settings: &Settings) -> Vec<Item> {
        let choice = output_choice(settings);
        let default_name = self.default_output.as_deref().map(|id| self.name_of(id));
        let missing = match &choice {
            OutputChoice::Device(id) if !self.outputs.iter().any(|e| &e.id == id) => Some(Item {
                text: Label::Plain(self.name_of(id)),
                current: true,
                pick: Some(Pick::Output(choice.clone())),
                missing: true,
                exclusive: exclusive(settings, Some(id)),
            }),
            _ => None,
        };
        std::iter::once(Item {
            text: Label::SystemDefault(default_name),
            current: choice == OutputChoice::Default,
            pick: Some(Pick::Output(OutputChoice::Default)),
            missing: false,
            exclusive: exclusive(settings, self.default_output.as_deref()),
        })
        .chain(self.outputs.iter().map(|output| {
            let pick = OutputChoice::Device(output.id.clone());
            Item {
                text: Label::Plain(output.name.clone()),
                current: choice == pick,
                pick: Some(Pick::Output(pick)),
                missing: false,
                exclusive: exclusive(settings, Some(&output.id)),
            }
        }))
        .chain(missing)
        .collect()
    }

    pub fn handle(&mut self, event: Event, settings: &Settings, now: Instant) -> Vec<Command> {
        let mut out = Vec::new();
        match event {
            Event::Monitor(AudioEvent::Listed {
                inputs,
                outputs,
                default_output,
            }) => {
                self.inputs = inputs;
                self.outputs = outputs;
                self.default_output = default_output;
                // The last known names of chosen endpoints, for those missing now.
                for (id, device) in &settings.audio_devices {
                    if !device.name.is_empty() {
                        self.names.entry(id.clone()).or_insert_with(|| device.name.clone());
                    }
                }
                for endpoint in self.inputs.iter().chain(&self.outputs) {
                    self.names.insert(endpoint.id.clone(), endpoint.name.clone());
                }
                self.listed = true;
                if self.open.is_none() {
                    match self.state() {
                        // The first list, or nothing to play.
                        AudioState::Off | AudioState::Opening => self.resolve(settings, &mut out),
                        AudioState::NoPair | AudioState::Disconnected(_) => self.play_if_present(settings, &mut out),
                        // Errors wait for their action or for access.
                        AudioState::Playing
                        | AudioState::InUse(_)
                        | AudioState::Blocked
                        | AudioState::Reconnecting(_)
                        | AudioState::Held(_)
                        | AudioState::Failed(_)
                        | AudioState::Unavailable
                        | AudioState::NoSound => {}
                    }
                }
            }
            Event::Monitor(AudioEvent::Added(endpoint)) => self.added(endpoint, settings, now, &mut out),
            Event::Monitor(AudioEvent::Removed(id)) => {
                // A running side's own `Error` says what happens to the sound; one being tried
                // again has no stream to tell it ([`Self::lost_left`]).
                self.inputs.retain(|e| e.id != id);
                self.outputs.retain(|e| e.id != id);
                platform::audio::numbered(&mut self.inputs);
                platform::audio::numbered(&mut self.outputs);
                self.lost_left(&id, settings, now, &mut out);
            }
            Event::Monitor(AudioEvent::DefaultOutput(id)) => self.default_changed(id, settings, now, &mut out),
            Event::Monitor(AudioEvent::Connected(false)) => self.connection_lost(&mut out),
            Event::Monitor(AudioEvent::Connected(true)) => {
                self.connected = true;
                // Asked for meanwhile; one that played opens when its input is `Added`.
                if self.state == Some(AudioState::Opening) {
                    self.resolve(settings, &mut out);
                }
            }
            // What is chosen waits as for any missing endpoint, and opens when it is `Added`.
            Event::Monitor(AudioEvent::NoSound(no_sound)) => self.no_sound = no_sound,
            Event::Session(event) => self.session_event(event, settings, now, &mut out),
            Event::VideoOpened { session, device } => {
                if self.keeps(&device, settings) {
                    log::info!("audio: video session {session} on the same device keeps the audio session");
                    self.video = Some((session, device));
                } else {
                    self.close(&mut out);
                    self.video = Some((session, device));
                    self.resolve(settings, &mut out);
                }
            }
            Event::VideoChosen(device) => self.chosen = device,
            Event::VideoClosed { session } => {
                if self.video.as_ref().is_some_and(|(open, _)| *open == session) {
                    self.video = None;
                    self.close(&mut out);
                    self.state = Some(AudioState::Off);
                }
            }
            // A session opened later takes its gain from the settings.
            Event::Volume { level, muted } => {
                if self.open.is_some() {
                    out.push(Command::SetGain(::audio::volume::gain(level, muted)));
                }
            }
            Event::Input(_) => self.input_picked(settings, &mut out),
            Event::Output(_) => self.output_picked(settings, now, &mut out),
            Event::Exclusive(id) => self.exclusive_changed(&id, settings, now, &mut out),
            Event::TriesDue => self.tries_due(settings, now, &mut out),
            Event::TryAgain => {
                if matches!(self.state(), AudioState::Reconnecting(_)) {
                    self.try_now(settings, now, &mut out);
                } else if matches!(self.state(), AudioState::Held(_) | AudioState::Failed(_)) {
                    self.close(&mut out);
                    self.resolve(settings, &mut out);
                }
            }
            Event::AccessCheck => {
                if self.watches_access() {
                    if self.access == Access::Denied {
                        self.access_was_denied = true;
                    } else if self.access_was_denied {
                        log::info!("audio: microphone access is back, opening the input again");
                        self.resolve(settings, &mut out);
                    }
                }
            }
        }
        out
    }

    /// A new video session on the device already open (a new mode) keeps the audio session when it
    /// is playing, opening or reconnecting on the input and output the choice still resolves to, so
    /// the sound plays on (User Story 1 scenario 3). An error state opens again, as a new device does.
    fn keeps(&self, device: &VideoDevice, settings: &Settings) -> bool {
        let (Some((_, video)), Some(open)) = (&self.video, &self.open) else {
            return false;
        };
        let goes_on = matches!(
            self.state(),
            AudioState::Opening | AudioState::Playing | AudioState::Reconnecting(_)
        );
        if video.id != device.id || !goes_on {
            return false;
        }
        let Resolved::Play(input) = self.resolved(device, settings) else {
            return false;
        };
        input == open.input_id && self.output_to_open(settings).0 == open.output_id
    }

    /// Opens the video device's sound when its input is present now; else the state stays (an
    /// input that is not the missing one came or left).
    fn play_if_present(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        if let Some((_, video)) = &self.video
            && let Resolved::Play(_) = self.resolved(video, settings)
        {
            self.resolve(settings, out);
        }
    }

    /// Opens the video device's sound, or shows why there is none.
    fn resolve(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        let Some((_, video)) = &self.video else {
            self.state = Some(AudioState::Off);
            return;
        };
        if !self.listed || !self.connected {
            // The first list, or the connection, resolves it.
            self.state = Some(AudioState::Opening);
            return;
        }
        match self.resolved(video, settings) {
            // Windows refuses every input while the switch is off: no open (research R6).
            Resolved::Play(_) if self.access == Access::Denied => {
                self.state = Some(AudioState::Blocked);
                self.access_was_denied = true;
            }
            Resolved::Play(input) => self.open_session(input, settings, out),
            Resolved::NoPair => self.state = Some(AudioState::NoPair),
            Resolved::Missing(id) => self.state = Some(AudioState::Disconnected(self.name_of(&id))),
            Resolved::Off => self.state = Some(AudioState::Off),
        }
    }

    /// Opens a session on `input` and the output of the output choice (the default, with the
    /// fallback, when the chosen one is missing).
    fn open_session(&mut self, input: String, settings: &Settings, out: &mut Vec<Command>) {
        let (output, missing) = self.output_to_open(settings);
        self.fallback = missing;
        self.sessions += 1;
        let number = self.sessions;
        self.open = Some(Open {
            number,
            input_id: input.clone(),
            output_id: output.clone(),
            input: None,
            output: None,
            output_failed: None,
            input_lost: None,
            output_lost: None,
        });
        self.state = Some(AudioState::Opening);
        let input_exclusive = exclusive(settings, Some(&input));
        let output_exclusive = exclusive(settings, output.as_deref().or(self.default_output.as_deref()));
        out.push(Command::Open(SessionRequest {
            number,
            input: Some(input),
            output,
            input_exclusive,
            output_exclusive,
        }));
    }

    /// The connection to PipeWire was lost, and the streams with it: the session ends, so its
    /// sides' `Failed` that follow say nothing. Its input, or one that had failed, waits as one
    /// that left and opens when the new connection reports it.
    fn connection_lost(&mut self, out: &mut Vec<Command>) {
        self.connected = false;
        let waits = match &self.state {
            _ if self.open.is_some() => Some(self.input_name()),
            Some(AudioState::Held(name) | AudioState::Failed(name)) => Some(name.clone()),
            _ => None,
        };
        self.close(out);
        if let Some(name) = waits {
            self.state = Some(AudioState::Disconnected(name));
        }
    }

    /// Closes the open audio session, if any.
    fn close(&mut self, out: &mut Vec<Command>) {
        if self.open.take().is_some() {
            out.push(Command::Close);
        }
        self.fallback = None;
    }

    /// Reopens the open session's output on `output` (None: the system default), exclusive when
    /// that endpoint's box is checked. On the output being tried again it is one of its tries; on
    /// another one those end.
    fn reopen_output(&mut self, output: Option<String>, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let exclusive = exclusive(settings, output.as_deref().or(self.default_output.as_deref()));
        if let Some(open) = &mut self.open {
            if open.output_id != output {
                open.output_lost = None;
            } else if let Some(lost) = &mut open.output_lost {
                lost.try_again(now);
            }
            open.output_id.clone_from(&output);
            open.output = None;
            open.output_failed = None;
            out.push(Command::ReopenOutput { output, exclusive });
            self.show_sides();
        }
    }

    /// Reopens the open session's input on its endpoint, in the mode chosen for it; one of its
    /// tries when it is being tried again.
    fn reopen_input(&mut self, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let Some(open) = &mut self.open else { return };
        if let Some(lost) = &mut open.input_lost {
            lost.try_again(now);
        }
        open.input = None;
        out.push(Command::ReopenInput {
            input: open.input_id.clone(),
            exclusive: exclusive(settings, Some(&open.input_id)),
        });
    }

    /// The name of the output the open session plays on; empty for a system default without one.
    fn output_name(&self) -> String {
        let id = self.open.as_ref().and_then(|open| open.output_id.as_deref());
        id.or(self.default_output.as_deref())
            .map(|id| self.name_of(id))
            .unwrap_or_default()
    }

    /// The state the open session's sides give. The input being tried again comes first: its card's
    /// **Try again** opens a stopped output too. A side that reopens for a pick or a box leaves the
    /// state as it is.
    fn show_sides(&mut self) {
        let Some(open) = &self.open else { return };
        let next = if open.input_lost.is_some() {
            AudioState::Reconnecting(self.name_of(&open.input_id))
        } else if let Some(failed) = &open.output_failed {
            failed.clone()
        } else if open.output_lost.is_some() {
            AudioState::Reconnecting(self.output_name())
        } else if let (Some(input), Some(output)) = (open.input, open.output) {
            // An exclusive side refused plays shared and says so (User Story 4, scenario 3); the
            // input's is named first.
            if input == StreamMode::SharedAfterInUse {
                AudioState::InUse(self.name_of(&open.input_id))
            } else if output == StreamMode::SharedAfterInUse {
                AudioState::InUse(self.output_name())
            } else {
                AudioState::Playing
            }
        } else if matches!(
            self.state,
            Some(AudioState::Held(_) | AudioState::Failed(_) | AudioState::Reconnecting(_))
        ) {
            AudioState::Opening
        } else {
            return;
        };
        self.state = Some(next);
    }

    /// The tries due now, each side alone; one that had its 60 s fails: the input ends the
    /// session, a chosen output gives way to the default, the default says so (reliability FR-004).
    fn tries_due(&mut self, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let Some(open) = &mut self.open else { return };
        if let Some(lost) = &mut open.input_lost {
            if lost.gave_up(now) {
                let name = self.input_name();
                self.close(out);
                self.state = Some(AudioState::Failed(name));
                return;
            }
            if lost.start_due(now) {
                self.reopen_input(settings, now, out);
            }
        }
        let Some(open) = &mut self.open else { return };
        if let Some(lost) = &mut open.output_lost {
            if lost.gave_up(now) {
                self.output_stopped(AudioState::Failed, settings, now, out);
            } else if lost.start_due(now) {
                let output = open.output_id.clone();
                self.reopen_output(output, settings, now, out);
            }
        }
    }

    /// **Try again** while a side is tried again: the tries of both sides start now, but for one on
    /// its way, and an output that stopped opens again.
    fn try_now(&mut self, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let Some(open) = &mut self.open else { return };
        let input = open.input_lost.as_mut().is_some_and(|lost| lost.try_again(now));
        let output = open.output_failed.is_some() || open.output_lost.as_mut().is_some_and(|lost| lost.try_again(now));
        let output_id = open.output_id.clone();
        if input {
            self.reopen_input(settings, now, out);
        }
        if output {
            self.reopen_output(output_id, settings, now, out);
        }
    }

    /// The endpoint left while a side on it was tried again: no stream tells it, the monitor does.
    /// The default output's next one is named by `DefaultOutput`.
    fn lost_left(&mut self, id: &str, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let Some(open) = &self.open else { return };
        if open.input_lost.is_some() && open.input_id == id {
            let name = self.input_name();
            self.close(out);
            self.state = Some(AudioState::Disconnected(name));
        } else if open.output_lost.is_some() && open.output_id.as_deref() == Some(id) {
            self.output_stopped(AudioState::Failed, settings, now, out);
        }
    }

    fn input_name(&self) -> String {
        self.open
            .as_ref()
            .map(|open| self.name_of(&open.input_id))
            .unwrap_or_default()
    }

    /// The output side stopped and is not tried again. A chosen one gives way to the default, which
    /// says so; the default shows `state`, and reopens when `DefaultOutput` names an output
    /// (research R7) or on Try again.
    fn output_stopped(
        &mut self,
        state: impl FnOnce(String) -> AudioState,
        settings: &Settings,
        now: Instant,
        out: &mut Vec<Command>,
    ) {
        let name = self.output_name();
        let Some(open) = &mut self.open else { return };
        if let Some(id) = open.output_id.clone() {
            self.fallback = Some(id);
            self.reopen_output(None, settings, now, out);
        } else {
            open.output = None;
            open.output_lost = None;
            open.output_failed = Some(state(name));
            self.show_sides();
        }
    }

    /// An exclusive box changed: the side playing on that endpoint reopens in the new mode, the
    /// other keeps playing (FR-005).
    fn exclusive_changed(&mut self, id: &str, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let Some(open) = &self.open else { return };
        if open.input_id == id {
            self.reopen_input(settings, now, out);
        } else if open.output_id.as_deref().or(self.default_output.as_deref()) == Some(id) {
            let output = open.output_id.clone();
            self.reopen_output(output, settings, now, out);
        }
    }

    /// An endpoint came: kept in its list; a missing chosen input or output it is opens.
    fn added(&mut self, endpoint: Endpoint, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let id = endpoint.id.clone();
        let flow = endpoint.flow;
        let list = match flow {
            Flow::Input => &mut self.inputs,
            Flow::Output => &mut self.outputs,
        };
        list.retain(|e| e.id != id);
        list.push(endpoint);
        platform::audio::numbered(list);
        for endpoint in self.inputs.iter().chain(&self.outputs) {
            self.names.insert(endpoint.id.clone(), endpoint.name.clone());
        }
        match flow {
            // An input that pairs, or the missing one, may have come.
            Flow::Input => {
                if self.open.is_none() && matches!(self.state, Some(AudioState::NoPair | AudioState::Disconnected(_))) {
                    self.play_if_present(settings, out);
                }
            }
            // The chosen output returned: the sound moves back to it.
            Flow::Output => {
                if self.fallback.as_deref() == Some(id.as_str())
                    && self.open.as_ref().is_some_and(|o| o.output_id.is_none())
                {
                    self.reopen_output(Some(id), settings, now, out);
                }
            }
        }
    }

    /// The system default output changed: an output on the default reopens on Windows, and on
    /// both systems when it failed (research R7).
    fn default_changed(&mut self, id: Option<String>, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let changed = self.default_output != id;
        self.default_output = id;
        let Some(open) = &self.open else { return };
        if open.output_id.is_none()
            && self.default_output.is_some()
            && (open.output_failed.is_some() || (changed && self.reopens_on_default))
        {
            self.reopen_output(None, settings, now, out);
        }
    }

    /// The user picked the open video device's input: a session on another input opens (both
    /// sides, the bridge empty); the same input keeps playing.
    fn input_picked(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        let Some((_, video)) = &self.video else { return };
        if self.listed
            && let (Some(open), Resolved::Play(input)) = (&self.open, self.resolved(video, settings))
            && open.input_id == input
        {
            return;
        }
        self.close(out);
        self.resolve(settings, out);
    }

    /// The user picked the output: only the output side reopens, when it plays elsewhere.
    fn output_picked(&mut self, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        if self.open.is_none() {
            return;
        }
        let (output, missing) = self.output_to_open(settings);
        self.fallback = missing;
        if self.open.as_ref().is_some_and(|o| o.output_id != output) {
            self.reopen_output(output, settings, now, out);
        }
    }

    fn session_event(&mut self, event: SessionEvent, settings: &Settings, now: Instant, out: &mut Vec<Command>) {
        let number = match &event {
            SessionEvent::Opened { number, .. }
            | SessionEvent::Error { number, .. }
            | SessionEvent::Closed { number } => *number,
        };
        let Some(open) = self.open.as_mut().filter(|o| o.number == number) else {
            // An older session's: no sound plays after its video is gone (research R9).
            return;
        };
        match event {
            SessionEvent::Opened { side, mode, .. } => {
                match side {
                    Side::Input => {
                        open.input = Some(mode);
                        open.input_lost = None;
                    }
                    Side::Output => {
                        open.output = Some(mode);
                        open.output_lost = None;
                        open.output_failed = None;
                        // The chosen output plays again: no fallback.
                        if open.output_id.is_some() {
                            self.fallback = None;
                        }
                    }
                }
                self.show_sides();
            }
            SessionEvent::Error {
                side: Side::Output,
                error,
                ..
            } => {
                log::warn!("audio session {number}: output side: {error}");
                if reconnects(&error, open.output_lost.is_some()) {
                    open.output = None;
                    keep_trying(&mut open.output_lost, now);
                    self.show_sides();
                    return;
                }
                // A default that left waits without a state (Windows names the next default at
                // once).
                let state = |name| match error {
                    AudioError::Gone => AudioState::Opening,
                    AudioError::InUse => AudioState::Held(name),
                    AudioError::Reset
                    | AudioError::Blocked
                    | AudioError::Format
                    | AudioError::Unsupported
                    | AudioError::Failed(_) => AudioState::Failed(name),
                };
                self.output_stopped(state, settings, now, out);
            }
            SessionEvent::Error {
                side: Side::Input,
                error,
                ..
            } => {
                log::warn!("audio session {number}: input side: {error}");
                if reconnects(&error, open.input_lost.is_some()) {
                    open.input = None;
                    keep_trying(&mut open.input_lost, now);
                    self.show_sides();
                    return;
                }
                let id = open.input_id.clone();
                let name = self.name_of(&id);
                if error == AudioError::Gone {
                    // Listed until the monitor's `Removed`: not opened again before it returns.
                    self.inputs.retain(|e| e.id != id);
                    platform::audio::numbered(&mut self.inputs);
                }
                self.close(out);
                self.state = Some(match error {
                    AudioError::Gone => AudioState::Disconnected(name),
                    AudioError::Blocked => {
                        self.access_was_denied = self.access == Access::Denied;
                        AudioState::Blocked
                    }
                    AudioError::InUse => AudioState::Held(name),
                    AudioError::Reset | AudioError::Format | AudioError::Unsupported | AudioError::Failed(_) => {
                        AudioState::Failed(name)
                    }
                });
            }
            SessionEvent::Closed { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {

    use platform::audio::{AudioError, Flow, Format, SampleFormat, StreamMode};

    use super::*;

    const CARD_VIDEO: &str = "mf:ezcap";
    const CARD_INPUT: &str = "{0.0.1.00000000}.{card}";
    const MIC_INPUT: &str = "{0.0.1.00000000}.{mic}";
    const SPEAKERS: &str = "{0.0.0.00000000}.{speakers}";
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
                endpoint(MIC_INPUT, "Microphone (Realtek(R) Audio)", Flow::Input, None),
                endpoint(
                    CARD_INPUT,
                    "Digital Audio Interface (ezcap)",
                    Flow::Input,
                    Some(CARD_LINK),
                ),
            ],
            outputs: vec![endpoint(SPEAKERS, "Speakers (Realtek(R) Audio)", Flow::Output, None)],
            default_output: Some(SPEAKERS.into()),
        })
    }

    fn card() -> VideoDevice {
        VideoDevice {
            id: CARD_VIDEO.into(),
            base_name: "ezcap Game Link".into(),
            link: Some(CARD_LINK.into()),
        }
    }

    /// A webcam with no link and no input of its name.
    fn lonely_camera() -> VideoDevice {
        VideoDevice {
            id: "mf:camera".into(),
            base_name: "NVIDIA Broadcast".into(),
            link: None,
        }
    }

    fn opened(number: u64, side: Side) -> Event {
        Event::Session(SessionEvent::Opened {
            number,
            side,
            mode: StreamMode::Shared,
            format: Format::standard(48000, 2, SampleFormat::I16),
            period_ms: 10.0,
            reported_latency_ms: None,
        })
    }

    fn request(number: u64, input: &str) -> Command {
        Command::Open(SessionRequest {
            number,
            input: Some(input.into()),
            output: None,
            input_exclusive: false,
            output_exclusive: false,
        })
    }

    struct Run {
        audio: AudioController,
        settings: Settings,
        /// What the microphone privacy switch reads.
        access: Access,
        now: Instant,
    }

    impl Run {
        fn new() -> Self {
            Self::on(platform::IS_WINDOWS)
        }

        /// `windows`: an output on the default reopens when the default changes.
        fn on(windows: bool) -> Self {
            Self {
                audio: AudioController::new(windows),
                settings: Settings::default(),
                access: Access::Unknown,
                now: Instant::now(),
            }
        }

        fn set_access(&mut self, access: Access) {
            self.access = access;
        }

        fn send(&mut self, event: Event) -> Vec<Command> {
            self.audio.set_access(self.access);
            self.audio.handle(event, &self.settings, self.now)
        }
    }

    #[test]
    fn opens_with_the_video_and_closes_with_it() {
        let mut run = Run::new();
        assert!(run.send(listed()).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off);

        let commands = run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(commands, [request(1, CARD_INPUT)]);
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.audio.session(), Some(1));

        assert!(run.send(opened(1, Side::Output)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Opening, "one side is not enough");
        run.send(opened(1, Side::Input));
        assert_eq!(run.audio.state(), AudioState::Playing);

        assert_eq!(run.send(Event::VideoClosed { session: 1 }), [Command::Close]);
        assert_eq!(run.audio.state(), AudioState::Off);
        assert_eq!(run.audio.session(), None);
        // Its acknowledgment changes nothing.
        assert!(run.send(Event::Session(SessionEvent::Closed { number: 1 })).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off);
    }

    #[test]
    fn a_chosen_video_device_shows_its_choices_and_opens_nothing() {
        let mut run = Run::new();
        run.send(listed());
        assert!(run.send(Event::VideoChosen(Some(card()))).is_empty());
        assert_eq!(run.audio.video(), Some(&card()));
        let auto = Label::Auto(Some("Digital Audio Interface (ezcap)".into()));
        assert_eq!(run.audio.value(&run.settings), Some(auto.clone()));
        assert_eq!(run.audio.menu(&run.settings)[1].text, auto);

        // A pick is stored for it and opens nothing.
        assert!(run.pick_input(AudioChoice::Input(MIC_INPUT.into())).is_empty());
        assert_eq!(
            run.audio.value(&run.settings),
            Some(Label::Plain("Microphone (Realtek(R) Audio)".into()))
        );
        assert_eq!(run.audio.state(), AudioState::Off);
        assert_eq!(run.audio.session(), None);

        // Cleared, the Audio select has no input group again.
        run.send(Event::VideoChosen(None));
        assert_eq!(run.audio.value(&run.settings), None);
        assert_eq!(run.audio.menu(&run.settings)[0].text, Label::Outputs);
    }

    #[test]
    fn icon_names_follow_the_level() {
        assert_eq!(icon_name(80, true), "off");
        assert_eq!(icon_name(0, false), "off");
        assert_eq!(icon_name(20, false), "low");
        assert_eq!(icon_name(50, false), "medium");
        assert_eq!(icon_name(80, false), "high");
    }

    #[test]
    fn the_volume_reaches_only_an_open_session() {
        let mut run = Run::new();
        run.send(listed());
        let volume = |level, muted| Event::Volume { level, muted };
        assert!(run.send(volume(50, false)).is_empty(), "no session");
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        // Opening already: the bridge takes it as soon as it is made.
        assert_eq!(run.send(volume(50, false)), [Command::SetGain(0.25)]);
        assert_eq!(run.send(volume(50, true)), [Command::SetGain(0.0)]);
        assert_eq!(run.audio.state(), AudioState::Opening, "no reopen");
        run.send(Event::VideoClosed { session: 1 });
        assert!(run.send(volume(80, false)).is_empty());
    }

    #[test]
    fn a_video_opened_before_the_audio_list_waits_for_it() {
        let mut run = Run::new();
        assert!(
            run.send(Event::VideoOpened {
                session: 1,
                device: card(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.send(listed()), [request(1, CARD_INPUT)]);
    }

    #[test]
    fn a_video_switch_while_the_audio_opens_closes_it_and_opens_the_next() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        // The preview closes the old video session and opens the next one.
        assert_eq!(run.send(Event::VideoClosed { session: 1 }), [Command::Close]);
        assert_eq!(
            run.send(Event::VideoOpened {
                session: 2,
                device: card(),
            }),
            [request(2, CARD_INPUT)]
        );
        // The first session's late events are ignored.
        run.send(opened(1, Side::Input));
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Opening);
        run.send(opened(2, Side::Input));
        run.send(opened(2, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
    }

    #[test]
    fn a_video_opened_without_a_close_replaces_the_session() {
        let mut run = Run::new();
        run.settings.touch_device("mf:camera", "NVIDIA Broadcast").audio = MIC_INPUT.into();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        let commands = run.send(Event::VideoOpened {
            session: 2,
            device: lonely_camera(),
        });
        assert_eq!(commands, [Command::Close, request(2, MIC_INPUT)]);
        // The old video session's close comes late: the new one stays.
        assert!(run.send(Event::VideoClosed { session: 1 }).is_empty());
        assert_eq!(run.audio.session(), Some(2));
    }

    #[test]
    fn a_new_mode_of_the_same_device_keeps_the_sound() {
        let mut run = Run::new();
        run.playing();
        // The app sends no close for a reopen of the same device.
        assert!(
            run.send(Event::VideoOpened {
                session: 2,
                device: card(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.session(), Some(1));
        // The audio session now belongs to video session 2.
        assert!(run.send(Event::VideoClosed { session: 1 }).is_empty());
        assert_eq!(run.send(Event::VideoClosed { session: 2 }), [Command::Close]);
    }

    #[test]
    fn a_new_mode_while_opening_keeps_the_session_too() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert!(
            run.send(Event::VideoOpened {
                session: 2,
                device: card(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.audio.session(), Some(1));
    }

    #[test]
    fn a_new_mode_opens_again_when_the_input_resolves_elsewhere() {
        let mut run = Run::new();
        run.playing();
        run.settings.touch_device(CARD_VIDEO, "ezcap Game Link").audio = MIC_INPUT.into();
        let commands = run.send(Event::VideoOpened {
            session: 2,
            device: card(),
        });
        assert_eq!(commands, [Command::Close, request(2, MIC_INPUT)]);
    }

    #[test]
    fn a_new_mode_opens_again_after_an_input_refused_exclusive() {
        let mut run = Run::new();
        run.playing();
        run.send(Event::Session(SessionEvent::Opened {
            number: 1,
            side: Side::Input,
            mode: StreamMode::SharedAfterInUse,
            format: Format::standard(48000, 2, SampleFormat::F32),
            period_ms: 10.0,
            reported_latency_ms: None,
        }));
        assert!(matches!(run.audio.state(), AudioState::InUse(_)));
        let commands = run.send(Event::VideoOpened {
            session: 2,
            device: card(),
        });
        assert_eq!(commands, [Command::Close, request(2, CARD_INPUT)]);
    }

    #[test]
    fn no_paired_input_opens_nothing_until_one_comes() {
        let mut run = Run::new();
        run.send(listed());
        let camera = lonely_camera();
        assert!(
            run.send(Event::VideoOpened {
                session: 1,
                device: camera.clone(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::NoPair);
        // An unrelated output changes nothing; an input with the camera's name pairs.
        assert!(
            run.send(Event::Monitor(AudioEvent::Added(endpoint(
                "{0.0.0.00000000}.{hdmi}",
                "NVIDIA Broadcast",
                Flow::Output,
                None,
            ))))
            .is_empty()
        );
        let mic = "{0.0.1.00000000}.{broadcast}";
        let commands = run.send(Event::Monitor(AudioEvent::Added(endpoint(
            mic,
            "Microphone (NVIDIA Broadcast)",
            Flow::Input,
            None,
        ))));
        assert_eq!(commands, [request(1, mic)]);
        assert_eq!(run.audio.state(), AudioState::Opening);
        // No pair after the video closes is Off.
        run.send(Event::VideoClosed { session: 1 });
        assert_eq!(run.audio.state(), AudioState::Off);
    }

    #[test]
    fn a_late_opened_of_an_old_session_is_ignored() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        run.send(Event::VideoClosed { session: 1 });
        run.send(Event::VideoOpened {
            session: 2,
            device: lonely_camera(),
        });
        assert_eq!(run.audio.state(), AudioState::NoPair);
        run.send(opened(1, Side::Input));
        run.send(opened(1, Side::Output));
        run.send(Event::Session(SessionEvent::Error {
            number: 1,
            side: Side::Input,
            error: AudioError::Gone,
        }));
        assert_eq!(run.audio.state(), AudioState::NoPair);
        assert_eq!(run.audio.session(), None);
    }

    #[test]
    fn the_monitor_keeps_its_lists_and_the_default_output() {
        let mut run = Run::new();
        run.send(listed());
        assert_eq!(run.audio.default_output(), Some(SPEAKERS));
        assert_eq!(
            run.audio.endpoint_name(Some(CARD_INPUT)),
            Some("Digital Audio Interface (ezcap)")
        );
        assert_eq!(run.audio.endpoint_name(None), Some("Speakers (Realtek(R) Audio)"));
        assert_eq!(run.audio.endpoint_name(Some("gone")), None);
        run.send(Event::Monitor(AudioEvent::DefaultOutput(None)));
        assert_eq!(run.audio.default_output(), None);
        assert_eq!(run.audio.endpoint_name(None), None);
        // The card's input leaves before its video opens: nothing pairs by link.
        run.send(Event::Monitor(AudioEvent::Removed(CARD_INPUT.into())));
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(run.audio.state(), AudioState::NoPair);
    }

    const HEADSET: &str = "{0.0.0.00000000}.{headset}";

    fn headset() -> Endpoint {
        endpoint(HEADSET, "Headset (G533)", Flow::Output, None)
    }

    fn open_request(number: u64, input: &str, output: Option<&str>) -> Command {
        Command::Open(SessionRequest {
            number,
            input: Some(input.into()),
            output: output.map(Into::into),
            input_exclusive: false,
            output_exclusive: false,
        })
    }

    fn reopen_output(output: Option<&str>) -> Command {
        Command::ReopenOutput {
            output: output.map(Into::into),
            exclusive: false,
        }
    }

    fn output_error(number: u64, error: AudioError) -> Event {
        Event::Session(SessionEvent::Error {
            number,
            side: Side::Output,
            error,
        })
    }

    impl Run {
        /// The card's video playing with both sides open, as session 1; the headset is listed.
        fn playing(&mut self) {
            self.send(listed());
            self.send(Event::Monitor(AudioEvent::Added(headset())));
            self.send(Event::VideoOpened {
                session: 1,
                device: card(),
            });
            self.send(opened(1, Side::Input));
            self.send(opened(1, Side::Output));
            assert_eq!(self.audio.state(), AudioState::Playing);
        }

        /// Stores the card's input choice and sends the pick, as the app does.
        fn pick_input(&mut self, choice: AudioChoice) -> Vec<Command> {
            self.settings.touch_device(CARD_VIDEO, "ezcap Game Link").audio = choice.to_string();
            self.send(Event::Input(choice))
        }

        fn pick_output(&mut self, choice: OutputChoice) -> Vec<Command> {
            self.settings.audio.output = choice.to_string();
            self.send(Event::Output(choice))
        }
    }

    fn current(items: &[Item]) -> Vec<Label> {
        items.iter().filter(|i| i.current).map(|i| i.text.clone()).collect()
    }

    #[test]
    fn a_stored_input_plays_for_its_device_only() {
        let mut run = Run::new();
        run.settings.touch_device(CARD_VIDEO, "ezcap Game Link").audio = MIC_INPUT.into();
        run.send(listed());
        let commands = run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(commands, [request(1, MIC_INPUT)]);
        // Another device keeps Auto: the camera has no pair.
        run.send(Event::VideoOpened {
            session: 2,
            device: lonely_camera(),
        });
        assert_eq!(run.audio.state(), AudioState::NoPair);
    }

    #[test]
    fn picking_another_input_opens_a_new_session() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(
            run.pick_input(AudioChoice::Input(MIC_INPUT.into())),
            [Command::Close, request(2, MIC_INPUT)]
        );
        assert_eq!(run.audio.state(), AudioState::Opening);
        // Auto pairs the card again: another session.
        assert_eq!(
            run.pick_input(AudioChoice::Auto),
            [Command::Close, request(3, CARD_INPUT)]
        );
    }

    #[test]
    fn picking_the_input_already_playing_changes_nothing() {
        let mut run = Run::new();
        run.playing();
        assert!(run.pick_input(AudioChoice::Input(CARD_INPUT.into())).is_empty());
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.session(), Some(1));
    }

    #[test]
    fn no_audio_closes_the_session_and_auto_opens_it_again() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(run.pick_input(AudioChoice::None), [Command::Close]);
        assert_eq!(run.audio.state(), AudioState::Off);
        assert_eq!(run.audio.session(), None);
        // Remembered: the device opens again without sound.
        run.send(Event::VideoClosed { session: 1 });
        assert!(
            run.send(Event::VideoOpened {
                session: 2,
                device: card(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::Off);
        assert_eq!(run.pick_input(AudioChoice::Auto), [request(2, CARD_INPUT)]);
    }

    #[test]
    fn a_pick_from_no_pair_opens_the_input() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: lonely_camera(),
        });
        assert_eq!(run.audio.state(), AudioState::NoPair);
        run.settings.touch_device("mf:camera", "NVIDIA Broadcast").audio = MIC_INPUT.into();
        assert_eq!(
            run.send(Event::Input(AudioChoice::Input(MIC_INPUT.into()))),
            [request(1, MIC_INPUT)]
        );
    }

    #[test]
    fn a_missing_input_is_disconnected_until_it_returns() {
        let mut run = Run::new();
        run.send(listed());
        let usb = "{0.0.1.00000000}.{usb}";
        run.send(Event::Monitor(AudioEvent::Added(endpoint(
            usb,
            "Line In (USB Audio)",
            Flow::Input,
            None,
        ))));
        run.send(Event::Monitor(AudioEvent::Removed(usb.into())));
        run.settings.touch_device(CARD_VIDEO, "ezcap Game Link").audio = usb.into();
        assert!(
            run.send(Event::VideoOpened {
                session: 1,
                device: card(),
            })
            .is_empty()
        );
        // Named as when it was last seen.
        assert_eq!(
            run.audio.state(),
            AudioState::Disconnected("Line In (USB Audio)".into())
        );
        // Another input changes nothing; the chosen one opens.
        assert!(
            run.send(Event::Monitor(AudioEvent::Added(endpoint(
                "{0.0.1.00000000}.{other}",
                "Other",
                Flow::Input,
                None,
            ))))
            .is_empty()
        );
        let commands = run.send(Event::Monitor(AudioEvent::Added(endpoint(
            usb,
            "Line In (USB Audio)",
            Flow::Input,
            None,
        ))));
        assert_eq!(commands, [request(1, usb)]);
        assert_eq!(run.audio.state(), AudioState::Opening);
    }

    #[test]
    fn an_input_never_seen_is_named_by_its_id() {
        let mut run = Run::new();
        run.settings.touch_device(CARD_VIDEO, "ezcap Game Link").audio = "gone".into();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(run.audio.state(), AudioState::Disconnected("gone".into()));
        assert_eq!(run.audio.value(&run.settings), Some(Label::Plain("gone".into())));
    }

    #[test]
    fn the_stored_output_opens_with_the_session() {
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.send(listed());
        run.send(Event::Monitor(AudioEvent::Added(headset())));
        let commands = run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(commands, [open_request(1, CARD_INPUT, Some(HEADSET))]);
        assert_eq!(run.audio.fallback(), None);
    }

    #[test]
    fn an_output_pick_reopens_only_the_output() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(
            run.pick_output(OutputChoice::Device(HEADSET.into())),
            [reopen_output(Some(HEADSET))]
        );
        assert_eq!(run.audio.state(), AudioState::Playing, "the input keeps playing");
        assert_eq!(run.audio.session(), Some(1));
        assert_eq!(run.pick_output(OutputChoice::Default), [reopen_output(None)]);
        // The same output again: nothing.
        assert!(run.pick_output(OutputChoice::Default).is_empty());
    }

    #[test]
    fn an_output_pick_without_a_session_waits_for_the_next_open() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::Monitor(AudioEvent::Added(headset())));
        assert!(run.pick_output(OutputChoice::Device(HEADSET.into())).is_empty());
        assert_eq!(
            run.send(Event::VideoOpened {
                session: 1,
                device: card(),
            }),
            [open_request(1, CARD_INPUT, Some(HEADSET))]
        );
    }

    #[test]
    fn a_missing_output_plays_on_the_default_until_it_returns() {
        let mut run = Run::new();
        run.send(Event::Monitor(AudioEvent::Added(headset())));
        run.send(Event::Monitor(AudioEvent::Removed(HEADSET.into())));
        run.settings.audio.output = HEADSET.into();
        run.send(listed());
        let commands = run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(commands, [open_request(1, CARD_INPUT, None)]);
        run.send(opened(1, Side::Input));
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.fallback().as_deref(), Some("Headset (G533)"));
        // It returns: the output moves back; the flag clears when it opens there.
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::Added(headset()))),
            [reopen_output(Some(HEADSET))]
        );
        assert!(run.audio.fallback().is_some());
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.fallback(), None);
    }

    #[test]
    fn a_chosen_output_that_fails_falls_back_to_the_default() {
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.playing();
        // Unplugged: the monitor's remove, then the side's error.
        assert!(run.send(Event::Monitor(AudioEvent::Removed(HEADSET.into()))).is_empty());
        assert_eq!(run.send(output_error(1, AudioError::Gone)), [reopen_output(None)]);
        assert_eq!(run.audio.fallback().as_deref(), Some("Headset (G533)"));
        assert_eq!(run.audio.session(), Some(1), "the input keeps playing");
        // Picking the default clears the flag without a reopen.
        assert!(run.pick_output(OutputChoice::Default).is_empty());
        assert_eq!(run.audio.fallback(), None);
    }

    #[test]
    fn the_fallback_ends_with_the_session() {
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert!(run.audio.fallback().is_some());
        run.send(Event::VideoClosed { session: 1 });
        assert_eq!(run.audio.fallback(), None);
    }

    #[test]
    fn a_chosen_output_missing_at_start_shows_its_stored_name() {
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.settings.touch_audio_device(HEADSET, "Headset (G533)");
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(run.audio.fallback().as_deref(), Some("Headset (G533)"));
        let outputs = run.audio.output_items(&run.settings);
        let missing = outputs.iter().find(|i| i.missing).unwrap();
        assert_eq!(missing.text, Label::Plain("Headset (G533)".into()));
        // Never seen and not stored: its id.
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.send(listed());
        let outputs = run.audio.output_items(&run.settings);
        assert_eq!(outputs.last().unwrap().text, Label::Plain(HEADSET.into()));
    }

    #[test]
    fn windows_reopens_an_output_on_the_default_when_the_default_changes() {
        let mut run = Run::on(true);
        run.playing();
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(HEADSET.into())))),
            [reopen_output(None)]
        );
        // The same default again, or none: nothing.
        assert!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(HEADSET.into()))))
                .is_empty()
        );
        assert!(run.send(Event::Monitor(AudioEvent::DefaultOutput(None))).is_empty());
        // A chosen output stays where it is.
        run.pick_output(OutputChoice::Device(HEADSET.into()));
        assert!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(SPEAKERS.into()))))
                .is_empty()
        );
    }

    #[test]
    fn linux_leaves_the_default_move_to_pipewire() {
        let mut run = Run::on(false);
        run.playing();
        assert!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(HEADSET.into()))))
                .is_empty()
        );
        assert_eq!(run.audio.default_output(), Some(HEADSET));
        assert_eq!(
            run.audio.endpoint_name(None),
            Some("Headset (G533)"),
            "only the name changes"
        );
    }

    #[test]
    fn a_failed_output_on_the_default_reopens_when_a_default_returns() {
        for windows in [false, true] {
            let mut run = Run::on(windows);
            run.playing();
            // PipeWire restarts: the side on the default fails, every endpoint leaves and comes
            // back, then the default is named again (research R7).
            assert!(
                run.send(output_error(1, AudioError::Failed("stream error".into())))
                    .is_empty()
            );
            run.send(Event::Monitor(AudioEvent::Removed(SPEAKERS.into())));
            assert!(run.send(Event::Monitor(AudioEvent::DefaultOutput(None))).is_empty());
            run.send(Event::Monitor(AudioEvent::Added(endpoint(
                SPEAKERS,
                "Speakers (Realtek(R) Audio)",
                Flow::Output,
                None,
            ))));
            assert_eq!(
                run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(SPEAKERS.into())))),
                [reopen_output(None)],
                "windows {windows}"
            );
            run.send(opened(1, Side::Output));
            // Reopened once: the next default change follows the system's rule.
            let again = run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(SPEAKERS.into()))));
            assert!(again.is_empty(), "windows {windows}");
        }
    }

    #[test]
    fn the_menu_lists_inputs_and_outputs_with_the_choices_marked() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::Monitor(AudioEvent::Added(headset())));
        // No video device: the output group only.
        let menu = run.audio.menu(&run.settings);
        assert_eq!(menu[0].text, Label::Outputs);
        assert_eq!(menu.len(), 4);

        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        let menu = run.audio.menu(&run.settings);
        let texts: Vec<Label> = menu.iter().map(|i| i.text.clone()).collect();
        assert_eq!(
            texts,
            [
                Label::Inputs,
                Label::Auto(Some("Digital Audio Interface (ezcap)".into())),
                Label::Plain("Microphone (Realtek(R) Audio)".into()),
                Label::Plain("Digital Audio Interface (ezcap)".into()),
                Label::NoAudio,
                Label::Outputs,
                Label::SystemDefault(Some("Speakers (Realtek(R) Audio)".into())),
                Label::Plain("Speakers (Realtek(R) Audio)".into()),
                Label::Plain("Headset (G533)".into()),
            ]
        );
        assert!(menu.iter().filter(|i| i.text.is_header()).all(|i| i.pick.is_none()));
        assert_eq!(
            current(&menu),
            [
                Label::Auto(Some("Digital Audio Interface (ezcap)".into())),
                Label::SystemDefault(Some("Speakers (Realtek(R) Audio)".into())),
            ]
        );
        assert_eq!(menu[4].pick, Some(Pick::Input(AudioChoice::None)));
        assert_eq!(menu[8].pick, Some(Pick::Output(OutputChoice::Device(HEADSET.into()))));

        run.pick_input(AudioChoice::Input(MIC_INPUT.into()));
        run.pick_output(OutputChoice::Device(HEADSET.into()));
        assert_eq!(
            current(&run.audio.menu(&run.settings)),
            [
                Label::Plain("Microphone (Realtek(R) Audio)".into()),
                Label::Plain("Headset (G533)".into()),
            ]
        );
        assert_eq!(
            run.audio.value(&run.settings),
            Some(Label::Plain("Microphone (Realtek(R) Audio)".into()))
        );
    }

    #[test]
    fn the_menu_follows_the_lists_and_names_a_missing_pair_none() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: lonely_camera(),
        });
        assert_eq!(run.audio.value(&run.settings), Some(Label::Auto(None)));
        let menu = run.audio.menu(&run.settings);
        assert_eq!(current(&menu)[0], Label::Auto(None));
        // Two inputs of one name are numbered; one that leaves is gone from the menu.
        let twin = "{0.0.1.00000000}.{mic2}";
        run.send(Event::Monitor(AudioEvent::Added(endpoint(
            twin,
            "Microphone (Realtek(R) Audio)",
            Flow::Input,
            None,
        ))));
        // The notice first: no paired input.
        assert_eq!(run.audio.menu(&run.settings)[0].text, Label::Notice(Notice::NoPair));
        let names: Vec<Label> = run.audio.menu(&run.settings)[3..6]
            .iter()
            .map(|i| i.text.clone())
            .collect();
        assert_eq!(
            names,
            [
                Label::Plain("Microphone (Realtek(R) Audio)".into()),
                Label::Plain("Digital Audio Interface (ezcap)".into()),
                Label::Plain("Microphone (Realtek(R) Audio) (2)".into()),
            ]
        );
        run.send(Event::Monitor(AudioEvent::Removed(CARD_INPUT.into())));
        assert_eq!(run.audio.menu(&run.settings).len(), 9);
        // A chosen output that is missing stays last in its group, marked and missing.
        run.settings.audio.output = HEADSET.into();
        let outputs = run.audio.output_items(&run.settings);
        let last = outputs.last().unwrap();
        assert_eq!(current(&outputs), std::slice::from_ref(&last.text));
        assert!(last.missing);
        assert_eq!(last.pick, Some(Pick::Output(OutputChoice::Device(HEADSET.into()))));
        assert_eq!(outputs.iter().filter(|i| i.missing).count(), 1);
    }

    fn input_error(number: u64, error: AudioError) -> Event {
        Event::Session(SessionEvent::Error {
            number,
            side: Side::Input,
            error,
        })
    }

    /// The menu's first rows: the notice and its action, if any.
    fn top(run: &Run) -> (Option<Label>, Option<Pick>) {
        let menu = run.audio.menu(&run.settings);
        let notice = menu
            .first()
            .map(|i| i.text.clone())
            .filter(|t| matches!(t, Label::Notice(_)));
        let action = menu.get(1).and_then(|i| match i.pick {
            Some(Pick::Action(_)) => i.pick.clone(),
            _ => None,
        });
        (notice, action)
    }

    /// The first list without one input.
    fn listed_without(id: &str) -> Event {
        let Event::Monitor(AudioEvent::Listed {
            mut inputs,
            outputs,
            default_output,
        }) = listed()
        else {
            unreachable!()
        };
        inputs.retain(|e| e.id != id);
        Event::Monitor(AudioEvent::Listed {
            inputs,
            outputs,
            default_output,
        })
    }

    #[test]
    fn a_chosen_input_unplugged_is_disconnected_until_it_returns() {
        let mut run = Run::new();
        run.playing();
        run.pick_input(AudioChoice::Input(MIC_INPUT.into()));
        run.send(opened(2, Side::Input));
        run.send(opened(2, Side::Output));
        // Unplugged: the side's error, then (or before) the monitor's remove.
        assert_eq!(run.send(input_error(2, AudioError::Gone)), [Command::Close]);
        let name = "Microphone (Realtek(R) Audio)".to_string();
        assert_eq!(run.audio.state(), AudioState::Disconnected(name.clone()));
        assert_eq!(run.audio.tag(), Some(StateTag::Disconnected));
        assert_eq!(
            top(&run),
            (Some(Label::Notice(Notice::Disconnected(name.clone()))), None)
        );
        assert_eq!(run.audio.session(), None);
        assert!(
            run.send(Event::Monitor(AudioEvent::Removed(MIC_INPUT.into())))
                .is_empty()
        );
        // Gone from the list, it stays in the menu, marked and missing, and in the value.
        let menu = run.audio.menu(&run.settings);
        let missing: Vec<&Item> = menu.iter().filter(|i| i.missing).collect();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].text, Label::Plain(name.clone()));
        assert!(missing[0].current);
        assert_eq!(current(&menu)[0], Label::Plain(name.clone()));
        assert_eq!(run.audio.value(&run.settings), Some(Label::Plain(name)));
        // Another input, or the monitor's list read again: still waiting.
        assert!(
            run.send(Event::Monitor(AudioEvent::Added(endpoint(
                "{0.0.1.00000000}.{other}",
                "Other",
                Flow::Input,
                None,
            ))))
            .is_empty()
        );
        assert!(run.send(listed_without(MIC_INPUT)).is_empty());
        assert_eq!(run.audio.tag(), Some(StateTag::Disconnected));
        // It returns: a new session on it.
        let commands = run.send(Event::Monitor(AudioEvent::Added(endpoint(
            MIC_INPUT,
            "Microphone (Realtek(R) Audio)",
            Flow::Input,
            None,
        ))));
        assert_eq!(commands, [request(3, MIC_INPUT)]);
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.audio.tag(), None);
    }

    #[test]
    fn auto_never_names_a_chosen_input_that_left() {
        let mut run = Run::new();
        let pick = |run: &mut Run, choice: AudioChoice| {
            let camera = lonely_camera();
            run.settings.touch_device(&camera.id, &camera.base_name).audio = choice.to_string();
            run.send(Event::Input(choice))
        };
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: lonely_camera(),
        });
        assert_eq!(
            pick(&mut run, AudioChoice::Input(MIC_INPUT.into())),
            [request(1, MIC_INPUT)]
        );
        run.send(input_error(1, AudioError::Gone));
        run.send(Event::Monitor(AudioEvent::Removed(MIC_INPUT.into())));
        let name = "Microphone (Realtek(R) Audio)".to_string();
        assert_eq!(run.audio.state(), AudioState::Disconnected(name.clone()));
        // The camera has no paired input: only the chosen row has the name.
        let menu = run.audio.menu(&run.settings);
        let auto = menu.iter().find(|i| matches!(i.text, Label::Auto(_))).unwrap();
        assert_eq!(auto.text, Label::Auto(None));
        assert!(!auto.current && !auto.missing);
        assert_eq!(run.audio.value(&run.settings), Some(Label::Plain(name)));
        // Auto picked: nothing to pair, and still no name.
        pick(&mut run, AudioChoice::Auto);
        assert_eq!(run.audio.state(), AudioState::NoPair);
        assert_eq!(run.audio.value(&run.settings), Some(Label::Auto(None)));
    }

    #[test]
    fn a_paired_input_that_leaves_is_disconnected_not_unpaired() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(run.send(input_error(1, AudioError::Gone)), [Command::Close]);
        assert_eq!(
            run.audio.state(),
            AudioState::Disconnected("Digital Audio Interface (ezcap)".into())
        );
        // The monitor's remove comes after: the state stays (not No paired audio).
        run.send(Event::Monitor(AudioEvent::Removed(CARD_INPUT.into())));
        assert!(matches!(run.audio.state(), AudioState::Disconnected(_)));
        // Auto keeps the name of the input that left, marked and missing.
        let auto = Label::Auto(Some("Digital Audio Interface (ezcap)".into()));
        assert_eq!(run.audio.value(&run.settings), Some(auto.clone()));
        let menu = run.audio.menu(&run.settings);
        let row = menu.iter().find(|i| i.text == auto).unwrap();
        assert!(row.current && row.missing);
        let commands = run.send(Event::Monitor(AudioEvent::Added(endpoint(
            CARD_INPUT,
            "Digital Audio Interface (ezcap)",
            Flow::Input,
            Some(CARD_LINK),
        ))));
        assert_eq!(commands, [request(2, CARD_INPUT)]);
    }

    #[test]
    fn a_blocked_input_opens_when_access_is_back() {
        let mut run = Run::new();
        run.playing();
        run.set_access(Access::Denied);
        assert_eq!(run.send(input_error(1, AudioError::Blocked)), [Command::Close]);
        assert_eq!(run.audio.state(), AudioState::Blocked);
        assert_eq!(run.audio.tag(), Some(StateTag::Blocked));
        assert_eq!(
            top(&run),
            (
                Some(Label::Notice(Notice::Blocked)),
                Some(Pick::Action(Action::OpenPrivacy))
            )
        );
        assert!(run.audio.watches_access());
        assert!(run.send(Event::AccessCheck).is_empty(), "still off");
        // Try again is not its action.
        assert!(run.send(Event::TryAgain).is_empty());
        run.set_access(Access::Allowed);
        assert_eq!(run.send(Event::AccessCheck), [request(2, CARD_INPUT)]);
        assert!(!run.audio.watches_access());
        assert!(run.send(Event::AccessCheck).is_empty());
    }

    #[test]
    fn access_denied_before_opening_opens_nothing() {
        let mut run = Run::new();
        run.set_access(Access::Denied);
        run.send(listed());
        assert!(
            run.send(Event::VideoOpened {
                session: 1,
                device: card(),
            })
            .is_empty()
        );
        assert_eq!(run.audio.state(), AudioState::Blocked);
        run.send(Event::AccessCheck);
        run.set_access(Access::Allowed);
        assert_eq!(run.send(Event::AccessCheck), [request(1, CARD_INPUT)]);
        // Nothing to play needs no access: No audio stays Off.
        run.set_access(Access::Denied);
        run.pick_input(AudioChoice::None);
        assert_eq!(run.audio.state(), AudioState::Off);
        assert!(!run.audio.watches_access());
    }

    #[test]
    fn a_blocked_input_without_a_switch_read_off_waits() {
        // Blocked by the session while the switch reads on (the error and the switch disagree):
        // only a read that goes off and then on again opens it.
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Blocked));
        run.set_access(Access::Allowed);
        assert!(run.send(Event::AccessCheck).is_empty());
        run.set_access(Access::Denied);
        run.send(Event::AccessCheck);
        run.set_access(Access::Unknown);
        assert_eq!(run.send(Event::AccessCheck), [request(2, CARD_INPUT)]);
    }

    #[test]
    fn a_held_input_opens_again_on_try_again() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(run.send(input_error(1, AudioError::InUse)), [Command::Close]);
        assert_eq!(
            run.audio.state(),
            AudioState::Held("Digital Audio Interface (ezcap)".into())
        );
        assert_eq!(run.audio.tag(), Some(StateTag::InUse));
        assert_eq!(
            top(&run),
            (
                Some(Label::Notice(Notice::Held("Digital Audio Interface (ezcap)".into()))),
                Some(Pick::Action(Action::TryAgain))
            )
        );
        // No automatic retry: the monitor's events change nothing.
        assert!(run.send(listed()).is_empty());
        assert_eq!(run.send(Event::TryAgain), [request(2, CARD_INPUT)]);
        assert_eq!(run.audio.state(), AudioState::Opening);
    }

    #[test]
    fn a_failed_input_opens_again_on_try_again() {
        for error in [AudioError::Format, AudioError::Failed("0x88890004".into())] {
            let mut run = Run::new();
            run.playing();
            assert_eq!(run.send(input_error(1, error)), [Command::Close]);
            let name = "Digital Audio Interface (ezcap)".to_string();
            assert_eq!(run.audio.state(), AudioState::Failed(name.clone()));
            assert_eq!(run.audio.tag(), Some(StateTag::Failed));
            assert_eq!(
                top(&run),
                (
                    Some(Label::Notice(Notice::Failed(name))),
                    Some(Pick::Action(Action::TryAgain))
                )
            );
            assert_eq!(run.send(Event::TryAgain), [request(2, CARD_INPUT)]);
            // Try again while it plays does nothing.
            run.send(opened(2, Side::Input));
            run.send(opened(2, Side::Output));
            assert!(run.send(Event::TryAgain).is_empty());
        }
    }

    #[test]
    fn an_input_error_of_an_opening_session_shows_its_state() {
        let mut run = Run::new();
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        run.send(opened(1, Side::Output));
        assert_eq!(run.send(input_error(1, AudioError::InUse)), [Command::Close]);
        assert!(matches!(run.audio.state(), AudioState::Held(_)));
        // A late `Opened` of the closed session changes nothing.
        run.send(opened(1, Side::Input));
        assert!(matches!(run.audio.state(), AudioState::Held(_)));
    }

    #[test]
    fn a_failed_default_output_keeps_the_input_and_reopens_on_a_default() {
        let mut run = Run::on(false);
        run.playing();
        assert!(
            run.send(output_error(1, AudioError::Failed("stream error".into())))
                .is_empty(),
            "the input keeps its side"
        );
        let speakers = "Speakers (Realtek(R) Audio)".to_string();
        assert_eq!(run.audio.state(), AudioState::Failed(speakers.clone()));
        assert_eq!(
            top(&run),
            (
                Some(Label::Notice(Notice::Failed(speakers))),
                Some(Pick::Action(Action::TryAgain))
            )
        );
        assert_eq!(run.audio.session(), Some(1));
        // A default named again reopens it (research R7).
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(SPEAKERS.into())))),
            [reopen_output(None)]
        );
        assert_eq!(run.audio.state(), AudioState::Opening);
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
    }

    #[test]
    fn a_held_default_output_opens_a_new_session_on_try_again() {
        let mut run = Run::new();
        run.playing();
        assert!(run.send(output_error(1, AudioError::InUse)).is_empty());
        assert_eq!(
            run.audio.state(),
            AudioState::Held("Speakers (Realtek(R) Audio)".into())
        );
        assert_eq!(run.audio.tag(), Some(StateTag::InUse));
        assert_eq!(run.send(Event::TryAgain), [Command::Close, request(2, CARD_INPUT)]);
    }

    #[test]
    fn a_default_output_that_leaves_waits_for_the_next_default() {
        let mut run = Run::on(true);
        run.playing();
        assert!(run.send(output_error(1, AudioError::Gone)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.audio.tag(), None);
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(HEADSET.into())))),
            [reopen_output(None)]
        );
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
    }

    #[test]
    fn a_held_chosen_output_falls_back_and_says_so() {
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.playing();
        assert_eq!(run.send(output_error(1, AudioError::InUse)), [reopen_output(None)]);
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.tag(), None, "the fallback has no tag");
        assert_eq!(
            top(&run),
            (Some(Label::Notice(Notice::Fallback("Headset (G533)".into()))), None)
        );
    }

    #[test]
    fn video_states_win_over_audio_states() {
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Failed("x".into())));
        assert!(run.audio.tag().is_some());
        // The video session ends (its own state shows): no audio state, no notice.
        assert!(run.send(Event::VideoClosed { session: 1 }).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off);
        assert_eq!(run.audio.tag(), None);
        assert_eq!(top(&run), (None, None));
        assert!(run.send(Event::TryAgain).is_empty());
        // Blocked waits no more once the video is gone.
        run.set_access(Access::Denied);
        run.send(Event::VideoOpened {
            session: 2,
            device: card(),
        });
        assert!(run.audio.watches_access());
        run.send(Event::VideoClosed { session: 2 });
        assert!(!run.audio.watches_access());
    }

    fn opened_in(number: u64, side: Side, mode: StreamMode) -> Event {
        match opened(number, side) {
            Event::Session(SessionEvent::Opened {
                number,
                side,
                format,
                period_ms,
                reported_latency_ms,
                ..
            }) => Event::Session(SessionEvent::Opened {
                number,
                side,
                mode,
                format,
                period_ms,
                reported_latency_ms,
            }),
            _ => unreachable!(),
        }
    }

    impl Run {
        /// Stores an endpoint's exclusive box and sends the change, as the app does.
        fn set_exclusive(&mut self, id: &str, on: bool) -> Vec<Command> {
            self.settings.touch_audio_device(id, "").exclusive = on;
            self.send(Event::Exclusive(id.into()))
        }
    }

    #[test]
    fn the_session_asks_exclusive_for_the_checked_endpoints() {
        let mut run = Run::new();
        run.settings.touch_audio_device(CARD_INPUT, "").exclusive = true;
        // The system default output is asked exclusive by its endpoint's box.
        run.settings.touch_audio_device(SPEAKERS, "").exclusive = true;
        run.send(listed());
        let commands = run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        assert_eq!(
            commands,
            [Command::Open(SessionRequest {
                number: 1,
                input: Some(CARD_INPUT.into()),
                output: None,
                input_exclusive: true,
                output_exclusive: true,
            })]
        );
    }

    #[test]
    fn a_box_change_reopens_only_the_side_on_that_endpoint() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(
            run.set_exclusive(CARD_INPUT, true),
            [Command::ReopenInput {
                input: CARD_INPUT.into(),
                exclusive: true,
            }]
        );
        run.send(opened_in(1, Side::Input, StreamMode::Exclusive));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(
            run.audio.tag(),
            None,
            "exclusive is no problem: the menu row's tag says it"
        );
        // The output follows the default: the default's box reopens it.
        assert_eq!(
            run.set_exclusive(SPEAKERS, true),
            [Command::ReopenOutput {
                output: None,
                exclusive: true,
            }]
        );
        // An endpoint the preview does not use changes nothing.
        assert!(run.set_exclusive(MIC_INPUT, true).is_empty());
        assert!(run.set_exclusive(HEADSET, true).is_empty());
        // Unchecked: back to shared, the tag goes with it.
        run.send(opened_in(1, Side::Output, StreamMode::Shared));
        assert_eq!(
            run.set_exclusive(CARD_INPUT, false),
            [Command::ReopenInput {
                input: CARD_INPUT.into(),
                exclusive: false,
            }]
        );
        run.send(opened_in(1, Side::Input, StreamMode::Shared));
        assert_eq!(run.audio.tag(), None);
        // A chosen output opens with its own box, and its box reopens it.
        assert_eq!(
            run.pick_output(OutputChoice::Device(HEADSET.into())),
            [Command::ReopenOutput {
                output: Some(HEADSET.into()),
                exclusive: true,
            }]
        );
        run.send(opened(1, Side::Output));
        assert_eq!(
            run.set_exclusive(HEADSET, false),
            [Command::ReopenOutput {
                output: Some(HEADSET.into()),
                exclusive: false,
            }]
        );
    }

    #[test]
    fn no_box_change_reaches_a_closed_session() {
        let mut run = Run::new();
        run.send(listed());
        assert!(run.set_exclusive(CARD_INPUT, true).is_empty());
    }

    #[test]
    fn an_exclusive_side_refused_plays_shared_and_says_so() {
        let mut run = Run::new();
        run.settings.touch_audio_device(CARD_INPUT, "").exclusive = true;
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        run.send(opened_in(1, Side::Input, StreamMode::SharedAfterInUse));
        assert_eq!(run.audio.state(), AudioState::Opening);
        run.send(opened(1, Side::Output));
        assert_eq!(
            run.audio.state(),
            AudioState::InUse("Digital Audio Interface (ezcap)".into())
        );
        assert_eq!(run.audio.tag(), Some(StateTag::InUse));
        assert_eq!(
            top(&run),
            (
                Some(Label::Notice(Notice::InUse("Digital Audio Interface (ezcap)".into()))),
                None
            ),
            "no action: exclusive is asked again at the next open"
        );
        // The next open asks exclusive again, and it is granted.
        assert_eq!(
            run.set_exclusive(CARD_INPUT, true),
            [Command::ReopenInput {
                input: CARD_INPUT.into(),
                exclusive: true,
            }]
        );
        run.send(opened_in(1, Side::Input, StreamMode::Exclusive));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(
            run.audio.tag(),
            None,
            "exclusive is no problem: the menu row's tag says it"
        );
    }

    #[test]
    fn a_refused_output_names_the_default_it_plays_on() {
        let mut run = Run::new();
        run.settings.touch_audio_device(SPEAKERS, "").exclusive = true;
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        run.send(opened(1, Side::Input));
        run.send(opened_in(1, Side::Output, StreamMode::SharedAfterInUse));
        assert_eq!(
            run.audio.state(),
            AudioState::InUse("Speakers (Realtek(R) Audio)".into())
        );
    }

    #[test]
    fn the_menu_tags_the_exclusive_endpoints() {
        let mut run = Run::new();
        run.settings.touch_audio_device(CARD_INPUT, "").exclusive = true;
        run.settings.touch_audio_device(SPEAKERS, "").exclusive = true;
        run.send(listed());
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        let menu = run.audio.menu(&run.settings);
        let tagged = |text: &Label| menu.iter().find(|i| &i.text == text).map(|i| i.exclusive);
        assert_eq!(
            tagged(&Label::Plain("Digital Audio Interface (ezcap)".into())),
            Some(true)
        );
        assert_eq!(
            tagged(&Label::Plain("Microphone (Realtek(R) Audio)".into())),
            Some(false)
        );
        assert_eq!(
            menu.iter()
                .find(|i| matches!(i.text, Label::Auto(_)))
                .map(|i| i.exclusive),
            Some(true),
            "Auto names the card"
        );
        assert_eq!(tagged(&Label::NoAudio), Some(false));
        assert_eq!(
            menu.iter()
                .find(|i| matches!(i.text, Label::SystemDefault(_)))
                .map(|i| i.exclusive),
            Some(true),
            "the default output is the speakers"
        );
        assert_eq!(tagged(&Label::Plain("Speakers (Realtek(R) Audio)".into())), Some(true));
    }

    #[test]
    fn the_settings_rows_mark_the_endpoints_in_use() {
        let mut run = Run::new();
        run.settings.touch_audio_device(MIC_INPUT, "").exclusive = true;
        run.send(listed());
        let row = |id: &str, name: &str, exclusive, in_use| ExclusiveRow {
            id: id.into(),
            name: name.into(),
            exclusive,
            in_use,
        };
        let (inputs, outputs) = run.audio.exclusive_rows(&run.settings);
        assert_eq!(
            inputs,
            [
                row(MIC_INPUT, "Microphone (Realtek(R) Audio)", true, false),
                row(CARD_INPUT, "Digital Audio Interface (ezcap)", false, false),
            ]
        );
        assert_eq!(outputs, [row(SPEAKERS, "Speakers (Realtek(R) Audio)", false, false)]);
        run.send(Event::VideoOpened {
            session: 1,
            device: card(),
        });
        run.send(opened(1, Side::Input));
        run.send(opened(1, Side::Output));
        let (inputs, outputs) = run.audio.exclusive_rows(&run.settings);
        assert_eq!(
            inputs,
            [
                row(CARD_INPUT, "Digital Audio Interface (ezcap)", false, true),
                row(MIC_INPUT, "Microphone (Realtek(R) Audio)", true, false),
            ],
            "the input in use comes first"
        );
        assert!(outputs[0].in_use, "the default output the preview plays on");
        run.send(Event::VideoClosed { session: 1 });
        let (inputs, outputs) = run.audio.exclusive_rows(&run.settings);
        assert!(inputs.iter().chain(&outputs).all(|r| !r.in_use));
        assert_eq!(inputs[0].id, MIC_INPUT, "the system's order again");
    }

    const CARD_NAME: &str = "Digital Audio Interface (ezcap)";
    const SPEAKERS_NAME: &str = "Speakers (Realtek(R) Audio)";

    fn reopen_input() -> Command {
        Command::ReopenInput {
            input: CARD_INPUT.into(),
            exclusive: false,
        }
    }

    impl Run {
        fn after(&mut self, seconds: f64) {
            self.now += std::time::Duration::from_secs_f64(seconds);
        }

        /// The time goes on to the next wake, which is handled; how far it was, in seconds.
        fn wake(&mut self) -> (f64, Vec<Command>) {
            let at = self.audio.wake_at().expect("a side is tried again");
            let wait = at.saturating_duration_since(self.now);
            self.now += wait;
            (wait.as_secs_f64(), self.send(Event::TriesDue))
        }

        fn reconnecting(&self, name: &str) {
            assert_eq!(self.audio.state(), AudioState::Reconnecting(name.into()));
        }
    }

    // Reliability FR-004.
    #[test]
    fn a_reset_input_comes_back_by_itself_and_the_output_plays_on() {
        let mut run = Run::new();
        run.playing();
        assert!(
            run.send(input_error(1, AudioError::Reset)).is_empty(),
            "the session stays"
        );
        run.reconnecting(CARD_NAME);
        assert_eq!(run.audio.tag(), Some(StateTag::Reconnecting));
        assert_eq!(
            top(&run),
            (
                Some(Label::Notice(Notice::Reconnecting(CARD_NAME.into()))),
                Some(Pick::Action(Action::TryAgain))
            )
        );
        assert!(run.send(Event::TriesDue).is_empty(), "nothing before 1 s");
        // Each way a try can find the device not ready yet: the steps go on.
        for (wait, error) in [
            (1.0, AudioError::Reset),
            (2.0, AudioError::Failed("service".into())),
            (5.0, AudioError::Format),
            (5.0, AudioError::Unsupported),
        ] {
            assert_eq!(run.wake(), (wait, vec![reopen_input()]));
            run.reconnecting(CARD_NAME);
            assert!(run.send(input_error(1, error)).is_empty());
        }
        assert_eq!(run.wake().1, [reopen_input()]);
        run.send(opened(1, Side::Input));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.wake_at(), None);
        // A new failure starts over.
        run.send(input_error(1, AudioError::Reset));
        assert_eq!(run.wake(), (1.0, vec![reopen_input()]));
    }

    #[test]
    fn a_reset_output_comes_back_on_the_same_device_in_its_mode() {
        for chosen in [None, Some(HEADSET)] {
            let mut run = Run::new();
            run.settings.audio.output = chosen.unwrap_or_default().into();
            let id = chosen.unwrap_or(SPEAKERS);
            run.settings.touch_audio_device(id, "x").exclusive = true;
            run.playing();
            assert!(run.send(output_error(1, AudioError::Reset)).is_empty());
            run.reconnecting(if chosen.is_some() {
                "Headset (G533)"
            } else {
                SPEAKERS_NAME
            });
            assert_eq!(run.audio.fallback(), None);
            let reopen = Command::ReopenOutput {
                output: chosen.map(Into::into),
                exclusive: true,
            };
            assert_eq!(run.wake(), (1.0, vec![reopen]));
            run.send(opened(1, Side::Output));
            assert_eq!(run.audio.state(), AudioState::Playing);
        }
    }

    #[test]
    fn both_sides_reset_come_back_alone_and_the_input_is_named_first() {
        let mut run = Run::new();
        run.playing();
        run.send(output_error(1, AudioError::Reset));
        run.after(0.5);
        run.send(input_error(1, AudioError::Reset));
        run.reconnecting(CARD_NAME);
        // Each has its own times.
        assert_eq!(run.wake(), (0.5, vec![reopen_output(None)]));
        assert_eq!(run.wake(), (0.5, vec![reopen_input()]));
        // The input is back while the output's try is still on its way.
        run.send(opened(1, Side::Input));
        run.reconnecting(SPEAKERS_NAME);
        run.send(output_error(1, AudioError::Reset));
        assert_eq!(run.wake(), (1.5, vec![reopen_output(None)]));
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
    }

    #[test]
    fn a_device_found_in_use_ends_the_tries() {
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Reset));
        run.wake();
        assert_eq!(run.send(input_error(1, AudioError::InUse)), [Command::Close]);
        assert_eq!(run.audio.state(), AudioState::Held(CARD_NAME.into()));
        assert_eq!(run.audio.wake_at(), None);

        let mut run = Run::new();
        run.playing();
        run.send(output_error(1, AudioError::Reset));
        run.wake();
        assert!(run.send(output_error(1, AudioError::InUse)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Held(SPEAKERS_NAME.into()));
        assert_eq!(run.audio.wake_at(), None);
    }

    /// Fails every try until the tries end; the seconds they took and the last commands.
    fn give_up(run: &mut Run, error: impl Fn(u64, AudioError) -> Event) -> (f64, Vec<Command>) {
        let start = run.now;
        run.send(error(1, AudioError::Reset));
        loop {
            let (_, commands) = run.wake();
            if !matches!(run.audio.state(), AudioState::Reconnecting(_)) {
                return ((run.now - start).as_secs_f64(), commands);
            }
            run.send(error(1, AudioError::Reset));
        }
    }

    #[test]
    fn the_tries_end_after_60_s() {
        let mut run = Run::new();
        run.playing();
        assert_eq!(give_up(&mut run, input_error), (60.0, vec![Command::Close]));
        assert_eq!(run.audio.state(), AudioState::Failed(CARD_NAME.into()));
        assert_eq!(run.send(Event::TryAgain), [request(2, CARD_INPUT)]);

        let mut run = Run::new();
        run.playing();
        assert_eq!(give_up(&mut run, output_error), (60.0, vec![]));
        assert_eq!(run.audio.state(), AudioState::Failed(SPEAKERS_NAME.into()));
        assert_eq!(run.audio.wake_at(), None);

        // A chosen output gives way to the default, which says so.
        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.playing();
        assert_eq!(give_up(&mut run, output_error), (60.0, vec![reopen_output(None)]));
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.fallback(), Some("Headset (G533)".into()));
    }

    #[test]
    fn try_again_while_reconnecting_tries_now_and_only_once() {
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Reset));
        run.send(output_error(1, AudioError::Reset));
        assert_eq!(run.send(Event::TryAgain), [reopen_input(), reopen_output(None)]);
        assert!(run.send(Event::TryAgain).is_empty(), "both are on their way");
        // An output that stopped meanwhile opens again with the input's try.
        run.send(input_error(1, AudioError::Reset));
        run.send(output_error(1, AudioError::InUse));
        run.reconnecting(CARD_NAME);
        assert_eq!(run.send(Event::TryAgain), [reopen_input(), reopen_output(None)]);
    }

    #[test]
    fn a_device_that_leaves_while_reconnecting_is_disconnected() {
        let removed = |id: &str| Event::Monitor(AudioEvent::Removed(id.into()));
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Reset));
        assert!(run.send(removed(MIC_INPUT)).is_empty());
        run.reconnecting(CARD_NAME);
        assert_eq!(run.send(removed(CARD_INPUT)), [Command::Close]);
        assert_eq!(run.audio.state(), AudioState::Disconnected(CARD_NAME.into()));
        assert_eq!(run.audio.wake_at(), None);

        let mut run = Run::new();
        run.settings.audio.output = HEADSET.into();
        run.playing();
        run.send(output_error(1, AudioError::Reset));
        assert_eq!(run.send(removed(HEADSET)), [reopen_output(None)]);
        assert_eq!(run.audio.wake_at(), None);
        assert_eq!(run.audio.fallback(), Some("Headset (G533)".into()));
    }

    #[test]
    fn another_choice_ends_the_tries() {
        let mut run = Run::new();
        run.playing();
        run.send(output_error(1, AudioError::Reset));
        assert_eq!(
            run.pick_output(OutputChoice::Device(HEADSET.into())),
            [reopen_output(Some(HEADSET))]
        );
        assert_eq!(run.audio.wake_at(), None);
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);

        run.send(input_error(1, AudioError::Reset));
        let commands = run.pick_input(AudioChoice::Input(MIC_INPUT.into()));
        assert_eq!(commands, [Command::Close, open_request(2, MIC_INPUT, Some(HEADSET))]);
        assert_eq!(run.audio.wake_at(), None);
        run.send(opened(2, Side::Input));
        run.send(opened(2, Side::Output));
        run.send(input_error(2, AudioError::Reset));
        assert_eq!(run.send(Event::VideoClosed { session: 1 }), [Command::Close]);
        assert_eq!(run.audio.wake_at(), None);
    }

    // The audio service names the default output again as it restarts.
    #[test]
    fn a_default_named_again_is_one_of_the_tries() {
        let mut run = Run::on(true);
        run.playing();
        run.send(output_error(1, AudioError::Reset));
        assert!(run.send(Event::Monitor(AudioEvent::DefaultOutput(None))).is_empty());
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::DefaultOutput(Some(SPEAKERS.into())))),
            [reopen_output(None)]
        );
        run.send(output_error(1, AudioError::Failed("service".into())));
        run.reconnecting(SPEAKERS_NAME);
        assert_eq!(run.wake(), (2.0, vec![reopen_output(None)]));
    }

    fn connected(connected: bool) -> Event {
        Event::Monitor(AudioEvent::Connected(connected))
    }

    fn unavailable(run: &Run) {
        assert_eq!(run.audio.state(), AudioState::Unavailable);
        assert_eq!(run.audio.tag(), Some(StateTag::Unavailable));
        assert_eq!(top(run), (Some(Label::Notice(Notice::Unavailable)), None));
    }

    impl Run {
        /// PipeWire goes, as the monitor and the session's sides say it.
        fn lose_pipewire(&mut self) -> Vec<Command> {
            let commands = self.send(connected(false));
            for id in [MIC_INPUT, CARD_INPUT, SPEAKERS, HEADSET] {
                assert!(self.send(Event::Monitor(AudioEvent::Removed(id.into()))).is_empty());
            }
            assert!(self.send(Event::Monitor(AudioEvent::DefaultOutput(None))).is_empty());
            for error in [input_error, output_error] {
                assert!(self.send(error(1, AudioError::Failed("lost".into()))).is_empty());
            }
            commands
        }

        fn add_card_input(&mut self) -> Vec<Command> {
            self.send(Event::Monitor(AudioEvent::Added(endpoint(
                CARD_INPUT,
                CARD_NAME,
                Flow::Input,
                Some(CARD_LINK),
            ))))
        }
    }

    // Reliability FR-016.
    #[test]
    fn without_pipewire_at_start_the_sound_opens_once_it_answers() {
        let mut run = Run::on(false);
        assert!(run.send(connected(false)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off, "no video device open");
        let video = Event::VideoOpened {
            session: 1,
            device: card(),
        };
        assert!(run.send(video).is_empty());
        unavailable(&run);
        assert!(run.send(Event::TryAgain).is_empty());
        assert!(run.send(connected(true)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert_eq!(run.send(listed()), [request(1, CARD_INPUT)]);
        run.send(opened(1, Side::Input));
        run.send(opened(1, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
    }

    #[test]
    fn a_restarted_pipewire_brings_the_sound_back_on_the_same_devices() {
        let mut run = Run::on(false);
        run.settings.audio.output = HEADSET.into();
        run.playing();
        assert_eq!(run.lose_pipewire(), [Command::Close]);
        unavailable(&run);
        assert_eq!(run.audio.wake_at(), None);
        assert_eq!(
            run.audio.value(&run.settings),
            Some(Label::Auto(Some(CARD_NAME.into())))
        );

        assert!(run.send(connected(true)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Disconnected(CARD_NAME.into()));
        // The input may be reported before the chosen output, which then takes the sound back.
        assert_eq!(run.add_card_input(), [request(2, CARD_INPUT)]);
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::Added(headset()))),
            [reopen_output(Some(HEADSET))]
        );
        run.send(opened(2, Side::Input));
        run.send(opened(2, Side::Output));
        assert_eq!(run.audio.state(), AudioState::Playing);
        assert_eq!(run.audio.fallback(), None);
    }

    #[test]
    fn an_input_that_had_failed_opens_with_the_new_pipewire() {
        let mut run = Run::on(false);
        run.playing();
        run.send(input_error(1, AudioError::Failed("stream".into())));
        assert_eq!(run.audio.state(), AudioState::Failed(CARD_NAME.into()));
        assert!(run.lose_pipewire().is_empty());
        unavailable(&run);
        run.send(connected(true));
        assert_eq!(run.add_card_input(), [request(2, CARD_INPUT)]);
    }

    #[test]
    fn what_changes_without_pipewire_counts_once_it_is_back() {
        // Another input picked.
        let mut run = Run::on(false);
        run.playing();
        run.lose_pipewire();
        assert!(run.pick_input(AudioChoice::Input(MIC_INPUT.into())).is_empty());
        unavailable(&run);
        run.send(connected(true));
        assert!(matches!(run.audio.state(), AudioState::Disconnected(_)));
        assert!(run.add_card_input().is_empty(), "not the chosen one");
        let mic = endpoint(MIC_INPUT, "Microphone (Realtek(R) Audio)", Flow::Input, None);
        assert_eq!(
            run.send(Event::Monitor(AudioEvent::Added(mic))),
            [request(2, MIC_INPUT)]
        );

        // The video closed: nothing to say, nothing opens.
        let mut run = Run::on(false);
        run.playing();
        run.lose_pipewire();
        assert!(run.send(Event::VideoClosed { session: 1 }).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off);
        run.send(connected(true));
        assert!(run.add_card_input().is_empty());

        // No audio chosen: said while it lasts, silent after.
        let mut run = Run::on(false);
        run.playing();
        run.pick_input(AudioChoice::None);
        run.lose_pipewire();
        unavailable(&run);
        run.send(connected(true));
        assert!(run.add_card_input().is_empty());
        assert_eq!(run.audio.state(), AudioState::Off);
    }

    // Compatibility FR-026.
    #[test]
    fn a_pipewire_without_sound_is_said_until_an_endpoint_comes() {
        let no_sound = |no_sound| Event::Monitor(AudioEvent::NoSound(no_sound));
        let mut run = Run::on(false);
        run.send(Event::Monitor(AudioEvent::Listed {
            inputs: Vec::new(),
            outputs: Vec::new(),
            default_output: None,
        }));
        assert!(run.send(no_sound(true)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Off, "no video device open");
        let video = Event::VideoOpened {
            session: 1,
            device: card(),
        };
        assert!(run.send(video).is_empty());
        let required = |run: &Run| {
            assert_eq!(run.audio.state(), AudioState::NoSound);
            assert_eq!(run.audio.tag(), Some(StateTag::Unavailable));
            assert_eq!(top(run), (Some(Label::Notice(Notice::NoSound)), None));
        };
        required(&run);
        assert!(run.send(Event::TryAgain).is_empty());

        // Without a connection the preview waits for it; System and the apps need it all the same.
        run.send(connected(false));
        run.send(no_sound(false));
        unavailable(&run);
        assert!(run.audio.no_sound());
        run.send(connected(true));
        run.send(no_sound(true));
        required(&run);

        // The sound comes: the input opens as any that was missing.
        assert_eq!(run.add_card_input(), [request(1, CARD_INPUT)]);
        assert!(run.send(no_sound(false)).is_empty());
        assert_eq!(run.audio.state(), AudioState::Opening);
        assert!(!run.audio.no_sound());
    }

    #[test]
    fn a_new_mode_of_the_video_keeps_the_tries() {
        let mut run = Run::new();
        run.playing();
        run.send(input_error(1, AudioError::Reset));
        let commands = run.send(Event::VideoOpened {
            session: 2,
            device: card(),
        });
        assert!(commands.is_empty());
        assert_eq!(run.wake(), (1.0, vec![reopen_input()]));
    }
}
