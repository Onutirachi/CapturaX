//! The preview audio's decisions (preview audio FR-005 to FR-022): the [`controller`] decides
//! which audio session is open and what the Audio select shows; around it, the menu last shown
//! (whose rows the picks index), the volume and its wheel, the 3 s microphone access check while
//! the input is Blocked, the `--stats` lines' clock, and the wake of a session the executor queued
//! behind older ones closing.
//!
//! The microphone access and the video device's audio link a decision reads come with each event
//! (the executor reads them as the event is handled, [`Input`]). The audio inputs hear the monitor
//! and the preview's session as notes; a session to open is first queued by the executor and
//! opens on the answer, after the inputs heard of it and gave up an input it takes exclusive
//! (research R8). The event sounds hear how the output is as notes ([`OutputState`]) and read the
//! output they play on and its format from the published facts.

pub mod controller;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ::audio::choice::{AudioChoice, OutputChoice};
use ::audio::resample;
use capture::Device;
use platform::{Access, audio::AudioEvent, audio::Endpoint, audio::SessionEvent, audio::SessionRequest, audio::Side};
use settings::Settings;

pub use controller::{
    Action, AudioController, ExclusiveRow, Item, Label, Notice, Pick, StateTag, VideoDevice, icon_name,
};

use crate::core::{Apply, Ctx, Facts, Logic, Note, Os, Out, Wheel};
use crate::features::preview::logic::PreviewState;
use crate::stats::AudioSide;

/// How often microphone access is read while the input is Blocked (data-model.md "Audio state").
pub const ACCESS_EVERY: Duration = Duration::from_secs(3);
/// How often the `[audio]` line prints with `--stats` while a session is open (contracts/stats.md).
pub const STATS_EVERY: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The app started with sound (not `--no-audio`, not the test video), after the device
    /// monitor (plan "Startup and quit"): the audio monitor starts.
    Started,
    Monitor(AudioEvent),
    /// An event of the preview's platform session.
    Session(SessionEvent),
    /// The preview opened a video session on `device` (preview states Opening, Playing, No signal
    /// follow).
    VideoOpened {
        session: u64,
        device: Device,
    },
    /// The preview let its video session go, and its sound with it (FR-018).
    VideoClosed {
        session: u64,
    },
    /// The preview handled an event: while no video session is open, the Audio select shows the
    /// audio choices of the device showing the preview would open (preview extras FR-010a,
    /// [`Input::chosen`]).
    VideoChosen,
    /// A row of the Audio menu, by index (FR-008, FR-009).
    Picked(i32),
    /// An endpoint's Exclusive box in the settings panel (FR-014).
    Exclusive {
        id: String,
        on: bool,
    },
    /// The volume button's level (0–100) and mute (FR-011).
    Volume {
        level: u8,
        muted: bool,
    },
    /// The wheel over the volume button, in logical pixels (FR-011).
    Wheel(f32),
    /// The video area's state message was shown: the audio state hides behind a video state
    /// (FR-018).
    StateShown,
    /// The menus are shown again even if unchanged: a toolbar pick, a language change.
    MenusReset,
    /// The video thread started: the `[audio]` line's `t` counts from now, as the `[loop]` line's.
    VideoStarted,
    /// A session of the audio inputs or of the event sounds reported `Closed`: a queued session
    /// may open.
    Released,
    /// The executor's answer: when the session it queued opens even if the older ones have not
    /// closed; None: nothing is queued. A session asked to open is always queued first, and tried
    /// on this answer.
    Queued(Option<Instant>),
    /// The executor's answer: the session opened (queued or not).
    Opened,
    Tick,
    /// The app quits: every session closes, at most [`crate::services::audio::CLOSE_WAIT`].
    Exiting,
}

/// An event with what the system said as it was handled: the microphone access, and the video
/// device's audio link when [`PreviewAudio::wants_link`] asked for it; for
/// [`Event::VideoChosen`], the device the preview would open, from its facts.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub event: Event,
    pub microphone: Access,
    pub link: Option<String>,
    pub chosen: Option<Device>,
}

