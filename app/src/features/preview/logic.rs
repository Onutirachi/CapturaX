//! The preview's decisions (device preview FR-005 to FR-027, preview extras FR-006 to FR-011): the
//! [`machine`] decides what the video area shows and which device is open; around it, the device
//! monitor's re-reads one at a time, the 1 s wake that notices a sleep and runs the 3 s re-read and
//! the camera access check (research R1, FR-014, FR-021), the toolbar's menus last shown (whose rows
//! the picks index), and the session the preview holds in the source hub.
//!
//! The camera access a decision reads comes with each event (the executor reads it as the event is
//! handled, [`Input`]). What the others do when the preview opens or closes a session (the video
//! thread's feed, the sound, the bubbles) is told as notes; the state message the video area shows,
//! which **View in preview** overrides, is the view's.

pub mod machine;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use capture::mode::ModeChoice;
use capture::session::SessionEvent;
use capture::{Access, ColorChoice, Device, Mode, MonitorEvent, Range, RangeChoice, StandardChoice};
use platform::BlockedCamera;
use settings::Settings;

pub use machine::{
    Item, Label, Lock, Machine, NoticeKind, Pick, PreviewButton, PreviewIcon, PreviewState, color_choice, color_range,
    color_standard, device_item, mode_choice, mode_items, mode_to_open, preview_button,
};

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::notices::logic::EventNotice;
use crate::render::Feed;
use crate::services::sources::Seen;

/// How often the preview's wake comes: a wake from sleep is noticed, and the waits below are read.
pub const TICK: Duration = Duration::from_secs(1);
/// How long after a wake a device that does not open is tried again (device preview FR-014).
pub const WAKE_TRIES: Duration = Duration::from_secs(30);
/// How often the device list is read again while the preview waits for a device (research R1),
/// and camera access while a listed device is blocked (FR-021).
pub const RELIST_EVERY: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The app started (not with the test video): the device monitor starts, and a preview hidden
    /// by the user shows its state at once (preview extras FR-011).
    Started,
    /// The device monitor could not start: the video area shows the shell's No source.
    MonitorFailed,
    Monitor(MonitorEvent),
    /// The device list read again ([`Command::Relist`]); `timer` for the 3 s re-read.
    Relisted {
        devices: Vec<Device>,
        timer: bool,
    },
    /// The hub gave the preview's session `session` as its session `number`; `joined`: it was
    /// open already (kept by the recording or the live), with what it reported so far.
    Acquired {
        session: u64,
        number: u64,
        joined: Option<Seen>,
    },
    /// An event of the preview's session, under the preview's own number.
    Session {
        session: u64,
        event: SessionEvent,
    },
    /// A row of the device menu, by index.
    DevicePicked(i32),
    /// A row of the mode menu, by index.
    ModePicked(i32),
    /// The toolbar's color range: 0 Auto, 1 Full, 2 Limited.
    RangePicked(i32),
    /// The toolbar's color standard: 0 Auto, 1 BT.601, 2 BT.709.
    StandardPicked(i32),
    /// The state message's **Try again** (FR-019).
    TryAgain,
    /// A try of this lost device starts: the preview opens it while it reconnects to it, before the
    /// device source's turn (reliability FR-007).
    TryDevice(String),
    /// The time the preview waits for this lost device is over (reliability FR-002).
    GaveUp(String),
    /// This lost device plays again for the recording or the live, without the preview.
    DeviceBack(String),
    /// The preview button (preview extras FR-006): hides the preview, or shows it while hidden.
    Toggled,
    /// **Open** on a "connected" notice (FR-027).
    NoticeOpen(String),
    /// The window went to the tray: the device closes.
    WindowHidden,
    /// The window came back from the tray.
    WindowShown,
    /// The device the recording holds, `None` when none: its Mode and Color range lock
    /// (recording FR-024).
    Recorded(Option<String>),
    /// The device the live holds, `None` when none (direct link FR-008).
    Streamed(Option<String>),
    /// The interface language changed: the menus are shown again from the new catalog.
    LanguageChanged,
    Tick,
    /// The app quits: the session closes and the monitor stops.
    Exiting,
}