/// The Audio select's menu and value, and the settings panel's Audio category, as last shown;
/// the picks index the menu's rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Menus {
    pub menu: Vec<Item>,
    pub value: Option<Label>,
    /// The state's tag before the value.
    pub tag: Option<StateTag>,
    /// The settings panel's Audio category: the inputs and the outputs.
    pub endpoints: (Vec<ExclusiveRow>, Vec<ExclusiveRow>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Starts the audio monitor; its events come back as [`Event::Monitor`].
    StartMonitor,
    /// Queues the preview's session at `gain`; a session still open closes first. Answered by
    /// [`Event::Queued`]; it opens on [`Command::OpenQueued`].
    Open { request: SessionRequest, gain: f32 },
    /// Reopens the open (or queued) session's input on this endpoint (the bridge restarts empty).
    ReopenInput { input: String, exclusive: bool },
    /// Reopens the open (or queued) session's output (None: the system default).
    ReopenOutput { output: Option<String>, exclusive: bool },
    /// Closes the open session and drops a queued one.
    Close,
    /// The open bridge's gain, at once and without a reopen.
    SetGain(f32),
    /// Opens the queued session if nothing holds it back any more, or its wait is over.
    OpenQueued,
    /// Preview session `number` reported `Closed`: it holds no new session back.
    SessionClosed(u64),
    /// The Audio select and the settings panel's Audio category.
    Show(Menus),
    /// The wheel moved the volume: the button shows the level, unmuted.
    ShowVolume(u8),
    /// The volume button's icon (`volume-icon`).
    ShowIcon(&'static str),
    /// The system's microphone privacy page.
    OpenPrivacy,
    /// A `--stats` line, printed as it is.
    Stats(String),
    /// The `[audio]` line at `t` seconds, with what the open session's bridge did in the last one.
    AudioLine { t: u64 },
    /// Every session asked to close, the quit waits at most `CLOSE_WAIT`, the monitor stops.
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// The video device's input choice (`[devices."<id>"] audio`), and the picked input's name.
    Input {
        device: String,
        name: String,
        choice: AudioChoice,
        endpoint: Option<(String, String)>,
    },
    /// The output for the app (`[audio] output`), and the picked output's name.
    Output {
        choice: OutputChoice,
        endpoint: Option<(String, String)>,
    },
    /// An endpoint's exclusive box (`[audio_devices."<id>"] exclusive`, FR-014).
    Exclusive { id: String, name: String, on: bool },
    /// The preview's volume and mute (FR-012).
    Volume { level: u8, muted: bool },
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        let endpoint = match self {
            Self::Input {
                device, name, choice, ..
            } => {
                settings.touch_device(device, name).audio = choice.to_string();
                self.endpoint()
            }
            Self::Output { choice, .. } => {
                settings.audio.output = choice.to_string();
                self.endpoint()
            }
            Self::Exclusive { id, name, on } => {
                settings.touch_audio_device(id, name).exclusive = *on;
                None
            }
            Self::Volume { level, muted } => {
                settings.audio.volume = *level;
                settings.audio.muted = *muted;
                None
            }
        };
        if let Some((id, name)) = endpoint {
            settings.touch_audio_device(id, name);
        }
    }
}

impl Edit {
    /// The picked endpoint whose name is kept with the choice.
    fn endpoint(&self) -> Option<&(String, String)> {
        match self {
            Self::Input { endpoint, .. } | Self::Output { endpoint, .. } => endpoint.as_ref(),
            Self::Exclusive { .. } | Self::Volume { .. } => None,
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// What the preview audio tells other code, rebuilt after each event it handles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Published {
    inputs: Vec<Endpoint>,
    preview_input: Option<String>,
    sound_output: Option<String>,
    output: Option<resample::Format>,
    no_sound: bool,
}

impl Published {
    /// Linux: there is no PipeWire, or it has no input and no output: nothing here has sound
    /// (compatibility FR-026).
    pub fn no_sound(&self) -> bool {
        self.no_sound
    }

    /// Every audio input of the computer, in the system's order (the Record and Stream panels'
    /// **+ Add**, recording FR-017).
    pub fn inputs(&self) -> &[Endpoint] {
        &self.inputs
    }

    /// The input the preview plays with its device, when present: the live's first audio source
    /// (direct link US1 #1).
    pub fn preview_input(&self) -> Option<&str> {
        self.preview_input.as_deref()
    }

    /// The output the event sounds play on when the preview plays none (screenshot research R10):
    /// the preview's, with the missing-output rule (None: the system default).
    pub fn sound_output(&self) -> Option<&str> {
        self.sound_output.as_deref()
    }

    /// The format the open session's output opened in; None while it has not (the event sounds
    /// do not play on it then).
    pub fn output(&self) -> Option<resample::Format> {
        self.output
    }

    /// A PipeWire without sound, for the panels' tests.
    #[cfg(test)]
    pub fn without_sound() -> Self {
        Self {
            no_sound: true,
            ..Self::default()
        }
    }

    /// What the event sounds read, for their tests.
    #[cfg(test)]
    pub fn for_sounds(sound_output: Option<&str>, output: Option<resample::Format>) -> Self {
        Self {
            sound_output: sound_output.map(str::to_owned),
            output,
            ..Self::default()
        }
    }
}

/// How the preview session's output side is, told to the event sounds (`Note::PreviewOutput`):
/// they play on it once it is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputState {
    /// No preview session, or its output side failed and nothing reopens it.
    Closed,
    /// The session or its output side is opening (open, queued or reopening).
    Opening,
    /// The output side opened: its `fill` runs.
    Open,
}

/// The open session's sides, for the `[audio-source]` line: the endpoints asked for (None: the
/// system default output), and each side as its last `Opened` said.
#[derive(Debug, Clone, Default)]
struct Sides {
    input_id: String,
    output_id: Option<String>,
    input: Option<AudioSide>,
    output: Option<AudioSide>,
}

/// The `--stats` lines' clock (contracts/stats.md).
#[derive(Debug, Clone, Copy)]
struct StatsClock {
    /// Where `t` counts from: the video thread's start.
    origin: Instant,
    /// When the next `[audio]` line is due; None while no session is open.
    next: Option<Instant>,
}

/// One `handle`'s work: what it returns, and the settings as its edits leave them.
struct Step {
    out: Outs,
    settings: Settings,
    now: Instant,
}

impl Step {
    fn act(&mut self, command: Command) {
        self.out.push(Out::Do(command));
    }

    fn save(&mut self, edit: Edit) {
        edit.apply(&mut self.settings);
        self.out.push(Out::Save(edit));
    }

    fn tell(&mut self, note: Note) {
        self.out.push(Out::Tell(note));
    }
}

#[derive(Debug)]
pub struct PreviewAudio {
    /// False with `--no-audio` or the test video: only the volume button works.
    enabled: bool,
    controller: AudioController,
    /// The menus last shown; None shows them again.
    shown: Option<Menus>,
    wheel: Wheel,
    /// When microphone access is read next while the input is Blocked.
    access_at: Instant,
    /// Some with `--stats`.
    stats: Option<StatsClock>,
    sides: Option<Sides>,
    /// When the queued session opens anyway; None: nothing queued.
    queued: Option<Instant>,
    /// The number of the session last asked to open, until it is asked to close.
    asked: Option<u64>,
    published: Arc<Published>,
}

impl PreviewAudio {
    /// `enabled`: the app plays sound (not `--no-audio`, not the test video); `stats`: print the
    /// `--stats` lines; `os`: an output on the default reopens when the default changes (Windows).
    pub fn new(enabled: bool, stats: bool, os: Os, now: Instant) -> Self {
        Self {
            enabled,
            controller: AudioController::new(os == Os::Windows),
            shown: None,
            wheel: Wheel::default(),
            access_at: now,
            stats: stats.then_some(StatsClock {
                origin: now,
                next: None,
            }),
            sides: None,
            queued: None,
            asked: None,
            published: Arc::default(),
        }
    }