/// An event with what is read as it is handled: the camera access, the devices this user may not open
/// (Linux; empty on Windows) and how long the PC has slept since the app started
/// (`platform::suspended`).
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub event: Event,
    pub camera: Access,
    pub refused: Vec<BlockedCamera>,
    pub suspended: Duration,
}

/// The toolbar's device and mode menus, whose rows the picks index.
pub type Menus = (Vec<Item>, Vec<Item>);

/// The toolbar's state besides its menus.
#[derive(Debug, Clone, PartialEq)]
pub struct Toolbar {
    /// The mode menu can be used.
    pub modes_reachable: bool,
    /// The color range belongs to a device: the open one, or while hidden the one showing opens.
    pub device_open: bool,
    /// The name of the toolbar's device when it is not listed; empty otherwise.
    pub device_missing: String,
    /// Who locks the Mode and Color range (recording FR-024, direct link FR-008).
    pub lock: Option<Lock>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    StartMonitor,
    /// Access came back to a device the monitor does not list: a new one lists the devices again.
    RestartMonitor,
    StopMonitor,
    /// Reads the device list again off the main thread, answered as [`Event::Relisted`].
    Relist {
        timer: bool,
    },
    /// The monitor listed `device`: a session the recording or the live keeps for it opens again,
    /// before the preview sees it (research R8 case 2).
    Added(Device),
    /// Takes the preview's session from the hub (a previous one let go first), answered as
    /// [`Event::Acquired`].
    Open {
        device: Device,
        mode: Mode,
        color: ColorChoice,
        session: u64,
    },
    /// Lets the preview's session go.
    Close,
    /// Applies a color range or standard choice to the open session (no restart, FR-010).
    SetColor(ColorChoice),
    /// The toolbar's color choices and the range in use.
    ShowColor {
        choice: ColorChoice,
        in_use: Option<Range>,
    },
    /// The dock's preview button.
    ShowButton(PreviewButton),
    ShowToolbar(Toolbar),
    ShowMenus(Menus),
    /// The `[source]` line, printed with `--stats` (contracts/stats.md).
    Stats(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Remembers the device the user chose: `preview.device`, `preview.recent` and its entry.
    Remember { id: String, name: String },
    /// A saved device is now listed with another id (compatibility FR-011).
    Moved { from: String, to: String },
    /// A device's mode choice (`devices."<id>".mode`, FR-009).
    Mode {
        id: String,
        name: String,
        choice: ModeChoice,
    },
    /// A device's color range choice (`devices."<id>".color_range`).
    Range {
        id: String,
        name: String,
        range: RangeChoice,
    },
    /// A device's color standard choice (`devices."<id>".color_standard`, compatibility FR-013).
    Standard {
        id: String,
        name: String,
        standard: StandardChoice,
    },
    /// Whether the preview is hidden (`preview.hidden`, preview extras FR-011).
    Hidden(bool),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::Remember { id, name } => settings.remember_device(id, name),
            Self::Moved { from, to } => settings.move_device(from, to),
            Self::Mode { id, name, choice } => settings.touch_device(id, name).mode = choice.to_string(),
            Self::Range { id, name, range } => settings.touch_device(id, name).color_range = color_range(*range),
            Self::Standard { id, name, standard } => {
                settings.touch_device(id, name).color_standard = color_standard(*standard);
            }
            Self::Hidden(hidden) => settings.preview.hidden = *hidden,
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// What the preview tells other code, rebuilt after each event it handles.
#[derive(Debug, Clone, Default)]
pub struct Published {
    machine: Machine,
    /// The device and the preview's session number it holds in the hub.
    previewed: Option<(String, u64)>,
    monitor: bool,
    color: ColorChoice,
}

impl Published {
    pub fn state(&self) -> PreviewState {
        self.machine.state()
    }

    /// The monitor's first list arrived.
    pub fn listed(&self) -> bool {
        self.machine.listed()
    }

    /// The device monitor runs.
    pub fn monitor(&self) -> bool {
        self.monitor
    }

    /// The window is in the tray: no device is open, whatever the state says.
    pub fn hidden(&self) -> bool {
        self.machine.hidden()
    }

    /// The user hid the preview.
    pub fn preview_hidden(&self) -> bool {
        self.machine.preview_hidden()
    }

    /// The devices listed now.
    pub fn devices(&self) -> &[Device] {
        self.machine.devices()
    }

    /// The device open or opening.
    pub fn device(&self) -> Option<&Device> {
        self.machine.device()
    }

    /// While hidden, the listed device showing would open.
    pub fn hidden_device(&self) -> Option<&Device> {
        self.machine.hidden_device()
    }

    /// While closed by a hide or the tray, the listed device showing would open.
    pub fn resting_device(&self) -> Option<&Device> {
        self.machine.resting_device()
    }

    /// The preview's device: the open one, or while hidden the one showing would open.
    pub fn previews_device(&self) -> Option<&str> {
        self.device().or_else(|| self.hidden_device()).map(|d| d.id.as_str())
    }

    /// The device the toolbar shows (see [`Machine::shown_device`]).
    pub fn shown_device(&self) -> Option<&str> {
        self.machine.shown_device()
    }

    /// The name shown for a device seen in this run; its id when never seen.
    pub fn name(&self, id: &str) -> String {
        self.machine.name(id)
    }

    /// The toolbar's color choices.
    pub fn color(&self) -> ColorChoice {
        self.color
    }

    /// The open device's `[source]` data, for the bubbles and the recording.
    pub fn source(&self) -> Option<crate::stats::Source> {
        self.machine.source()
    }

    /// The device the preview holds in the hub and its session number for the preview.
    pub fn previewed(&self) -> Option<(&str, u64)> {
        self.previewed
            .as_ref()
            .map(|(device, session)| (device.as_str(), *session))
    }
}

/// The session the preview holds in the hub.
#[derive(Debug, Clone)]
struct Held {
    device: Device,
    session: u64,
    fps: f64,
    /// When it was asked for (SC-004).
    asked: Instant,
    /// The hub's number, once acquired.
    number: Option<u64>,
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

    fn tell(&mut self, note: Note) {
        self.out.push(Out::Tell(note));
    }
}

#[derive(Debug)]
pub struct Preview {
    machine: Machine,
    menus: Option<Menus>,
    held: Option<Held>,
    /// The device monitor runs.
    monitor: bool,
    /// Camera access when the monitor started or was last checked: a monitor started while access
    /// was denied never lists the devices that come back with it (T045).
    monitor_access: Access,
    /// The devices this user could not open since the monitor started (Linux): the monitor never
    /// lists one whose permission changes, as GStreamer's `v4l2` provider only follows devices that
    /// come and leave (reliability research R10).
    monitor_refused: BTreeSet<String>,
    /// A re-read of the device list is running (`Some(timer)`), and one asked for meanwhile, run
    /// once it is back (a list read before a session error may still hold the device).
    relisting: Option<bool>,
    relist_queued: Option<bool>,
    tick_at: Instant,
    /// How long the PC had slept at the last tick: more now is a wake from sleep.
    suspended: Duration,
    /// The next 3 s re-read while the preview waits for a device.
    relist_at: Instant,
    /// When a wake's reopening tries end ([`WAKE_TRIES`]).
    wake_over_at: Option<Instant>,
    published: Arc<Published>,
}

impl Preview {
    /// The preview as the app starts, hidden when the user hid it before (preview extras FR-011).
    pub fn new(preview_hidden: bool, now: Instant) -> Self {
        let machine = Machine::starting(preview_hidden);
        Self {
            published: Arc::new(Published {
                machine: machine.clone(),
                ..Published::default()
            }),
            machine,
            menus: None,
            held: None,
            monitor: false,
            monitor_access: Access::Unknown,
            monitor_refused: BTreeSet::new(),
            relisting: None,
            relist_queued: None,
            tick_at: now,
            suspended: Duration::ZERO,
            relist_at: now,
            wake_over_at: None,
        }
    }

    /// Hands `event` to the machine and carries out what it returns, then shows the toolbar.
    fn run(&mut self, event: machine::Event, step: &mut Step) {
        let reason = event.reason();
        let before = self.machine.state();
        let was_waiting = self.machine.waiting();
        let commands = self.machine.handle(event, &step.settings);
        let after = self.machine.state();
        if after != before {
            log::info!("preview state {before:?} -> {after:?} ({reason})");
        }
        if self.machine.waiting() && !was_waiting {
            // The first re-read comes a full period after the state's own (no reopen loop faster
            // than the period after an error).
            self.relist_at = step.now + RELIST_EVERY;
        }
        // What is shown reads the settings as every edit of the event leaves them.
        for command in &commands {
            if let Some(edit) = edit(command) {
                edit.apply(&mut step.settings);
            }
        }
        for command in commands {
            self.command(command, step);
        }
        self.show_toolbar(step);
    }

    fn command(&mut self, command: machine::Command, step: &mut Step) {
        if let Some(edit) = edit(&command) {
            if let Edit::Remember { id, .. } = &edit {
                log::info!("device {id} remembered");
            }
            step.out.push(Out::Save(edit));
            return;
        }
        match command {
            machine::Command::Open {
                device,
                mode,
                color,
                session,
            } => {
                // A new mode of the same device: the sound plays on (User Story 1 scenario 3).
                let same = self.held.as_ref().is_some_and(|held| held.device.id == device.id);
                let closed = self.held.take().and_then(|held| held.number.map(|_| held.session));
                step.tell(Note::PreviewClosed {
                    session: closed,
                    sound: !same,
                });
                self.held = Some(Held {
                    device: device.clone(),
                    session,
                    fps: mode.fps_f64(),
                    asked: step.now,
                    number: None,
                });
                step.act(Command::Open {
                    device,
                    mode,
                    color,
                    session,
                });
            }
            machine::Command::Close => {
                let closed = self.held.take().and_then(|held| held.number.map(|_| held.session));
                step.act(Command::Close);
                step.tell(Note::PreviewClosed {
                    session: closed,
                    sound: true,
                });
            }
            machine::Command::Relist => self.relist(false, step),
            machine::Command::SetColor(color) => step.act(Command::SetColor(color)),
            machine::Command::ShowColor => self.show_color(step),
            machine::Command::ShowState => self.show_state(step),
            machine::Command::TryNow(device) => step.tell(Note::TryDeviceAgain(device)),
            machine::Command::StopWaiting(device) => step.tell(Note::PreviewLeftDevice(device)),
            machine::Command::Notice {
                kind,
                device_id,
                name,
                open,
            } => step.tell(Note::ShowNotice(EventNotice::Device {
                kind,
                device: device_id,
                name,
                open,
            })),
            machine::Command::SaveChoice { .. }
            | machine::Command::SaveMode { .. }
            | machine::Command::SaveRange { .. }
            | machine::Command::SaveStandard { .. }
            | machine::Command::SaveHidden(_) => {}
        }
    }

    fn show_color(&self, step: &mut Step) {
        let choice = self.machine.color(&step.settings);
        let (_, in_use) = self.machine.range(&step.settings);
        step.act(Command::ShowColor { choice, in_use });
    }

    /// The state shows: the range (named only while video shows, preview extras FR-010b), the
    /// preview button, and the state message the view composes.
    fn show_state(&self, step: &mut Step) {
        let state = self.machine.state();
        self.show_color(step);
        step.act(Command::ShowButton(preview_button(
            &state,
            self.machine.preview_hidden(),
        )));
        step.tell(Note::PreviewState {
            plays: state == PreviewState::Playing,
        });
    }

    /// The toolbar and its menus when they changed (a device came or left, another one opened, a
    /// stored choice changed; an open menu follows at once, spec edge case), then what follows
    /// the preview's device elsewhere.
    fn show_toolbar(&mut self, step: &mut Step) {
        // The range belongs to the open device, or while hidden to the one showing would open.
        step.act(Command::ShowToolbar(Toolbar {
            modes_reachable: self.machine.modes_reachable(),
            device_open: self.machine.device().is_some() || self.machine.hidden_device().is_some(),
            device_missing: self.machine.missing_name().unwrap_or_default(),
            lock: self.machine.lock(),
        }));
        let menus = self.machine.menus(&step.settings);
        if self.menus.as_ref() != Some(&menus) {
            step.act(Command::ShowMenus(menus.clone()));
            self.menus = Some(menus);
            if self.machine.preview_hidden() {
                // The device showing would open changed, and its stored range with it.
                self.show_color(step);
            }
        }
        step.tell(Note::PreviewChanged);
    }

    /// Reads the device list again; one at a time: a request meanwhile runs once the first is back.
    fn relist(&mut self, timer: bool, step: &mut Step) {
        if !self.monitor {
            return;
        }
        if self.relisting.is_some() {
            self.relist_queued = Some(self.relist_queued.unwrap_or(false) | timer);
            return;
        }
        self.relisting = Some(timer);
        step.act(Command::Relist { timer });
    }

    /// What a pick of row `index` of a menu does, if it does anything.
    fn picked(&self, modes: bool, index: i32) -> Option<Pick> {
        let (devices, mode_rows) = self.menus.as_ref()?;
        let rows = if modes { mode_rows } else { devices };
        rows.get(usize::try_from(index).ok()?)?.pick.clone()
    }

    /// A menu pick was handled: the menus are shown again even if unchanged, as a select marks the
    /// row picked itself, which the preview may not follow.
    fn picks_shown(&mut self, step: &mut Step) {
        self.menus = None;
        self.show_toolbar(step);
        step.tell(Note::MenusPicked);
    }

    /// The 1 s wake: a wake from sleep opens the device again (spec edge case); while the preview
    /// waits for a device the list is read again every 3 s (research R1), and while a listed device
    /// is blocked camera access is read every 3 s (FR-021).
    fn tick(&mut self, camera: Access, refused: &BTreeSet<String>, suspended: Duration, step: &mut Step) {
        let now = step.now;
        let slept = suspended.saturating_sub(std::mem::replace(&mut self.suspended, suspended));
        self.tick_at = now + TICK;
        if !slept.is_zero() {
            log::info!("woke from sleep: the PC slept {:.1} s", slept.as_secs_f64());
            self.wake_over_at = Some(now + WAKE_TRIES);
            step.tell(Note::SystemWoke);
            self.run(machine::Event::Resumed, step);
        }
        if self.wake_over_at.take_if(|at| now >= *at).is_some() {
            self.run(machine::Event::WakeOver, step);
        }
        if self.machine.waiting() && now >= self.relist_at {
            self.relist_at = now + RELIST_EVERY;
            let restored = (self.monitor_access == Access::Denied && camera != Access::Denied)
                || !self.monitor_refused.is_subset(refused);
            self.monitor_access = camera;
            if restored && self.machine.device().is_none() && self.monitor {
                // The running monitor lists nothing: a new one lists the devices again.
                log::info!("camera access is back: the device monitor starts again");
                self.monitor_refused.clone_from(refused);
                self.relisting = None;
                self.relist_queued = None;
                step.act(Command::RestartMonitor);
            } else {
                self.relist(true, step);
            }
        } else if self.machine.watches_access() && now >= self.relist_at {
            // Blocked with the device listed: only camera access is read (FR-021).
            self.relist_at = now + RELIST_EVERY;
            self.run(machine::Event::AccessCheck, step);
        }
    }

    /// The hub gave the preview's session: the video thread takes its frames and the sound follows
    /// it; a session that was open already gives what it reported before.
    fn acquired(&mut self, session: u64, number: u64, joined: Option<Seen>, step: &mut Step) {
        let Some(held) = self.held.as_mut().filter(|held| held.session == session) else {
            // Closed again before the answer came: its close told nothing of it.
            log::debug!("preview: session {session} acquired after it closed");
            return;
        };
        held.number = Some(number);
        step.tell(Note::PreviewOpened {
            session,
            device: held.device.clone(),
            feed: Feed {
                session: number,
                fps: held.fps,
                gpu_performance: true,
            },
        });
        if let Some(seen) = joined {
            step.tell(Note::PreviewJoined { number, seen });
        }
    }

    /// An event of the preview's session: the time from the choice to the first frame is logged
    /// (SC-004), and the `[source]` line printed when the range in use comes (`--stats`).
    fn session(&mut self, session: u64, event: SessionEvent, step: &mut Step) {
        if event == SessionEvent::FirstFrame
            && let Some(held) = self.held.as_ref().filter(|held| held.session == session)
        {
            log::info!(
                "session {}: first frame {:.0} ms after the choice",
                held.number.unwrap_or_default(),
                step.now.saturating_duration_since(held.asked).as_secs_f64() * 1e3
            );
        }
        // The session sends the range in use right after `Playing` and on each change.
        let range = match &event {
            SessionEvent::Range(range) => Some(*range),
            _ => None,
        };
        self.run(machine::Event::Session { session, event }, step);
        if let Some(range) = range {
            let auto = self.machine.range(&step.settings).0 == RangeChoice::Auto;
            if let Some(line) = self.machine.source().and_then(|source| source.line(range, auto)) {
                step.act(Command::Stats(line));
            }
        }
    }

    fn publish_now(&mut self, settings: &Settings) {
        self.published = Arc::new(Published {
            machine: self.machine.clone(),
            previewed: self.held.as_ref().map(|held| (held.device.id.clone(), held.session)),
            monitor: self.monitor,
            color: self.machine.color(settings),
        });
    }
}

/// Saved devices that `devices` lists with another id keep their place and choices, before the list
/// is acted on (compatibility FR-011).
fn follow_moved(devices: &[Device], step: &mut Step) {
    let edits: Vec<Edit> = step
        .settings
        .devices
        .iter()
        .filter_map(|(id, choices)| {
            let to = capture::device::moved(id, &choices.name, devices)?;
            Some(Edit::Moved {
                from: id.clone(),
                to: to.id.clone(),
            })
        })
        .collect();
    for edit in edits {
        log::info!("a saved device has another id: {edit:?}");
        edit.apply(&mut step.settings);
        step.out.push(Out::Save(edit));
    }
}

/// The settings edit a machine command stands for.
fn edit(command: &machine::Command) -> Option<Edit> {
    Some(match command {
        machine::Command::SaveChoice { id, name } => Edit::Remember {
            id: id.clone(),
            name: name.clone(),
        },
        machine::Command::SaveMode { id, name, choice } => Edit::Mode {
            id: id.clone(),
            name: name.clone(),
            choice: choice.clone(),
        },
        machine::Command::SaveRange { id, name, range } => Edit::Range {
            id: id.clone(),
            name: name.clone(),
            range: *range,
        },
        machine::Command::SaveStandard { id, name, standard } => Edit::Standard {
            id: id.clone(),
            name: name.clone(),
            standard: *standard,
        },
        machine::Command::SaveHidden(hidden) => Edit::Hidden(*hidden),
        _ => return None,
    })
}

/// The color range choice of the toolbar's select index.
fn range_at(index: i32) -> RangeChoice {
    match index {
        1 => RangeChoice::Full,
        2 => RangeChoice::Limited,
        _ => RangeChoice::Auto,
    }
}

/// The color standard choice at `index` of the toolbar's group and of the Record panel's row.
pub fn standard_at(index: usize) -> StandardChoice {
    match index {
        1 => StandardChoice::Bt601,
        2 => StandardChoice::Bt709,
        _ => StandardChoice::Auto,
    }
}

impl Logic for Preview {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Outs {
        let Input {
            event,
            camera,
            refused,
            suspended,
        } = input;
        self.machine.set_access(camera);
        let refused_ids: BTreeSet<String> = refused.iter().map(|camera| camera.id.clone()).collect();
        self.monitor_refused.extend(refused_ids.iter().cloned());
        self.machine.set_refused(refused);
        let mut step = Step {
            out: Vec::new(),
            settings: ctx.settings.clone(),
            now: ctx.now,
        };
        match &event {
            Event::Monitor(MonitorEvent::Listed(devices)) | Event::Relisted { devices, .. } => {
                follow_moved(devices, &mut step);
            }
            Event::Monitor(MonitorEvent::Added(device)) => {
                let mut devices = self.machine.devices().to_vec();
                devices.push(device.clone());
                follow_moved(&devices, &mut step);
            }
            _ => {}
        }
        match event {
            Event::Started => {
                self.monitor = true;
                self.monitor_access = camera;
                step.act(Command::StartMonitor);
                if self.machine.preview_hidden() {
                    self.show_state(&mut step);
                }
            }
            Event::MonitorFailed => self.monitor = false,
            Event::Monitor(event) => {
                // A session the recording keeps opens again before the preview sees the device.
                if let MonitorEvent::Added(device) = &event {
                    step.act(Command::Added(device.clone()));
                }
                let removed = match &event {
                    MonitorEvent::Removed(id) => Some(id.clone()),
                    _ => None,
                };
                self.run(machine::Event::Monitor(event), &mut step);
                if let Some(id) = removed {
                    step.tell(Note::DeviceRemoved(id));
                }
            }
            Event::Relisted { devices, timer } => {
                self.relisting = None;
                let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
                if timer {
                    log::debug!("devices read again (3 s timer): {names:?}");
                } else {
                    log::info!("devices read again after the error: {names:?}");
                }
                self.run(machine::Event::Relisted { devices, timer }, &mut step);
                if let Some(timer) = self.relist_queued.take() {
                    self.relist(timer, &mut step);
                }
            }
            Event::Acquired {
                session,
                number,
                joined,
            } => self.acquired(session, number, joined, &mut step),
            Event::Session { session, event } => self.session(session, event, &mut step),
            Event::DevicePicked(index) => {
                match self.picked(false, index) {
                    Some(Pick::Device(id)) => {
                        log::info!("device {id} chosen");
                        self.run(machine::Event::ChooseDevice(id), &mut step);
                    }
                    pick => log::warn!("device menu: row {index} picks {pick:?}"),
                }
                self.picks_shown(&mut step);
            }
            Event::ModePicked(index) => {
                match self.picked(true, index) {
                    Some(Pick::Mode(choice)) => {
                        log::info!("mode {choice} chosen");
                        self.run(machine::Event::ChooseMode(choice), &mut step);
                    }
                    pick => log::warn!("mode menu: row {index} picks {pick:?}"),
                }
                self.picks_shown(&mut step);
            }
            Event::RangePicked(index) => self.run(machine::Event::ChooseRange(range_at(index)), &mut step),
            Event::StandardPicked(index) => {
                let standard = standard_at(usize::try_from(index).unwrap_or(0));
                self.run(machine::Event::ChooseStandard(standard), &mut step);
            }
            Event::TryAgain => self.run(machine::Event::TryAgain, &mut step),
            Event::TryDevice(device) => self.run(machine::Event::TryDevice(device), &mut step),
            Event::GaveUp(device) => self.run(machine::Event::GaveUp(device), &mut step),
            Event::DeviceBack(device) => self.run(machine::Event::DeviceBack(device), &mut step),
            Event::Toggled => {
                let event = if self.machine.preview_hidden() {
                    machine::Event::ShowPreview
                } else {
                    machine::Event::HidePreview
                };
                self.run(event, &mut step);
            }
            Event::NoticeOpen(device) => self.run(machine::Event::NoticeOpen(device), &mut step),
            Event::WindowHidden => self.run(machine::Event::Hidden, &mut step),
            Event::WindowShown => self.run(machine::Event::Shown, &mut step),
            Event::Recorded(device) => {
                self.machine.set_recorded(device);
                self.show_toolbar(&mut step);
            }
            Event::Streamed(device) => {
                self.machine.set_streamed(device);
                self.show_toolbar(&mut step);
            }
            Event::LanguageChanged => {
                // The menus' named texts are read again from the new catalog.
                self.menus = None;
                self.show_toolbar(&mut step);
            }
            Event::Tick => self.tick(camera, &refused_ids, suspended, &mut step),
            Event::Exiting => {
                // The session stops first, so no frame arrives during the rest of the quit.
                let closed = self.held.take().and_then(|held| held.number.map(|_| held.session));
                step.act(Command::Close);
                step.tell(Note::PreviewClosed {
                    session: closed,
                    sound: true,
                });
                step.act(Command::StopMonitor);
                self.monitor = false;
            }
        }
        self.publish_now(&step.settings);
        step.out
    }

    fn next_wake(&self) -> Option<Instant> {
        Some(self.tick_at)
    }

    fn publish(&self, facts: &mut Facts) {
        facts.preview = Arc::clone(&self.published);
    }
}

#[cfg(test)]
mod tests;