    /// The device whose audio link `event` needs, read by the executor as it is handled: a video
    /// session's device, and the `chosen` device only when it changes.
    pub fn wants_link<'a>(&self, event: &'a Event, chosen: Option<&'a Device>) -> Option<&'a str> {
        if !self.enabled {
            return None;
        }
        match event {
            Event::VideoOpened { device, .. } => Some(&device.id),
            Event::VideoChosen => chosen
                .map(|device| device.id.as_str())
                .filter(|id| self.chosen() != Some(id)),
            _ => None,
        }
    }

    fn chosen(&self) -> Option<&str> {
        self.controller.chosen().map(|d| d.id.as_str())
    }

    /// Hands an event to the controller and carries out its commands; a state change is logged
    /// with the event that caused it.
    fn run(&mut self, event: controller::Event, step: &mut Step) {
        let reason = event.reason();
        let before = self.controller.state();
        let commands = self.controller.handle(event, &step.settings, step.now);
        let after = self.controller.state();
        if after != before {
            log::info!("audio state {before:?} -> {after:?} ({reason})");
        }
        for command in commands {
            self.command(command, step);
        }
    }

    fn command(&mut self, command: controller::Command, step: &mut Step) {
        match command {
            controller::Command::Open(request) => {
                self.sides = Some(Sides {
                    input_id: request.input.clone().unwrap_or_default(),
                    output_id: request.output.clone(),
                    ..Sides::default()
                });
                self.stop_stats();
                let audio = &step.settings.audio;
                let gain = ::audio::volume::gain(audio.volume, audio.muted);
                // The inputs hear the old session close and the new one ask before the executor
                // tries to open it (on its `Queued`): an input they hold exclusive is given up and
                // waited for as an older session (research R8). The event sounds close their own
                // session the same way: the preview takes their sounds.
                step.tell(Note::PreviewOutput(OutputState::Opening));
                step.tell(Note::PreviewAudioClosing(self.asked.take()));
                step.tell(Note::PreviewInputAsked {
                    input: request.input.clone(),
                    exclusive: request.input_exclusive,
                });
                self.asked = Some(request.number);
                self.queued = None;
                step.act(Command::Open { request, gain });
            }
            controller::Command::ReopenInput { input, exclusive } => {
                if let Some(sides) = &mut self.sides {
                    sides.input_id.clone_from(&input);
                }
                step.tell(Note::PreviewInputAsked {
                    input: Some(input.clone()),
                    exclusive,
                });
                step.act(Command::ReopenInput { input, exclusive });
            }
            controller::Command::ReopenOutput { output, exclusive } => {
                if let Some(sides) = &mut self.sides {
                    sides.output_id.clone_from(&output);
                }
                step.tell(Note::PreviewOutput(OutputState::Opening));
                step.act(Command::ReopenOutput { output, exclusive });
            }
            controller::Command::Close => {
                self.sides = None;
                self.stop_stats();
                step.tell(Note::PreviewAudioClosing(self.asked.take()));
                step.act(Command::Close);
                step.tell(Note::PreviewOutput(OutputState::Closed));
            }
            controller::Command::SetGain(gain) => step.act(Command::SetGain(gain)),
        }
    }

    /// No `[audio]` line until a session opens.
    fn stop_stats(&mut self) {
        if let Some(clock) = &mut self.stats {
            clock.next = None;
        }
    }

    /// An event of the preview's session: what the inputs and the event sounds hear of it, the
    /// `[audio-source]` line, then the controller. Events of an older session are the
    /// controller's to drop; only the current one's sides are heard.
    fn session(&mut self, event: SessionEvent, step: &mut Step) {
        let open = self.controller.session();
        let current = |number: &u64| open == Some(*number);
        match &event {
            SessionEvent::Closed { number } => {
                step.act(Command::SessionClosed(*number));
                step.tell(Note::PreviewAudioClosed(*number));
            }
            SessionEvent::Opened { number, side, .. } if current(number) => {
                log::info!("audio: {event:?}");
                match side {
                    Side::Input => {
                        if let Some(sides) = &self.sides {
                            step.tell(Note::PreviewInputLive(sides.input_id.clone()));
                        }
                    }
                    // The event sounds read its format from the facts, published with it.
                    Side::Output => step.tell(Note::PreviewOutput(OutputState::Open)),
                }
                self.side_opened(&event, step);
            }
            SessionEvent::Opened { .. } => log::info!("audio: {event:?}"),
            SessionEvent::Error { number, side, .. } if current(number) => match side {
                Side::Input => step.tell(Note::PreviewInputLost),
                // The event sounds go elsewhere unless a reopen follows.
                Side::Output => step.tell(Note::PreviewOutput(OutputState::Closed)),
            },
            SessionEvent::Error { .. } => {}
        }
        self.run(controller::Event::Session(event), step);
    }

    /// A side of the open session opened: kept for the `[audio-source]` line, printed with
    /// `--stats` once both sides have opened (again at each reopen).
    fn side_opened(&mut self, event: &SessionEvent, step: &mut Step) {
        let SessionEvent::Opened {
            number,
            side,
            mode,
            format,
            period_ms,
            reported_latency_ms,
        } = event
        else {
            return;
        };
        let Some(sides) = self.sides.as_mut() else {
            return;
        };
        let id = match side {
            Side::Input => Some(sides.input_id.as_str()),
            Side::Output => sides.output_id.as_deref(),
        };
        let name = self
            .controller
            .endpoint_name(id)
            .or(id)
            .unwrap_or("system default")
            .to_owned();
        let opened = Some(AudioSide {
            name,
            mode: *mode,
            format: *format,
            period_ms: *period_ms,
            latency_ms: *reported_latency_ms,
        });
        match side {
            Side::Input => sides.input = opened,
            Side::Output => sides.output = opened,
        }
        if self.stats.is_some()
            && let (Some(input), Some(output)) = (&sides.input, &sides.output)
        {
            step.act(Command::Stats(crate::stats::audio_source(*number, input, output)));
        }
    }

    /// A row of the Audio menu: an input choice is saved for the video device, the output for the
    /// app, and the controller hears the pick with the settings as the save leaves them (research
    /// R8 case 5).
    fn picked(&mut self, index: i32, step: &mut Step) {
        let pick = self
            .shown
            .as_ref()
            .and_then(|menus| menus.menu.get(usize::try_from(index).ok()?)?.pick.clone());
        match pick {
            Some(Pick::Input(choice)) => {
                let Some(video) = self.controller.video().cloned() else {
                    log::warn!("audio menu: input {choice} picked without a video device");
                    return;
                };
                log::info!("audio input {choice} chosen for {}", video.id);
                let endpoint = match &choice {
                    AudioChoice::Input(id) => self.known(id),
                    AudioChoice::Auto | AudioChoice::None => None,
                };
                step.save(Edit::Input {
                    device: video.id,
                    name: video.base_name,
                    choice: choice.clone(),
                    endpoint,
                });
                self.run(controller::Event::Input(choice), step);
            }
            Some(Pick::Output(choice)) => {
                log::info!("audio output {choice} chosen");
                let endpoint = match &choice {
                    OutputChoice::Device(id) => self.known(id),
                    OutputChoice::Default => None,
                };
                step.save(Edit::Output {
                    choice: choice.clone(),
                    endpoint,
                });
                self.run(controller::Event::Output(choice), step);
            }
            Some(Pick::Action(Action::TryAgain)) => self.run(controller::Event::TryAgain, step),
            Some(Pick::Action(Action::OpenPrivacy)) => step.act(Command::OpenPrivacy),
            None => log::warn!("audio menu: row {index} picks nothing"),
        }
    }

    /// An endpoint seen in this run, with its name.
    fn known(&self, id: &str) -> Option<(String, String)> {
        self.controller
            .known_name(id)
            .map(|name| (id.to_string(), name.to_string()))
    }

    /// The volume is kept (FR-012), its icon shown, and the open bridge's gain set at once,
    /// without reopening anything (FR-011).
    fn volume(&mut self, level: u8, muted: bool, step: &mut Step) {
        step.save(Edit::Volume { level, muted });
        step.act(Command::ShowIcon(icon_name(level, muted)));
        if self.enabled {
            self.run(controller::Event::Volume { level, muted }, step);
        }
    }

    /// The waits: microphone access while Blocked, the tries of a side cut off, the `[audio]` line,
    /// the queued session's wait.
    fn tick(&mut self, now: Instant, step: &mut Step) {
        if self.controller.watches_access() && now >= self.access_at {
            self.access_at = now + ACCESS_EVERY;
            self.run(controller::Event::AccessCheck, step);
        }
        if self.controller.wake_at().is_some_and(|at| now >= at) {
            self.run(controller::Event::TriesDue, step);
        }
        if let Some(clock) = &mut self.stats
            && clock.next.is_some_and(|next| now >= next)
        {
            clock.next = Some(now + STATS_EVERY);
            let t = now.saturating_duration_since(clock.origin).as_secs();
            step.act(Command::AudioLine { t });
        }
    }

    /// What the Audio select and the settings panel's Audio category show now. A video state
    /// shows in the video area: the audio says nothing of it (FR-018), also when its input left a
    /// moment before the video did.
    fn menus(&self, settings: &Settings, preview: PreviewState) -> Menus {
        let mut menu = self.controller.menu(settings);
        let mut tag = self.controller.tag();
        if !matches!(
            preview,
            PreviewState::Opening(_) | PreviewState::Playing | PreviewState::NoSignal(_)
        ) {
            menu.retain(|i| !matches!(i.text, Label::Notice(_) | Label::Action(_)));
            tag = None;
        }
        Menus {
            menu,
            value: self.controller.value(settings),
            tag,
            endpoints: self.controller.exclusive_rows(settings),
        }
    }

    /// What other code reads of the preview audio, with the settings as this event leaves them.
    fn published(&self, settings: &Settings) -> Published {
        if !self.enabled {
            return Published::default();
        }
        Published {
            inputs: self.controller.inputs().to_vec(),
            preview_input: self.controller.preview_input(settings),
            sound_output: self.controller.sound_output(settings),
            output: self.output(),
            no_sound: self.controller.no_sound(),
        }
    }

    /// The format the open session's output opened in, as its last `Opened` said.
    fn output(&self) -> Option<resample::Format> {
        let side = self.sides.as_ref()?.output.as_ref()?;
        Some(side.format.into())
    }
}

impl Logic for PreviewAudio {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Outs {
        let Input {
            event,
            microphone,
            link,
            chosen,
        } = input;
        let mut step = Step {
            out: Vec::new(),
            settings: ctx.settings.clone(),
            now: ctx.now,
        };
        if !self.enabled {
            match event {
                Event::Volume { level, muted } => self.volume(level, muted, &mut step),
                Event::Wheel(delta) => self.wheel(delta, &mut step),
                _ => {}
            }
            return step.out;
        }
        self.controller.set_access(microphone);
        match event {
            // These change nothing shown or published.
            Event::Started => {
                step.act(Command::StartMonitor);
                return step.out;
            }
            Event::VideoStarted => {
                if let Some(clock) = &mut self.stats {
                    clock.origin = ctx.now;
                }
                return step.out;
            }
            // A session just queued is tried at once: the inputs heard of it before this answer.
            Event::Queued(at) => {
                self.queued = at;
                if at.is_some() {
                    step.act(Command::OpenQueued);
                }
                return step.out;
            }
            Event::Opened => {
                if let Some(clock) = &mut self.stats {
                    clock.next = Some(ctx.now + STATS_EVERY);
                }
                return step.out;
            }
            Event::Exiting => {
                step.act(Command::Quit);
                return step.out;
            }
            Event::Monitor(event) => {
                step.tell(Note::AudioMonitor(event.clone()));
                self.run(controller::Event::Monitor(event), &mut step);
            }
            Event::Session(event) => self.session(event, &mut step),
            Event::VideoOpened { session, device } => {
                log::info!("video device {} audio link {link:?}", device.id);
                let device = video_device(&device, link);
                self.run(controller::Event::VideoOpened { session, device }, &mut step);
            }
            Event::VideoClosed { session } => self.run(controller::Event::VideoClosed { session }, &mut step),
            Event::VideoChosen => {
                if self.chosen() != chosen.as_ref().map(|d| d.id.as_str()) {
                    let device = chosen.map(|device| video_device(&device, link));
                    self.run(controller::Event::VideoChosen(device), &mut step);
                }
            }
            // A select marks the row picked itself, a box does not flip itself: the menus and the
            // boxes are shown again from the choices.
            Event::Picked(index) => {
                self.picked(index, &mut step);
                self.shown = None;
            }
            Event::Exclusive { id, on } => {
                log::info!("audio endpoint {id} exclusive {on}");
                let name = self.controller.known_name(&id).unwrap_or(&id).to_string();
                step.save(Edit::Exclusive {
                    id: id.clone(),
                    name,
                    on,
                });
                self.run(controller::Event::Exclusive(id), &mut step);
                self.shown = None;
            }
            Event::Volume { level, muted } => self.volume(level, muted, &mut step),
            Event::Wheel(delta) => self.wheel(delta, &mut step),
            Event::StateShown | Event::Released => {}
            Event::MenusReset => self.shown = None,
            Event::Tick => self.tick(ctx.now, &mut step),
        }
        // A session queued behind older ones opens as soon as none holds it back.
        if self.queued.is_some() {
            step.act(Command::OpenQueued);
        }
        let menus = self.menus(&step.settings, ctx.facts.preview.state());
        if self.shown.as_ref() != Some(&menus) {
            step.act(Command::Show(menus.clone()));
            self.shown = Some(menus);
        }
        let published = self.published(&step.settings);
        if *self.published != published {
            self.published = Arc::new(published);
            step.out.push(Out::Tell(Note::PreviewAudioChanged));
        }
        step.out
    }

    fn next_wake(&self) -> Option<Instant> {
        let access = self.controller.watches_access().then_some(self.access_at);
        let stats = self.stats.and_then(|clock| clock.next);
        [access, stats, self.queued, self.controller.wake_at()]
            .into_iter()
            .flatten()
            .min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.preview_audio = Arc::clone(&self.published);
    }
}

impl PreviewAudio {
    /// The level moves and the sound plays again, as with the slider (FR-011).
    fn wheel(&mut self, delta: f32, step: &mut Step) {
        let notches = self.wheel.notches(delta);
        if notches == 0 {
            return;
        }
        let moved = ::audio::volume::wheel(step.settings.audio.volume, notches);
        step.act(Command::ShowVolume(moved));
        self.volume(moved, false, step);
    }
}

/// The controller's view of a video device: its id, its system name and its audio link.
fn video_device(device: &Device, link: Option<String>) -> VideoDevice {
    VideoDevice {
        id: device.id.clone(),
        base_name: device.base_name.clone(),
        link,
    }
}

#[cfg(test)]
mod tests;
