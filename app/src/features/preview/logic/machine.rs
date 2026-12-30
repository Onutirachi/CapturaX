//! What the video area shows and which device is open (device preview data-model.md "Preview
//! state", FR-019). Pure: monitor events, session events, user choices, window visibility and the
//! camera access read for the event go in, commands come out. No GStreamer call, no settings write.

use capture::mode::{self, ModeChoice, Tags};
use capture::session::{DeviceError, Failure, SessionEvent};
use capture::{
    Access, ColorChoice, Device, Matrix, Mode, MonitorEvent, PixelFormat, Range, RangeChoice, StandardChoice,
};
use platform::BlockedCamera;
use settings::{ColorRange, ColorStandard, DeviceChoices, Settings};

/// What the video area shows; one at a time. The string is the device id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewState {
    /// No capture device is connected.
    NoDevices,
    Opening(String),
    Playing,
    /// The system blocks access: a device that cannot be opened, or none listed while camera
    /// access is denied (Windows, research R6); on Linux the node that could not be opened, or a
    /// device that is not listed because this user may not open it (reliability FR-023).
    Blocked {
        device: Option<String>,
        node: Option<String>,
    },
    InUse(String),
    Disconnected(String),
    NoSignal(String),
    Failed(String),
    /// The device failed while it played and is still listed: it is tried again by itself
    /// (reliability FR-002), and the state stays while a try opens it.
    Reconnecting(String),
    /// Devices exist but none is open (the shell's "No source"); not reached at start.
    NoSource,
    /// The user hid the preview: no device is open (preview extras FR-008).
    Hidden,
}

/// What goes into [`Machine::handle`].
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Monitor(MonitorEvent),
    /// The devices listed now, read again ([`Command::Relist`], or the 3 s re-read while
    /// [`Machine::waiting`], research R1, with `timer` set): what the monitor missed is added or
    /// removed.
    Relisted {
        devices: Vec<Device>,
        timer: bool,
    },
    /// The system woke from sleep: the open device opens again as after a reconnect (FR-014), and
    /// so does the device of an error state (its error came before the wake was noticed).
    Resumed,
    /// 30 s after the wake (FR-014): a device that still does not open is not tried again by itself.
    WakeOver,
    /// A session's event, tagged with its session number.
    Session {
        session: u64,
        event: SessionEvent,
    },
    /// The user picked a device.
    ChooseDevice(String),
    /// The user picked a mode for the open device.
    ChooseMode(ModeChoice),
    /// The user picked a color range for the open device.
    ChooseRange(RangeChoice),
    /// The user picked a color standard for the open device (compatibility FR-013).
    ChooseStandard(StandardChoice),
    /// The user pressed Try again.
    TryAgain,
    /// A try of this lost device starts (reliability FR-001): it opens again while the preview
    /// reconnects to it.
    TryDevice(String),
    /// The time the preview waits for this lost device is over (reliability FR-002).
    GaveUp(String),
    /// This lost device plays again for the recording or the live: the preview joins it, also after
    /// it stopped waiting.
    DeviceBack(String),
    /// Every 3 s while [`Machine::watches_access`]: camera access is read, and once it was read
    /// off and then on, the blocked device opens again (FR-021).
    AccessCheck,
    /// The window went to the tray: the device is closed.
    Hidden,
    /// The window came back from the tray.
    Shown,
    /// The user pressed **Open** on a "connected" notice: as if the device was picked (FR-027).
    NoticeOpen(String),
    /// The user hid the preview (preview extras FR-007): the device is closed until shown.
    HidePreview,
    /// The user showed the preview again (preview extras FR-009).
    ShowPreview,
}

impl Event {
    /// A short description for the log line of a state change (the event's reason).
    pub fn reason(&self) -> String {
        match self {
            Self::Monitor(MonitorEvent::Listed(devices)) => format!("monitor list, {} devices", devices.len()),
            Self::Monitor(MonitorEvent::Added(device)) => format!("{} added", device.id),
            Self::Monitor(MonitorEvent::Removed(id)) => format!("{id} removed"),
            Self::Relisted { devices, timer } => format!(
                "list read again{}, {} devices",
                if *timer { " (3 s timer)" } else { "" },
                devices.len()
            ),
            Self::Resumed => "woke from sleep".into(),
            Self::WakeOver => "the time to reopen after the wake is over".into(),
            Self::Session { session, event } => format!("session {session}: {event:?}"),
            Self::ChooseDevice(id) => format!("{id} chosen"),
            Self::ChooseMode(choice) => format!("mode {choice} chosen"),
            Self::ChooseRange(range) => format!("color range {range:?} chosen"),
            Self::ChooseStandard(standard) => format!("color standard {standard:?} chosen"),
            Self::TryAgain => "try again".into(),
            Self::TryDevice(id) => format!("{id} tried again"),
            Self::GaveUp(id) => format!("the time to reconnect to {id} is over"),
            Self::DeviceBack(id) => format!("{id} plays again for the recording or the live"),
            Self::AccessCheck => "camera access is back".into(),
            Self::Hidden => "window hidden".into(),
            Self::Shown => "window shown".into(),
            Self::NoticeOpen(id) => format!("{id} opened from a notice"),
            Self::HidePreview => "preview hidden".into(),
            Self::ShowPreview => "preview shown".into(),
        }
    }
}

/// What the app does for the preview.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Close the current session (if any), then open this one.
    Open {
        device: Device,
        mode: Mode,
        color: ColorChoice,
        session: u64,
    },
    /// Close the current session.
    Close,
    /// Read the device list again and hand it back as [`Event::Relisted`] (after a session error:
    /// the running monitor may still list a device that left).
    Relist,
    /// Remember the device the user chose: `preview.device`, `preview.recent` and its entry.
    SaveChoice { id: String, name: String },
    /// Store a device's mode choice (`devices."<id>".mode`, FR-009).
    SaveMode {
        id: String,
        name: String,
        choice: ModeChoice,
    },
    /// Apply a color range or standard choice to the open session (no restart, FR-010).
    SetColor(ColorChoice),
    /// Store a device's color range choice (`devices."<id>".color_range`).
    SaveRange {
        id: String,
        name: String,
        range: RangeChoice,
    },
    /// Store a device's color standard choice (`devices."<id>".color_standard`).
    SaveStandard {
        id: String,
        name: String,
        standard: StandardChoice,
    },
    /// A color choice or the range in use changed: show [`Machine::color`] and [`Machine::range`].
    ShowColor,
    /// The state changed: show [`Machine::state`].
    ShowState,
    /// **Try again** while reconnecting to this device: its next try is now.
    TryNow(String),
    /// The preview stopped reconnecting to this device, which does not play.
    StopWaiting(String),
    /// Store whether the preview is hidden (`preview.hidden`, preview extras FR-011).
    SaveHidden(bool),
    /// A device joined or left the list after the first list: tell the user (FR-027).
    Notice {
        kind: NoticeKind,
        device_id: String,
        name: String,
        /// The notice offers **Open**: a device that joined and did not open by itself.
        open: bool,
    },
}

/// What a device notice says (data-model.md "Device notice").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// A device joined; the notice offers **Open** unless it opened by itself (none was listed).
    Connected,
    /// The device a state waited for came back and reopens by itself.
    Reconnected,
    Disconnected,
}

/// A device to open again in the mode it had: after the tray, Try again or a disconnect.
#[derive(Debug, Clone)]
struct Again {
    device: String,
    /// `None` when unknown (opened again in its stored choice).
    mode: Option<Mode>,
    /// Chosen by the user: saved once it plays.
    chosen: bool,
}

impl Again {
    fn of(open: &Open) -> Self {
        Self {
            device: open.device.clone(),
            mode: Some(open.mode.clone()),
            chosen: open.chosen,
        }
    }
}

/// Whether the system lets the app use cameras, as the executor read it for the event being
/// handled (Unknown until read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CameraAccess(Access);

impl Default for CameraAccess {
    fn default() -> Self {
        Self(Access::Unknown)
    }
}

/// The open (or opening) session.
#[derive(Debug, Clone)]
struct Open {
    device: String,
    session: u64,
    /// The mode it was opened in.
    mode: Mode,
    /// Opened because the user chose it (saved when it plays), not a fallback.
    chosen: bool,
    color: ColorChoice,
    /// The range frames are converted with, once the session reports it.
    in_use: Option<Range>,
    /// The device's name when it opened, for the `[source]` line and the bubbles.
    name: String,
    /// What the session plays, once the device accepted the format.
    playing: Option<(PixelFormat, Matrix)>,
}

#[derive(Debug, Clone, Default)]
pub struct Machine {
    state: Option<PreviewState>,
    devices: Vec<Device>,
    /// The name of every device seen in this run, by id: a state names its device also after it
    /// left.
    names: Vec<(String, String)>,
    /// The monitor's first list arrived.
    listed: bool,
    open: Option<Open>,
    /// Session numbers handed out so far.
    sessions: u64,
    /// The window is in the tray.
    hidden: bool,
    /// The user hid the preview (preview extras research R5); the state is
    /// [`PreviewState::Hidden`] while it is set.
    preview_hidden: bool,
    /// The device to open again when the window is shown and the preview is shown.
    resume: Option<Again>,
    /// The device of an error or disconnected state: Try again, or its return, opens it again.
    again: Option<Again>,
    /// The device was opened again after a wake: until it plays, or the app says the time is over
    /// ([`Event::WakeOver`]), its errors are a disconnect.
    woke: bool,
    access: CameraAccess,
    /// The devices this user may not open, read for the event being handled (Linux, reliability
    /// research R10): the capture does not list them.
    refused: Vec<BlockedCamera>,
    /// Access to the blocked device read off since the blocked state showed: read on then reopens
    /// once.
    access_was_denied: bool,
    /// The device the recording holds (recording FR-024), set by the app: while it is the
    /// toolbar's device, its mode and color range are locked ([`Self::locked`]).
    recorded: Option<String>,
    /// The device the live holds (direct link FR-008): locked the same way.
    streamed: Option<String>,
}

/// Who locks the toolbar's Mode and Color range: the tooltip names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// "In use by the recording" (recording FR-024); also with the live on the same device.
    Recording,
    /// "In use by the live" (direct link FR-008).
    Live,
}

impl Machine {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::default()
    }

    /// A preview hidden from the start when `preview_hidden` (`preview.hidden`, preview extras
    /// FR-011).
    pub fn starting(preview_hidden: bool) -> Self {
        Self {
            preview_hidden,
            state: preview_hidden.then_some(PreviewState::Hidden),
            ..Self::default()
        }
    }

    /// The camera access read for the event about to be handled.
    pub fn set_access(&mut self, access: Access) {
        self.access = CameraAccess(access);
    }

    /// The devices this user may not open, read for the event about to be handled.
    pub fn set_refused(&mut self, refused: Vec<BlockedCamera>) {
        for camera in &refused {
            // A listed device's name may be numbered: it is kept.
            if !self.names.iter().any(|(id, _)| *id == camera.id) {
                self.names.push((camera.id.clone(), camera.name.clone()));
            }
        }
        self.refused = refused;
    }

    /// This user may not open the device `id` (Linux).
    fn refuses(&self, id: &str) -> bool {
        self.refused.iter().any(|camera| camera.id == id)
    }

    /// The system blocks the device `id`: camera access is denied, or this user may not open it.
    fn blocks(&self, id: &str) -> bool {
        self.access.0 == Access::Denied || self.refuses(id)
    }

    /// The open device's `[source]` line data: its name and mode when it opened, and what it plays.
    pub fn source(&self) -> Option<crate::stats::Source> {
        let open = self.open.as_ref()?;
        Some(crate::stats::Source {
            device: open.name.clone(),
            id: open.device.clone(),
            mode: open.mode.clone(),
            playing: open.playing,
        })
    }

    /// The device stays closed: the window is in the tray or the user hid the preview.
    fn closed(&self) -> bool {
        self.hidden || self.preview_hidden
    }

    /// The user hid the preview ([`PreviewState::Hidden`]).
    pub fn preview_hidden(&self) -> bool {
        self.preview_hidden
    }

    /// Waiting for a device to come (no devices, the open one disconnected, or blocked while it
    /// is not listed): the app reads the list again every 3 s meanwhile (research R1). In the
    /// tray a disconnected device that is listed again only waits for the window (it opens when
    /// shown), so the list is not read again.
    pub fn waiting(&self) -> bool {
        match self.state.as_ref() {
            Some(PreviewState::NoDevices) => true,
            Some(PreviewState::Disconnected(id)) => {
                !(self.closed() && capture::device::find(id, &self.devices).is_some())
            }
            Some(PreviewState::Blocked { device, .. }) => device
                .as_ref()
                .is_none_or(|id| capture::device::find(id, &self.devices).is_none()),
            _ => false,
        }
    }

    /// The blocked state of a listed device (Windows' privacy switch, or a Linux node whose
    /// permission was read off): the app sends [`Event::AccessCheck`] every 3 s (FR-021, reliability
    /// FR-023).
    pub fn watches_access(&self) -> bool {
        !self.closed()
            && matches!(
                self.state.as_ref(),
                Some(PreviewState::Blocked { device: Some(id), node })
                    if (node.is_none() || self.access_was_denied)
                        && capture::device::find(id, &self.devices).is_some()
            )
    }

    /// The monitor's first list arrived.
    pub fn listed(&self) -> bool {
        self.listed
    }

    /// What the video area shows. Before the monitor's first list: opening nothing yet, shown as
    /// [`PreviewState::NoSource`].
    pub fn state(&self) -> PreviewState {
        self.state.clone().unwrap_or(PreviewState::NoSource)
    }

    /// The window is hidden to the tray: no device is open, whatever the state says.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// The current session number, if a device is open or opening; frames of other sessions are
    /// dropped.
    #[cfg(test)]
    pub fn session(&self) -> Option<u64> {
        self.open.as_ref().map(|o| o.session)
    }

    /// The device open or opening.
    pub fn device(&self) -> Option<&Device> {
        let id = &self.open.as_ref()?.device;
        capture::device::find(id, &self.devices)
    }

    /// The name shown for a device seen in this run; its id when never seen.
    pub fn name(&self, id: &str) -> String {
        self.names
            .iter()
            .find(|(known, _)| known == id)
            .map_or_else(|| id.to_string(), |(_, name)| name.clone())
    }

    /// Keeps the names of the devices listed now.
    fn learn_names(&mut self) {
        for device in &self.devices {
            match self.names.iter_mut().find(|(id, _)| *id == device.id) {
                Some(entry) => entry.1 = device.name.clone(),
                None => self.names.push((device.id.clone(), device.name.clone())),
            }
        }
    }

    /// The open device's color range choice and the range in use, named only while video shows
    /// (preview extras FR-010b); while hidden, the stored choice of the device showing would open
    /// (FR-010a); Auto with no device.
    pub fn range(&self, settings: &Settings) -> (RangeChoice, Option<Range>) {
        if let Some(open) = &self.open {
            let playing = self.state == Some(PreviewState::Playing);
            return (open.color.range, open.in_use.filter(|_| playing));
        }
        (self.color(settings).range, None)
    }

    /// The color choices of the open device, or while hidden the stored ones of the device showing
    /// would open; Auto with no device.
    pub fn color(&self, settings: &Settings) -> ColorChoice {
        if let Some(open) = &self.open {
            return open.color;
        }
        self.resume
            .as_ref()
            .filter(|_| self.preview_hidden)
            .map_or_else(ColorChoice::default, |resume| stored_color(settings, &resume.device))
    }

    /// While hidden, the listed device showing would open: the toolbar's choices are its own
    /// (FR-010a).
    pub fn hidden_device(&self) -> Option<&Device> {
        let resume = self.resume.as_ref().filter(|_| self.preview_hidden)?;
        capture::device::find(&resume.device, &self.devices)
    }

    /// While closed by a hide, the user's (preview extras FR-010a) or the window's to the tray,
    /// the listed device showing would open: what a recording records then (recording FR-035).
    pub fn resting_device(&self) -> Option<&Device> {
        let resume = self.resume.as_ref().filter(|_| self.preview_hidden || self.hidden)?;
        capture::device::find(&resume.device, &self.devices)
    }

    /// The devices listed now.
    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    /// The device the toolbar shows: the open one, else the device an error or disconnected state
    /// names (it keeps its place in the Device select, T045), else while hidden the one showing
    /// would open (preview extras FR-010a). It is the preview's device for **View in preview**
    /// (recording FR-015).
    pub fn shown_device(&self) -> Option<&str> {
        self.open
            .as_ref()
            .map(|o| o.device.as_str())
            .or_else(|| self.state_device())
            .or_else(|| {
                self.resume
                    .as_ref()
                    .filter(|_| self.preview_hidden)
                    .map(|r| r.device.as_str())
            })
    }

    /// The listed device whose modes the mode menu offers: the open one, or the one of an error
    /// state (No signal keeps the mode menu reachable, spec US4 scenario 5).
    fn mode_device(&self) -> Option<&Device> {
        capture::device::find(self.shown_device()?, &self.devices)
    }

    /// The name of the device the toolbar shows when it is not listed (the open one
    /// disconnected): the Device select's button names it, the menu does not offer it.
    pub fn missing_name(&self) -> Option<String> {
        let id = self.shown_device()?;
        capture::device::find(id, &self.devices)
            .is_none()
            .then(|| self.name(id))
    }

    /// The device the recording holds, `None` when none (recording FR-024).
    pub fn set_recorded(&mut self, device: Option<String>) {
        self.recorded = device;
    }

    /// The device the live holds, `None` when none (direct link FR-008).
    pub fn set_streamed(&mut self, device: Option<String>) {
        self.streamed = device;
    }

    /// The toolbar's device is the one recorded or streamed: its Mode and Color range are locked
    /// and [`Event::ChooseMode`] and [`Event::ChooseRange`] are refused (recording FR-024, direct
    /// link FR-008).
    pub fn locked(&self) -> bool {
        self.lock().is_some()
    }

    /// Who locks the toolbar's device, the recording first.
    pub fn lock(&self) -> Option<Lock> {
        let shown = self.shown_device()?;
        if self.recorded.as_deref() == Some(shown) {
            Some(Lock::Recording)
        } else if self.streamed.as_deref() == Some(shown) {
            Some(Lock::Live)
        } else {
            None
        }
    }

    /// The mode menu can be used ([`Self::mode_device`]).
    pub fn modes_reachable(&self) -> bool {
        self.mode_device().is_some()
    }

    /// The device menu, the shown device marked ([`Self::shown_device`]), and that device's mode
    /// menu (empty when it is not listed or with no device).
    pub fn menus(&self, settings: &Settings) -> (Vec<Item>, Vec<Item>) {
        let devices = device_items(&self.devices, self.shown_device(), settings);
        let modes = self.mode_device().map_or_else(Vec::new, |device| {
            let stored = settings.device(&device.id).map(|c| c.mode.as_str());
            mode_items(device, &mode_choice(device, stored))
        });
        (devices, modes)
    }

    pub fn handle(&mut self, event: Event, settings: &Settings) -> Vec<Command> {
        let mut out = Vec::new();
        let before = self.state.clone();
        if let Event::Monitor(_) | Event::Relisted { .. } = &event {
            // Learnt after the change too (renumbering); before it for a device about to leave.
            self.learn_names();
        }
        match event {
            // A monitor started again (camera access back) lists what changed as a re-read: a
            // disconnected device is still waited for (spec edge case), not replaced by "No devices".
            Event::Monitor(MonitorEvent::Listed(devices)) if self.listed => {
                self.relisted(devices, false, settings, &mut out);
            }
            Event::Monitor(MonitorEvent::Listed(devices)) => {
                self.devices = devices;
                self.listed = true;
                self.start(settings, &mut out);
            }
            Event::Monitor(MonitorEvent::Added(device)) => {
                let id = device.id.clone();
                let new = capture::device::find(&id, &self.devices).is_none();
                self.devices.retain(|d| d.id != id);
                self.devices.push(device);
                capture::device::numbered(&mut self.devices);
                self.came(&id, new, settings, &mut out);
            }
            Event::Monitor(MonitorEvent::Removed(id)) => {
                let known = capture::device::find(&id, &self.devices).is_some();
                self.devices.retain(|d| d.id != id);
                capture::device::numbered(&mut self.devices);
                self.left(&id, known, &mut out);
            }
            Event::Relisted { devices, timer } => self.relisted(devices, timer, settings, &mut out),
            Event::Resumed => {
                if let Some(open) = &self.open {
                    log::info!("preview: woke from sleep, opening {} again", open.device);
                    self.again = Some(Again::of(open));
                    self.woke = true;
                    self.reopen(settings, &mut out);
                } else if !self.closed()
                    && matches!(
                        self.state,
                        Some(
                            PreviewState::InUse(_)
                                | PreviewState::NoSignal(_)
                                | PreviewState::Failed(_)
                                | PreviewState::Reconnecting(_)
                        )
                    )
                    && let Some(again) = &self.again
                {
                    // The session failed in the second before the wake was noticed: an error
                    // after the wake, as above.
                    log::info!(
                        "preview: woke from sleep, opening {} again after its error",
                        again.device
                    );
                    self.woke = true;
                    self.reopen(settings, &mut out);
                }
            }
            // A device waited for now is opened once more when listed; its error then shows.
            Event::WakeOver => self.woke = false,
            Event::Session { session, event } => self.session_event(session, event, settings, &mut out),
            Event::ChooseDevice(id) if self.preview_hidden => {
                // Hidden or not, the choice is the same (preview extras FR-010a): it becomes the
                // device showing opens, and the one remembered at once (no frame comes to wait
                // for); nothing opens.
                self.again = None;
                if let Some(device) = capture::device::find(&id, &self.devices) {
                    out.push(Command::SaveChoice {
                        id: device.id.clone(),
                        name: device.base_name.clone(),
                    });
                }
                self.resume = Some(Again {
                    device: id,
                    mode: None,
                    chosen: false,
                });
            }
            Event::ChooseDevice(id) | Event::NoticeOpen(id) => {
                if self.open.as_ref().is_some_and(|o| o.device == id) {
                    log::info!("preview: {id} is already open");
                } else if self.reconnecting() == Some(&id) {
                    out.push(Command::TryNow(id));
                } else if self.preview_hidden {
                    // Open on a "connected" notice shows the preview with it (FR-009).
                    self.again = None;
                    self.resume = Some(Again {
                        device: id,
                        mode: None,
                        chosen: true,
                    });
                    self.show(settings, &mut out);
                } else if self.hidden {
                    // No longer waiting for another device either.
                    self.again = None;
                    self.resume = Some(Again {
                        device: id,
                        mode: None,
                        chosen: true,
                    });
                } else {
                    self.open_device(&id, true, None, settings, &mut out);
                }
            }
            Event::ChooseMode(_) | Event::ChooseRange(_) | Event::ChooseStandard(_) if self.locked() => {
                log::info!(
                    "preview: the device is in use ({:?}); its mode and colors are locked",
                    self.lock()
                );
            }
            Event::ChooseMode(choice) => self.choose_mode(choice, settings, &mut out),
            Event::ChooseRange(range) if self.preview_hidden => {
                // Saved for the device showing would open; nothing opens (FR-010a).
                if let Some(device) = self.hidden_device()
                    && stored_color(settings, &device.id).range != range
                {
                    out.push(Command::SaveRange {
                        id: device.id.clone(),
                        name: device.base_name.clone(),
                        range,
                    });
                    out.push(Command::ShowColor);
                }
            }
            Event::ChooseRange(range) => {
                if let Some(open) = self.open.as_mut()
                    && open.color.range != range
                {
                    open.color.range = range;
                    out.push(Command::SetColor(open.color));
                    out.push(Command::SaveRange {
                        id: open.device.clone(),
                        name: capture::device::find(&open.device, &self.devices)
                            .map_or_else(String::new, |d| d.base_name.clone()),
                        range,
                    });
                    out.push(Command::ShowColor);
                }
            }
            Event::ChooseStandard(standard) if self.preview_hidden => {
                if let Some(device) = self.hidden_device()
                    && stored_color(settings, &device.id).standard != standard
                {
                    out.push(Command::SaveStandard {
                        id: device.id.clone(),
                        name: device.base_name.clone(),
                        standard,
                    });
                    out.push(Command::ShowColor);
                }
            }
            Event::ChooseStandard(standard) => {
                if let Some(open) = self.open.as_mut()
                    && open.color.standard != standard
                {
                    open.color.standard = standard;
                    out.push(Command::SetColor(open.color));
                    out.push(Command::SaveStandard {
                        id: open.device.clone(),
                        name: capture::device::find(&open.device, &self.devices)
                            .map_or_else(String::new, |d| d.base_name.clone()),
                        standard,
                    });
                    out.push(Command::ShowColor);
                }
            }
            Event::TryAgain => match self.reconnecting() {
                Some(id) => out.push(Command::TryNow(id.to_string())),
                None => self.try_again(settings, &mut out),
            },
            Event::TryDevice(id) => {
                if self.reconnecting() == Some(&id) && self.open.is_none() {
                    self.reopen(settings, &mut out);
                    if self.open.is_some() {
                        // No flicker to Opening at each try.
                        self.state = Some(PreviewState::Reconnecting(id));
                    }
                }
            }
            // A try on its way goes on: the device plays if it opens.
            Event::GaveUp(id) => {
                if self.reconnecting() == Some(&id) {
                    self.state = Some(PreviewState::Failed(id));
                }
            }
            Event::DeviceBack(id) => {
                let stopped = matches!(
                    &self.state,
                    Some(
                        PreviewState::Reconnecting(_)
                            | PreviewState::Failed(_)
                            | PreviewState::InUse(_)
                            | PreviewState::Blocked { .. }
                    )
                );
                if stopped
                    && self.state_device() == Some(&id)
                    && self.open.is_none()
                    && capture::device::find(&id, &self.devices).is_some()
                {
                    self.reopen(settings, &mut out);
                }
            }
            Event::AccessCheck if self.watches_access() => {
                let node = matches!(self.state, Some(PreviewState::Blocked { node: Some(_), .. }));
                if self.state_device().is_some_and(|id| self.blocks(id)) {
                    self.access_was_denied = true;
                // Linux has no switch to read: the node's own permission is the answer.
                } else if self.access_was_denied && (node || self.access.0 == Access::Allowed) {
                    self.access_was_denied = false;
                    log::info!("preview: camera access is back, opening the device again");
                    self.try_again(settings, &mut out);
                }
            }
            Event::AccessCheck => {}
            Event::Hidden => {
                if !self.hidden {
                    self.hidden = true;
                    if let Some(open) = self.open.take() {
                        self.resume = Some(Again::of(&open));
                        out.push(Command::Close);
                    }
                    if let Some(id) = self.reconnecting().map(str::to_string) {
                        // No tries in the tray: it opens when shown, as a device that plays does.
                        if let Some(again) = self.again.take() {
                            self.resume = Some(again);
                        }
                        self.state = Some(PreviewState::Opening(id));
                    }
                }
            }
            Event::Shown => {
                if self.hidden {
                    self.hidden = false;
                    if self.preview_hidden {
                        // Still hidden by the user: nothing opens (preview extras spec edge case).
                    } else if let Some(again) = self.resume.take() {
                        self.open_again(&again, settings, &mut out);
                    } else if self.listed && self.none_listed_state() {
                        self.start(settings, &mut out);
                    }
                }
            }
            Event::HidePreview if !self.preview_hidden => self.hide(&mut out),
            Event::ShowPreview if self.preview_hidden => self.show(settings, &mut out),
            Event::HidePreview | Event::ShowPreview => {}
        }
        self.learn_names();
        if self.state != before {
            out.push(Command::ShowState);
            if let Some(PreviewState::Reconnecting(id)) = before
                && self.state != Some(PreviewState::Playing)
            {
                out.push(Command::StopWaiting(id));
            }
            if matches!(self.state, Some(PreviewState::Blocked { .. })) {
                self.access_was_denied = self
                    .state_device()
                    .map_or(self.access.0 == Access::Denied, |id| self.blocks(id));
            }
        }
        out
    }

    /// Hides the preview (preview extras research R5): the open or opening device closes and is
    /// opened again when shown, as is the device of an error or disconnected state.
    fn hide(&mut self, out: &mut Vec<Command>) {
        self.preview_hidden = true;
        self.woke = false;
        if let Some(open) = self.open.take() {
            self.resume = Some(Again::of(&open));
            out.push(Command::Close);
            out.push(Command::ShowColor);
        } else if let Some(again) = self.again.take() {
            self.resume = Some(again);
        }
        self.state = Some(PreviewState::Hidden);
        out.push(Command::SaveHidden(true));
    }

    /// Shows the preview again: `resume` opens in its mode and range, or `start()` picks without
    /// one; a `resume` device that left meanwhile is waited for. In the tray it opens when shown.
    fn show(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        self.preview_hidden = false;
        out.push(Command::SaveHidden(false));
        let Some(again) = self.resume.take() else {
            // As before the first list, then the start order.
            self.state = None;
            if self.listed {
                self.start(settings, out);
            }
            return;
        };
        if capture::device::find(&again.device, &self.devices).is_none() {
            let id = again.device.clone();
            self.again = Some(again);
            self.state = Some(self.lost(&id));
        } else if self.hidden {
            self.state = Some(PreviewState::Opening(again.device.clone()));
            self.resume = Some(again);
        } else {
            self.open_again(&again, settings, out);
        }
    }

    /// Opens the start device (FR-005), or shows that there is none. The last used device, when this
    /// user may not open it, is shown Blocked and waited for (reliability FR-023): no other one takes
    /// its place unasked.
    fn start(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        if let Some(id) = settings.preview.device.as_deref()
            && self.refuses(id)
            && capture::device::find(id, &self.devices).is_none()
        {
            let wanted = Again {
                device: id.to_string(),
                mode: None,
                chosen: false,
            };
            if self.preview_hidden {
                self.resume = Some(wanted);
            } else {
                self.again = Some(wanted);
                self.state = Some(self.lost(id));
            }
            return;
        }
        let chosen = capture::device::start_order(
            &self.devices,
            settings.preview.device.as_deref(),
            &settings.preview.recent,
        )
        .map(|d| d.id.clone());
        match chosen {
            // Hidden by the user, the state stays Hidden.
            None if self.preview_hidden => {}
            None => self.none_listed(),
            Some(id) if self.closed() => {
                self.resume = Some(Again {
                    device: id,
                    mode: None,
                    chosen: false,
                });
            }
            Some(id) => self.open_device(&id, false, None, settings, out),
        }
    }

    /// No device is listed: "No devices", or Blocked when camera access is denied (on Windows a
    /// denied device is not listed at all, research R6) or, on Linux, naming the first device this
    /// user may not open.
    fn none_listed(&mut self) {
        let refused = self.refused.first().map(|camera| camera.id.clone());
        // Nothing is waited for (Self::none_listed_state).
        self.again = None;
        self.state = Some(if refused.is_some() || self.access.0 == Access::Denied {
            PreviewState::Blocked {
                device: refused,
                node: None,
            }
        } else {
            PreviewState::NoDevices
        });
    }

    /// The state says that no device is listed (No devices, or Blocked without a device, or naming
    /// one only because no other is listed): any device that comes opens.
    fn none_listed_state(&self) -> bool {
        match &self.state {
            Some(PreviewState::NoDevices | PreviewState::Blocked { device: None, .. }) => true,
            // A device waited for is kept in `again`.
            Some(PreviewState::Blocked { device: Some(_), .. }) => self.again.is_none(),
            _ => false,
        }
    }

    /// The device an error or disconnected state names.
    fn state_device(&self) -> Option<&str> {
        match self.state.as_ref()? {
            PreviewState::Blocked { device, .. } => device.as_deref(),
            PreviewState::InUse(id)
            | PreviewState::Disconnected(id)
            | PreviewState::NoSignal(id)
            | PreviewState::Failed(id)
            | PreviewState::Reconnecting(id) => Some(id),
            _ => None,
        }
    }

    /// The device being tried again.
    fn reconnecting(&self) -> Option<&str> {
        match self.state.as_ref()? {
            PreviewState::Reconnecting(id) => Some(id),
            _ => None,
        }
    }

    /// A device came (from the monitor or a re-read): the device a state waits for opens again
    /// in the same mode (F4); with none listed before, the start device opens; any other only
    /// appears in the menu (spec edge case). A `new` one (not listed before) gets a notice.
    fn came(&mut self, id: &str, new: bool, settings: &Settings, out: &mut Vec<Command>) {
        if !self.listed {
            return;
        }
        // Hidden by the user, the device to open when shown is the one waited for.
        let waited = (!self.none_listed_state()
            && matches!(
                &self.state,
                Some(PreviewState::Disconnected(w) | PreviewState::Blocked { device: Some(w), .. }) if w == id
            ))
            || (self.preview_hidden && self.resume.as_ref().is_some_and(|r| r.device == id));
        if new {
            let kind = if waited {
                NoticeKind::Reconnected
            } else {
                NoticeKind::Connected
            };
            // With none listed it opens by itself (the start device): nothing to offer.
            let open = kind == NoticeKind::Connected && !self.none_listed_state();
            self.notice(kind, id, open, out);
        }
        if self.preview_hidden {
            // Nothing opens and the state stays Hidden; showing opens `resume` or the start order.
        } else if waited {
            log::info!("preview: {id} is back");
            self.reopen(settings, out);
        } else if self.none_listed_state() {
            self.start(settings, out);
        }
    }

    /// A device left: the open one (or the one to open when shown) disconnects, or shows Blocked
    /// when camera access is now denied (spec edge case); so does the device of an error state;
    /// with none left and nothing waited for, "No devices". A `known` one (listed before) gets a
    /// notice.
    fn left(&mut self, id: &str, known: bool, out: &mut Vec<Command>) {
        if known && self.listed {
            self.notice(NoticeKind::Disconnected, id, false, out);
        }
        if self.preview_hidden {
            // The state stays Hidden and `resume` is kept: showing waits for it.
            return;
        }
        if let Some(open) = self.open.take_if(|o| o.device == id) {
            out.push(Command::Close);
            self.again = Some(Again::of(&open));
            self.state = Some(self.lost(id));
        } else if let Some(again) = self.resume.take_if(|r| r.device == id) {
            self.again = Some(again);
            self.state = Some(self.lost(id));
        } else if self.state_device() == Some(id) {
            if !matches!(self.state, Some(PreviewState::Disconnected(_))) {
                self.state = Some(self.lost(id));
            }
        } else if self.devices.is_empty() && self.open.is_none() && self.state_device().is_none() {
            self.none_listed();
        }
    }

    /// Tells the user that a device joined or left (FR-027), named as in the device menu; `open`:
    /// the notice offers **Open**.
    fn notice(&self, kind: NoticeKind, id: &str, open: bool, out: &mut Vec<Command>) {
        let name = capture::device::find(id, &self.devices).map_or_else(|| self.name(id), |d| d.name.clone());
        out.push(Command::Notice {
            kind,
            device_id: id.to_string(),
            name,
            open,
        });
    }

    /// The state of a device that is not listed: Blocked when the system blocks it, else
    /// Disconnected.
    fn lost(&self, id: &str) -> PreviewState {
        if self.blocks(id) {
            PreviewState::Blocked {
                device: Some(id.to_string()),
                node: None,
            }
        } else {
            PreviewState::Disconnected(id.to_string())
        }
    }

    /// The list read again: what the monitor missed is added or removed; on the timer, a
    /// disconnected device still (or again) listed opens again (after a wake it may never have
    /// left); with none listed, camera access is read again.
    fn relisted(&mut self, devices: Vec<Device>, timer: bool, settings: &Settings, out: &mut Vec<Command>) {
        let gone: Vec<String> = self
            .devices
            .iter()
            .filter(|d| capture::device::find(&d.id, &devices).is_none())
            .map(|d| d.id.clone())
            .collect();
        let new: Vec<String> = devices
            .iter()
            .filter(|d| capture::device::find(&d.id, &self.devices).is_none())
            .map(|d| d.id.clone())
            .collect();
        self.devices = devices;
        self.learn_names();
        for id in &gone {
            log::info!("preview: {id} is no longer listed");
            self.left(id, true, out);
        }
        for id in &new {
            log::info!("preview: {id} is listed now");
            self.came(id, true, settings, out);
        }
        if timer
            && let Some(PreviewState::Disconnected(id)) = &self.state
            && capture::device::find(id, &self.devices).is_some()
        {
            log::info!("preview: {id} is listed, opening it again");
            self.reopen(settings, out);
        }
        if self.listed && self.devices.is_empty() && self.none_listed_state() {
            self.start(settings, out);
        }
        // Access turned off while a device is waited for: the blocked state takes over, still
        // waiting for it; back on with the device not listed, the wait shows again (spec
        // edge case). Listed again, it reopens above (a monitor started again lists it).
        match &self.state {
            Some(PreviewState::Disconnected(id)) if self.blocks(id) => {
                self.state = Some(PreviewState::Blocked {
                    device: Some(id.clone()),
                    node: None,
                });
            }
            Some(PreviewState::Blocked {
                device: Some(id),
                node: None,
            }) if !self.blocks(id) && capture::device::find(id, &self.devices).is_none() => {
                self.state = Some(PreviewState::Disconnected(id.clone()));
            }
            _ => {}
        }
    }

    /// Opens the device of `again` in its mode (its stored choice when it no longer offers that
    /// mode); while hidden, it opens when the window is shown.
    fn reopen(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        let Some(again) = self.again.clone() else {
            return;
        };
        if self.closed() {
            self.resume = Some(again);
            return;
        }
        self.open_again(&again, settings, out);
    }

    /// **No signal** of a listed device, the preview not closed: the device opens again at once in
    /// its mode, and **No signal** stays shown until a first frame (hardening FR-002, research
    /// R2). Each attempt lasts the session's own first-frame wait, so they come every 5 s.
    fn retry_signal(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        let Some(PreviewState::NoSignal(id)) = self.state.clone() else {
            return;
        };
        if self.closed() || capture::device::find(&id, &self.devices).is_none() {
            return;
        }
        let Some(again) = self.again.clone().filter(|a| a.device == id) else {
            return;
        };
        log::info!("preview: no signal from {id}; opening it again");
        self.open_again(&again, settings, out);
        if self.open.is_some() {
            self.state = Some(PreviewState::NoSignal(id));
        }
    }

    /// Opens `again`'s device in its mode when still offered.
    fn open_again(&mut self, again: &Again, settings: &Settings, out: &mut Vec<Command>) {
        let mode = self.offered(again, settings);
        self.open_device(&again.device, again.chosen, mode, settings, out);
    }

    /// The mode of `again` when its device still offers it. None in **Auto source**, which follows the
    /// device's format now: it may be another than when it opened (compatibility FR-011).
    fn offered(&self, again: &Again, settings: &Settings) -> Option<Mode> {
        let device = capture::device::find(&again.device, &self.devices)?;
        let stored = settings.device(&device.id).map(|c| c.mode.as_str());
        if device.signal.is_some() && mode_choice(device, stored) == ModeChoice::AutoSource {
            return None;
        }
        again.mode.clone().filter(|m| device.modes.contains(m))
    }

    /// Try again: the device of an error state opens again in the same mode; one no longer
    /// listed disconnects (or stays Blocked while access is denied); Blocked with none listed
    /// goes through the start order again (list and access read again).
    fn try_again(&mut self, settings: &Settings, out: &mut Vec<Command>) {
        if self.closed() {
            return;
        }
        let id = match self.state.as_ref() {
            Some(PreviewState::Blocked { .. }) if self.none_listed_state() => {
                self.start(settings, out);
                return;
            }
            Some(
                PreviewState::Blocked { .. }
                | PreviewState::InUse(_)
                | PreviewState::NoSignal(_)
                | PreviewState::Failed(_),
            ) => self.state_device().map(str::to_string),
            _ => None,
        };
        let Some(id) = id else { return };
        if capture::device::find(&id, &self.devices).is_none() {
            self.state = Some(self.lost(&id));
            return;
        }
        // A reopen after No signal is in flight: its mode.
        if self.again.is_none()
            && let Some(open) = self.open.as_ref().filter(|o| o.device == id)
        {
            self.again = Some(Again::of(open));
        }
        if self.again.as_ref().is_none_or(|a| a.device != id) {
            self.again = Some(Again {
                device: id,
                mode: None,
                chosen: false,
            });
        }
        self.reopen(settings, out);
    }

    /// The user picked a mode for the open device, or for the device of an error state: stored when it differs from the stored text
    /// (a stored mode the device lacks is replaced only here, contracts settings-file.md rule 2),
    /// and the device reopened when it resolves to another mode (FR-009).
    fn choose_mode(&mut self, choice: ModeChoice, settings: &Settings, out: &mut Vec<Command>) {
        if self.preview_hidden {
            self.choose_hidden_mode(choice, settings, out);
            return;
        }
        if self.closed() {
            return;
        }
        let Some(device) = self.mode_device().cloned() else {
            log::info!("preview: mode {choice} chosen with no device to open");
            return;
        };
        let Some(mode) = mode::resolve(&choice, &device.modes, device.signal) else {
            log::warn!("preview: {} cannot open {choice}", device.name);
            return;
        };
        let stored = settings.device(&device.id).and_then(|c| ModeChoice::parse(&c.mode));
        if stored.as_ref() != Some(&choice) {
            out.push(Command::SaveMode {
                id: device.id.clone(),
                name: device.base_name.clone(),
                choice,
            });
        }
        match &self.open {
            Some(open) if open.mode == mode => {
                log::info!("preview: {} is already open in {}", device.name, mode.text());
            }
            Some(open) => {
                let chosen = open.chosen;
                self.open_device(&device.id, chosen, Some(mode), settings, out);
            }
            // The mode the tries open it in already.
            None if self.reconnecting().is_some()
                && self.again.as_ref().is_some_and(|a| a.mode.as_ref() == Some(&mode)) =>
            {
                log::info!("preview: reconnecting to {} in {} already", device.name, mode.text());
            }
            // An error state's device: it opens again in the mode picked.
            None => {
                let chosen = self.again.as_ref().is_some_and(|a| a.device == device.id && a.chosen);
                self.open_device(&device.id, chosen, Some(mode), settings, out);
            }
        }
    }

    /// A mode picked while hidden (FR-010a): saved for the device showing would open, which then
    /// opens in it; nothing opens now.
    fn choose_hidden_mode(&mut self, choice: ModeChoice, settings: &Settings, out: &mut Vec<Command>) {
        let Some(device) = self.hidden_device().cloned() else {
            log::info!("preview: mode {choice} chosen while hidden with no device listed");
            return;
        };
        let Some(mode) = mode::resolve(&choice, &device.modes, device.signal) else {
            log::warn!("preview: {} cannot open {choice}", device.name);
            return;
        };
        let stored = settings.device(&device.id).and_then(|c| ModeChoice::parse(&c.mode));
        if stored.as_ref() != Some(&choice) {
            out.push(Command::SaveMode {
                id: device.id.clone(),
                name: device.base_name.clone(),
                choice,
            });
        }
        if let Some(resume) = self.resume.as_mut() {
            resume.mode = Some(mode);
        }
    }

    /// Opens a device in `mode`, else in the mode its stored choice resolves to, with its stored
    /// color choices.
    fn open_device(&mut self, id: &str, chosen: bool, mode: Option<Mode>, settings: &Settings, out: &mut Vec<Command>) {
        let Some(device) = capture::device::find(id, &self.devices).cloned() else {
            log::warn!("preview: device {id} is not listed");
            return;
        };
        let stored = settings.device(&device.id);
        let color = stored_color(settings, &device.id);
        let Some(mode) = mode.or_else(|| mode_to_open(&device, stored.map(|c| c.mode.as_str()))) else {
            log::error!("preview: {} ({}) offers no mode", device.name, device.id);
            if self.open.take().is_some() {
                out.push(Command::Close);
            }
            out.push(Command::ShowColor);
            self.again = Some(Again {
                device: device.id.clone(),
                mode: None,
                chosen,
            });
            self.state = Some(PreviewState::Failed(device.id));
            return;
        };
        self.again = None;
        self.sessions += 1;
        let session = self.sessions;
        self.open = Some(Open {
            device: device.id.clone(),
            session,
            mode: mode.clone(),
            chosen,
            color,
            in_use: None,
            name: device.name.clone(),
            playing: None,
        });
        out.push(Command::ShowColor);
        self.state = Some(PreviewState::Opening(device.id.clone()));
        out.push(Command::Open {
            device,
            mode,
            color,
            session,
        });
    }

    fn session_event(&mut self, session: u64, event: SessionEvent, settings: &Settings, out: &mut Vec<Command>) {
        let Some(open) = self.open.as_mut().filter(|o| o.session == session) else {
            log::debug!("preview: event of stale session {session} ignored: {event:?}");
            return;
        };
        match event {
            SessionEvent::FirstFrame => {
                self.state = Some(PreviewState::Playing);
                self.woke = false;
                if open.chosen {
                    open.chosen = false;
                    if let Some(device) = capture::device::find(&open.device, &self.devices) {
                        out.push(Command::SaveChoice {
                            id: device.id.clone(),
                            name: device.base_name.clone(),
                        });
                    }
                }
            }
            SessionEvent::Error(Failure { error, played, .. }) => {
                let id = open.device.clone();
                // One that played starts the tries, and so does the first other failure after No
                // signal (source fixes FR-001); a try that failed goes on with them.
                let reconnects = match &self.state {
                    Some(PreviewState::Playing) => played,
                    Some(PreviewState::Reconnecting(_) | PreviewState::NoSignal(_)) => true,
                    _ => false,
                };
                log::warn!("preview: session {session} on {id} failed: {error:?}");
                self.again = Some(Again::of(open));
                self.open = None;
                out.push(Command::Close);
                // The running monitor may still list a device that left (T033).
                out.push(Command::Relist);
                self.state = Some(match error {
                    DeviceError::Blocked { node } => PreviewState::Blocked { device: Some(id), node },
                    // After a wake: a reconnect (FR-014), opened again once listed.
                    _ if self.woke => PreviewState::Disconnected(id),
                    DeviceError::Gone => PreviewState::Disconnected(id),
                    DeviceError::InUse => PreviewState::InUse(id),
                    DeviceError::NoSignal => PreviewState::NoSignal(id),
                    DeviceError::Failed(_) if reconnects => PreviewState::Reconnecting(id),
                    DeviceError::Failed(_) => PreviewState::Failed(id),
                });
                self.retry_signal(settings, out);
            }
            SessionEvent::Range(range) => {
                open.in_use = Some(range);
                out.push(Command::ShowColor);
            }
            SessionEvent::Playing { format, matrix } => open.playing = Some((format, matrix)),
            SessionEvent::Matrix(matrix) => {
                if let Some((_, playing)) = &mut open.playing {
                    *playing = matrix;
                }
            }
        }
    }
}

/// The preview button's look (preview extras data-model.md "The dock button's state").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewButton {
    pub icon: PreviewIcon,
    /// The soft orange chip of an active toggle.
    pub chip: bool,
    pub tooltip: PreviewTip,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewIcon {
    /// `device_tv`.
    Shown,
    /// `device_tv_off`.
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewTip {
    /// "Hide preview".
    Hide,
    /// "Show preview".
    Show,
}

/// The preview button for a state: hidden, it shows the preview; shown, it hides it, and is
/// disabled when there is no device to show (FR-006: no devices, no source, or blocked with none
/// listed).
pub fn preview_button(state: &PreviewState, preview_hidden: bool) -> PreviewButton {
    if preview_hidden {
        return PreviewButton {
            icon: PreviewIcon::Hidden,
            chip: true,
            tooltip: PreviewTip::Show,
            enabled: true,
        };
    }
    PreviewButton {
        icon: PreviewIcon::Shown,
        chip: false,
        tooltip: PreviewTip::Hide,
        enabled: !matches!(
            state,
            PreviewState::NoDevices | PreviewState::NoSource | PreviewState::Blocked { device: None, .. }
        ),
    }
}

/// The choice a device opens with: its stored choice when the device can open it, else its
/// default (unknown, missing or no longer offered; the stored text is not replaced, contracts
/// settings-file.md rule 2).
pub fn mode_choice(device: &Device, stored: Option<&str>) -> ModeChoice {
    let signal = device.signal;
    stored
        .and_then(ModeChoice::parse)
        .filter(|choice| mode::resolve(choice, &device.modes, signal).is_some())
        .unwrap_or_else(|| mode::default_choice(signal, &device.modes))
}

/// The mode a device opens in: [`mode_choice`] resolved; `None` when it offers no mode.
pub fn mode_to_open(device: &Device, stored: Option<&str>) -> Option<Mode> {
    mode::resolve(&mode_choice(device, stored), &device.modes, device.signal)
}

/// One row of the device or mode menu (FR-002, FR-004, FR-007). Texts that need a catalog are
/// named, not written: app/src/ui.rs turns each row into a Slint `MenuItem`.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub text: Label,
    /// The second line: the mode a device opens in, or the mode an automatic choice resolves to.
    pub detail: Option<Detail>,
    /// The frame rate of the row's mode (`60`, `59.94`), shown in its tag after the size: on the
    /// detail line when there is one, else after the text (data-model.md "Mode").
    pub rate: Option<String>,
    /// The name and aspect tags of the row's mode (F43).
    pub tags: Option<Tags>,
    /// The open device, or the mode choice in use.
    pub current: bool,
    pub disabled: bool,
    /// What picking the row does; `None` for headers and "No devices".
    pub pick: Option<Pick>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Label {
    /// Shown as is: a device's (numbered) name or a mode's size.
    Plain(String),
    /// "No devices", the only row of an empty device menu.
    NoDevices,
    /// The header of the automatic modes.
    Automatic,
    /// The header of the native modes.
    Modes,
    /// The name of an automatic choice ("Auto max FPS").
    Auto(ModeChoice),
}

impl Label {
    pub fn is_header(&self) -> bool {
        matches!(self, Self::Automatic | Self::Modes)
    }
}

/// A detail line: the mode's size, after the automatic choice's name when it is one
/// ("Auto max resolution · 1920 × 1080"); the rate tag follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub automatic: Option<ModeChoice>,
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Device(String),
    Mode(ModeChoice),
}

/// The device menu: each device with the mode it will open in (its stored choice, else its
/// default) and that mode's tags, the open one marked; one disabled "No devices" row when the
/// list is empty, never an empty menu.
pub fn device_items(devices: &[Device], open: Option<&str>, settings: &Settings) -> Vec<Item> {
    if devices.is_empty() {
        return vec![Item {
            text: Label::NoDevices,
            detail: None,
            rate: None,
            tags: None,
            current: false,
            disabled: true,
            pick: None,
        }];
    }
    devices
        .iter()
        .map(|device| {
            let stored = settings.device(&device.id).map(|c| c.mode.as_str());
            device_item(device, stored, open == Some(device.id.as_str()))
        })
        .collect()
}

/// A device's row: its name, the mode it opens in from `stored` (else its default) and that
/// mode's tags (the device menu's, and the Record panel's device rows, recording FR-007).
pub fn device_item(device: &Device, stored: Option<&str>, current: bool) -> Item {
    let choice = mode_choice(device, stored);
    let mode = mode::resolve(&choice, &device.modes, device.signal);
    Item {
        text: Label::Plain(device.name.clone()),
        detail: mode.as_ref().map(|m| Detail {
            automatic: choice.is_automatic().then(|| choice.clone()),
            mode: m.size_text(),
        }),
        rate: mode.as_ref().map(|m| mode::rate_text(m.fps)),
        tags: mode.as_ref().map(Mode::tags),
        current,
        disabled: false,
        pick: Some(Pick::Device(device.id.clone())),
    }
}

/// The mode menu of a device: the **Automatic** header and the automatic choices it shows (no
/// two resolving to the same mode) with their resolved mode as detail, then the **Modes** header
/// and each native mode, largest first, each with its tags; `choice` marked. An automatic choice
/// hidden as a duplicate marks the shown one that opens the same mode.
pub fn mode_items(device: &Device, choice: &ModeChoice) -> Vec<Item> {
    let header = |text| Item {
        text,
        detail: None,
        rate: None,
        tags: None,
        current: false,
        disabled: false,
        pick: None,
    };
    let mut items = Vec::new();
    let automatic = mode::shown_automatic(&device.modes, device.signal);
    if !automatic.is_empty() {
        items.push(header(Label::Automatic));
    }
    for (auto, resolved) in &automatic {
        items.push(Item {
            text: Label::Auto(auto.clone()),
            detail: Some(Detail {
                automatic: None,
                mode: resolved.size_text(),
            }),
            rate: Some(mode::rate_text(resolved.fps)),
            tags: Some(resolved.tags()),
            current: false,
            disabled: false,
            pick: Some(Pick::Mode(auto.clone())),
        });
    }
    if !device.modes.is_empty() {
        items.push(header(Label::Modes));
    }
    for native in &device.modes {
        items.push(Item {
            text: Label::Plain(native.size_text()),
            detail: None,
            rate: Some(mode::rate_text(native.fps)),
            tags: Some(native.tags()),
            current: false,
            disabled: false,
            pick: Some(Pick::Mode(ModeChoice::manual(native))),
        });
    }
    let resolved = mode::resolve(choice, &device.modes, device.signal);
    let opens = |item: &Item| match &item.pick {
        Some(Pick::Mode(c)) if c.is_automatic() == choice.is_automatic() => {
            resolved.is_some() && mode::resolve(c, &device.modes, device.signal) == resolved
        }
        _ => false,
    };
    let marked = items
        .iter()
        .position(|i| i.pick.as_ref() == Some(&Pick::Mode(choice.clone())))
        .or_else(|| items.iter().position(opens));
    if let Some(index) = marked {
        items[index].current = true;
    }
    items
}

/// A device's stored color choices for the preview; Auto when it has none.
fn stored_color(settings: &Settings, id: &str) -> ColorChoice {
    let stored = settings.device(id);
    color_choice(stored, stored.map(|c| c.color_range).unwrap_or_default())
}

/// The colors a device opens with: `range`, its preview's or its recording's, and its one stored
/// standard (compatibility FR-013).
pub fn color_choice(stored: Option<&DeviceChoices>, range: ColorRange) -> ColorChoice {
    ColorChoice {
        range: range_choice(range),
        standard: standard_choice(stored.map(|c| c.color_standard).unwrap_or_default()),
    }
}

pub fn standard_choice(stored: ColorStandard) -> StandardChoice {
    match stored {
        ColorStandard::Auto => StandardChoice::Auto,
        ColorStandard::Bt601 => StandardChoice::Bt601,
        ColorStandard::Bt709 => StandardChoice::Bt709,
    }
}

/// A color standard choice as stored.
pub fn color_standard(choice: StandardChoice) -> ColorStandard {
    match choice {
        StandardChoice::Auto => ColorStandard::Auto,
        StandardChoice::Bt601 => ColorStandard::Bt601,
        StandardChoice::Bt709 => ColorStandard::Bt709,
    }
}

pub fn range_choice(stored: ColorRange) -> RangeChoice {
    match stored {
        ColorRange::Auto => RangeChoice::Auto,
        ColorRange::Full => RangeChoice::Full,
        ColorRange::Limited => RangeChoice::Limited,
    }
}

/// A color range choice as stored.
pub fn color_range(choice: RangeChoice) -> ColorRange {
    match choice {
        RangeChoice::Auto => ColorRange::Auto,
        RangeChoice::Full => ColorRange::Full,
        RangeChoice::Limited => ColorRange::Limited,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use capture::mode::Format;

    fn mode(width: u32, height: u32, fps: i32) -> Mode {
        Mode {
            width,
            height,
            fps: (fps, 1),
            format: Format::Nv12,
            manual_only: false,
        }
    }

    fn card() -> Device {
        Device::described(
            "card",
            "ezcap Live GAMER ULTRA",
            vec![mode(1920, 1080, 120), mode(1920, 1080, 60), mode(1280, 720, 60)],
        )
    }

    fn webcam() -> Device {
        Device::described(
            "cam",
            "HD Pro Webcam C920",
            vec![mode(1920, 1080, 30), mode(640, 480, 30)],
        )
    }

    fn listed(devices: Vec<Device>) -> Event {
        Event::Monitor(MonitorEvent::Listed(devices))
    }

    fn first_frame(session: u64) -> Event {
        Event::Session {
            session,
            event: SessionEvent::FirstFrame,
        }
    }

    /// The (device id, mode, session) of the commands' Open, if any.
    fn opened(commands: &[Command]) -> Option<(String, Mode, u64)> {
        commands.iter().find_map(|c| match c {
            Command::Open {
                device, mode, session, ..
            } => Some((device.id.clone(), mode.clone(), *session)),
            _ => None,
        })
    }

    fn has(commands: &[Command], f: impl Fn(&Command) -> bool) -> bool {
        commands.iter().any(f)
    }

    fn closes(commands: &[Command]) -> bool {
        has(commands, |c| matches!(c, Command::Close))
    }

    fn saves(commands: &[Command]) -> bool {
        has(commands, |c| matches!(c, Command::SaveChoice { .. }))
    }

    #[test]
    fn start_without_devices_then_one_is_added() {
        let settings = Settings::default();
        let mut p = Machine::new();
        assert_eq!(p.state(), PreviewState::NoSource);
        let out = p.handle(listed(vec![]), &settings);
        assert_eq!(p.state(), PreviewState::NoDevices);
        assert!(has(&out, |c| matches!(c, Command::ShowState)));
        assert!(opened(&out).is_none());

        let out = p.handle(Event::Monitor(MonitorEvent::Added(card())), &settings);
        assert_eq!(opened(&out).map(|o| o.0).as_deref(), Some("card"));
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
    }

    #[test]
    fn start_opens_the_start_order_device_in_the_default_mode() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let out = p.handle(listed(vec![webcam(), card()]), &settings);
        let (id, mode, session) = opened(&out).unwrap();
        assert_eq!(id, "card");
        // No stored choice: 1080p near 60 (FR-008).
        assert_eq!(mode, self::mode(1920, 1080, 60));
        assert_eq!(p.session(), Some(session));
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
    }

    #[test]
    fn start_uses_the_last_device_and_its_stored_mode_and_range() {
        let mut settings = Settings::default();
        settings.preview.device = Some("cam".into());
        let entry = settings.touch_device("cam", "HD Pro Webcam C920");
        entry.mode = "640x480@30".into();
        entry.color_range = ColorRange::Full;
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card(), webcam()]), &settings);
        let Some(Command::Open {
            device, mode, color, ..
        }) = out.iter().find(|c| matches!(c, Command::Open { .. }))
        else {
            panic!("no open: {out:?}");
        };
        assert_eq!(device.id, "cam");
        assert_eq!(*mode, self::mode(640, 480, 30));
        assert_eq!(color.range, RangeChoice::Full);
    }

    #[test]
    fn unknown_or_missing_stored_mode_opens_the_default() {
        let device = card();
        // FR-008: 1080p near 60, not Auto max FPS (1080p120).
        let default = Some(mode(1920, 1080, 60));
        assert_eq!(mode_to_open(&device, None), default);
        assert_eq!(mode_to_open(&device, Some("rubbish")), default);
        assert_eq!(mode_to_open(&device, Some("3840x2160@60")), default);
        assert_eq!(mode_to_open(&device, Some("1280x720@60")), Some(mode(1280, 720, 60)));
        assert_eq!(
            mode_to_open(&device, Some("auto-max-resolution")),
            Some(mode(1920, 1080, 60))
        );
        assert_eq!(mode_to_open(&Device::described("x", "Empty", vec![]), None), None);
    }

    #[test]
    fn first_frame_plays_and_a_fallback_is_not_saved() {
        let mut settings = Settings::default();
        settings.preview.device = Some("gone".into());
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card()]), &settings);
        let session = opened(&out).unwrap().2;
        let out = p.handle(first_frame(session), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
        assert!(!saves(&out));
    }

    #[test]
    fn a_user_choice_is_saved_when_it_plays() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card(), webcam()]), &settings);
        let out = p.handle(Event::ChooseDevice("cam".into()), &settings);
        let (id, _, session) = opened(&out).unwrap();
        assert_eq!(id, "cam");
        assert!(!saves(&out));
        let out = p.handle(first_frame(session), &settings);
        let saved = out.iter().find_map(|c| match c {
            Command::SaveChoice { id, name } => Some((id.clone(), name.clone())),
            _ => None,
        });
        assert_eq!(saved, Some(("cam".into(), "HD Pro Webcam C920".into())));
        // Only once.
        let again = p.handle(first_frame(session), &settings);
        assert!(!saves(&again));
    }

    #[test]
    fn choosing_the_open_device_again_does_not_reopen_it() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card(), webcam()]), &settings);
        let session = opened(&out).unwrap().2;
        let out = p.handle(Event::ChooseDevice("card".into()), &settings);
        assert!(opened(&out).is_none() && !closes(&out), "{out:?}");
        assert_eq!(p.session(), Some(session));
    }

    #[test]
    fn menus_follow_the_devices_and_the_open_one() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let (devices, modes) = p.menus(&settings);
        assert_eq!(devices[0].text, Label::NoDevices);
        assert!(modes.is_empty(), "no mode menu without an open device");

        p.handle(listed(vec![card(), webcam()]), &settings);
        let (devices, modes) = p.menus(&settings);
        assert_eq!(current(&devices), [&Label::Plain("ezcap Live GAMER ULTRA".into())]);
        assert_eq!(modes, mode_items(&card(), &mode_choice(&card(), None)));

        // A device that leaves is gone from the menu at once (spec edge case).
        p.handle(Event::Monitor(MonitorEvent::Removed("cam".into())), &settings);
        assert_eq!(p.menus(&settings).0.len(), 1);
        p.handle(Event::Monitor(MonitorEvent::Removed("card".into())), &settings);
        let (devices, modes) = p.menus(&settings);
        assert_eq!(devices[0].text, Label::NoDevices);
        assert!(modes.is_empty());
    }

    #[test]
    fn a_monitor_started_again_keeps_waiting_for_the_disconnected_device() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::Monitor(MonitorEvent::Removed("card".into())), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        // Camera access back: the new monitor lists nothing.
        p.handle(listed(vec![]), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        // Its list has the card again: it reopens in the same mode.
        let out = p.handle(listed(vec![card()]), &settings);
        assert_eq!(opened(&out).unwrap().1, mode(1280, 720, 60));
    }

    #[test]
    fn access_turned_back_on_reopens_the_blocked_device_once() {
        let settings = Settings::default();
        let mut p = with_access(Access::Allowed);
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.set_access(Access::Denied);
        p.handle(error(session, DeviceError::Blocked { node: None }), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        assert!(p.watches_access() && !p.waiting());
        assert!(p.handle(Event::AccessCheck, &settings).is_empty(), "still off");
        p.set_access(Access::Allowed);
        let (_, mode, again) = opened(&p.handle(Event::AccessCheck, &settings)).unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        // It fails again with access on: no reopen loop, Try again stays.
        p.handle(error(again, DeviceError::Blocked { node: None }), &settings);
        assert!(opened(&p.handle(Event::AccessCheck, &settings)).is_none());
        assert!(opened(&p.handle(Event::TryAgain, &settings)).is_some());
        // Unknown access never reopens by itself; a Linux node is not watched.
        let mut p = with_access(Access::Denied);
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(error(session, DeviceError::Blocked { node: None }), &settings);
        p.set_access(Access::Unknown);
        assert!(opened(&p.handle(Event::AccessCheck, &settings)).is_none());
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(
            error(
                session,
                DeviceError::Blocked {
                    node: Some("/dev/video0".into()),
                },
            ),
            &settings,
        );
        assert!(!p.watches_access());
    }

    #[test]
    fn access_turned_off_while_disconnected_is_blocked_until_back() {
        let settings = Settings::default();
        let mut p = with_access(Access::Allowed);
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        p.set_access(Access::Denied);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        // Back on, the device still out: the wait shows again.
        p.set_access(Access::Allowed);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        // Off again, then back on with the device plugged in meanwhile: the new monitor lists it
        // and it reopens in the same mode.
        p.set_access(Access::Denied);
        p.handle(relisted(vec![], true), &settings);
        p.set_access(Access::Allowed);
        let out = p.handle(listed(vec![card()]), &settings);
        assert_eq!(opened(&out).unwrap().1, mode(1280, 720, 60));
    }

    #[test]
    fn an_error_state_keeps_its_device_in_the_menus() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card(), webcam()]);
        p.handle(error(session, DeviceError::NoSignal), &settings);
        assert_eq!(p.state(), PreviewState::NoSignal("card".into()));
        let (devices, modes) = p.menus(&settings);
        assert_eq!(current(&devices), [&Label::Plain("ezcap Live GAMER ULTRA".into())]);
        assert!(
            !modes.is_empty() && p.modes_reachable(),
            "no signal keeps the mode menu"
        );
        // Gone from the list: still named, but no modes to pick.
        p.handle(relisted(vec![webcam()], false), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(p.menus(&settings).1.is_empty() && !p.modes_reachable());
        assert_eq!(p.missing_name().as_deref(), Some("ezcap Live GAMER ULTRA"));
        assert!(current(&p.menus(&settings).0).is_empty(), "not offered in the menu");
        // Back: opened again, listed, no longer missing.
        p.handle(added(card()), &settings);
        assert_eq!(p.missing_name(), None);
    }

    #[test]
    fn a_mode_picked_in_an_error_state_opens_it() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(error(session, DeviceError::NoSignal), &settings);
        let out = p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings);
        let (id, mode, new) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1920, 1080, 60)));
        assert!(new > session);
        assert!(
            out.iter()
                .any(|c| matches!(c, Command::SaveMode { choice: c, .. } if *c == choice("1920x1080@60"))),
            "{out:?}"
        );
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
    }

    #[test]
    fn a_session_error_fails_and_try_again_reopens() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card()]), &settings);
        let session = opened(&out).unwrap().2;
        let out = p.handle(
            Event::Session {
                session,
                event: SessionEvent::Error(Failure::now(DeviceError::Failed("boom".into()), true)),
            },
            &settings,
        );
        assert!(closes(&out));
        assert_eq!(p.state(), PreviewState::Failed("card".into()));
        assert_eq!(p.session(), None);

        let out = p.handle(Event::TryAgain, &settings);
        let (id, _, new_session) = opened(&out).unwrap();
        assert_eq!(id, "card");
        assert!(new_session > session);
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
    }

    #[test]
    fn a_try_opens_only_the_device_the_preview_reconnects_to() {
        let settings = Settings::default();
        let tried = |p: &mut Machine, id: &str| opened(&p.handle(Event::TryDevice(id.into()), &settings));
        let failed = || {
            let mut p = Machine::new();
            let session = playing_720(&mut p, &settings, vec![card(), webcam()]);
            p.handle(error(session, DeviceError::Failed("boom".into())), &settings);
            assert_eq!(p.state(), reconnecting());
            p
        };
        let mut p = failed();
        assert_eq!(tried(&mut p, "cam"), None, "another device");
        let (id, mode, session) = tried(&mut p, "card").unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
        assert_eq!(p.state(), reconnecting(), "no flicker to Opening");
        assert_eq!(tried(&mut p, "card"), None, "on its way");
        // It fails: the next one, in the same mode, until the device plays.
        p.handle(not_opened(session, DeviceError::Failed("boom".into())), &settings);
        assert_eq!(p.state(), reconnecting());
        let (_, mode, session) = tried(&mut p, "card").unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        let out = p.handle(first_frame(session), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
        assert!(!stops_waiting(&out));

        for event in [
            Event::Hidden,
            Event::HidePreview,
            Event::ChooseDevice("cam".into()),
            removed("card"),
        ] {
            for on_its_way in [false, true] {
                let mut p = failed();
                if on_its_way {
                    tried(&mut p, "card").unwrap();
                }
                let out = p.handle(event.clone(), &settings);
                assert!(stops_waiting(&out), "{event:?}");
                assert_eq!(tried(&mut p, "card"), None, "{event:?}");
            }
        }
        // In use, blocked and no signal have their own rules (FR-005).
        for reason in [
            DeviceError::InUse,
            DeviceError::Blocked { node: None },
            DeviceError::NoSignal,
        ] {
            let mut p = Machine::new();
            let session = playing_720(&mut p, &settings, vec![card()]);
            p.handle(error(session, reason.clone()), &settings);
            assert_eq!(tried(&mut p, "card"), None, "{reason:?}");
        }
    }

    fn reconnecting() -> PreviewState {
        PreviewState::Reconnecting("card".into())
    }

    /// The card in 1280 × 720 failed while it played.
    fn reconnecting_720(settings: &Settings) -> Machine {
        let mut p = Machine::new();
        let session = playing_720(&mut p, settings, vec![card(), webcam()]);
        p.handle(error(session, DeviceError::Failed("boom".into())), settings);
        assert_eq!(p.state(), reconnecting());
        p
    }

    fn stops_waiting(commands: &[Command]) -> bool {
        has(commands, |c| matches!(c, Command::StopWaiting(id) if id == "card"))
    }

    /// A session that failed before a first frame.
    fn not_opened(session: u64, error: DeviceError) -> Event {
        Event::Session {
            session,
            event: SessionEvent::Error(Failure::now(error, false)),
        }
    }

    #[test]
    fn a_try_that_finds_another_state_ends_the_reconnection() {
        let settings = Settings::default();
        for (reason, state) in [
            (DeviceError::InUse, PreviewState::InUse("card".into())),
            (DeviceError::Blocked { node: None }, blocked(Some("card"), None)),
            (DeviceError::Gone, PreviewState::Disconnected("card".into())),
            (DeviceError::NoSignal, PreviewState::NoSignal("card".into())),
        ] {
            let mut p = reconnecting_720(&settings);
            let session = opened(&p.handle(Event::TryDevice("card".into()), &settings)).unwrap().2;
            let out = p.handle(not_opened(session, reason.clone()), &settings);
            assert_eq!(p.state(), state, "{reason:?}");
            assert!(stops_waiting(&out), "{reason:?}");
        }
    }

    #[test]
    fn a_device_that_leaves_while_reconnecting_disconnects_and_reopens_on_its_return() {
        let settings = Settings::default();
        for event in [removed("card"), relisted(vec![webcam()], false)] {
            let mut p = reconnecting_720(&settings);
            p.handle(event, &settings);
            assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
            let (_, mode, _) = opened(&p.handle(added(card()), &settings)).unwrap();
            assert_eq!(mode, self::mode(1280, 720, 60));
        }
    }

    #[test]
    fn the_preview_gives_up_and_joins_the_device_back_for_a_recording() {
        let settings = Settings::default();
        let gave_up = || Event::GaveUp("card".into());
        let back = |p: &mut Machine, id: &str| opened(&p.handle(Event::DeviceBack(id.into()), &settings));
        let mut p = reconnecting_720(&settings);
        p.handle(Event::GaveUp("cam".into()), &settings);
        assert_eq!(p.state(), reconnecting());
        p.handle(gave_up(), &settings);
        assert_eq!(p.state(), PreviewState::Failed("card".into()));
        assert!(opened(&p.handle(Event::TryDevice("card".into()), &settings)).is_none());
        assert_eq!(back(&mut p, "cam"), None);
        let (_, mode, session) = back(&mut p, "card").unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        p.handle(first_frame(session), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
        assert_eq!(back(&mut p, "card"), None, "it plays");

        // Found in use: the preview stopped, and joins all the same.
        let mut p = reconnecting_720(&settings);
        let session = opened(&p.handle(Event::TryDevice("card".into()), &settings)).unwrap().2;
        p.handle(not_opened(session, DeviceError::InUse), &settings);
        assert!(back(&mut p, "card").is_some());

        // Not in the tray, nor hidden, nor for a device the user left.
        for event in [Event::Hidden, Event::HidePreview, Event::ChooseDevice("cam".into())] {
            let mut p = reconnecting_720(&settings);
            p.handle(gave_up(), &settings);
            p.handle(event.clone(), &settings);
            assert_eq!(back(&mut p, "card"), None, "{event:?}");
        }

        // A try on its way when the time is over may still bring the picture.
        let mut p = reconnecting_720(&settings);
        let session = opened(&p.handle(Event::TryDevice("card".into()), &settings)).unwrap().2;
        p.handle(gave_up(), &settings);
        assert_eq!(p.state(), PreviewState::Failed("card".into()));
        p.handle(first_frame(session), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
        // Or fail, with no more tries.
        let mut p = reconnecting_720(&settings);
        let session = opened(&p.handle(Event::TryDevice("card".into()), &settings)).unwrap().2;
        p.handle(gave_up(), &settings);
        p.handle(not_opened(session, DeviceError::Failed("boom".into())), &settings);
        assert_eq!(p.state(), PreviewState::Failed("card".into()));
    }

    #[test]
    fn try_again_or_the_same_choice_while_reconnecting_asks_for_the_next_try() {
        let settings = Settings::default();
        for event in [Event::TryAgain, Event::ChooseDevice("card".into())] {
            let mut p = reconnecting_720(&settings);
            let out = p.handle(event, &settings);
            assert_eq!(out, [Command::TryNow("card".into())]);
            assert_eq!(p.state(), reconnecting());
        }
    }

    #[test]
    fn another_mode_ends_the_reconnection_and_the_same_one_does_not() {
        let settings = Settings::default();
        let mut p = reconnecting_720(&settings);
        let out = p.handle(Event::ChooseMode(choice("1280x720@60")), &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), reconnecting());
        let out = p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings);
        assert_eq!(opened(&out).unwrap().1, mode(1920, 1080, 60));
        assert!(stops_waiting(&out));
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
    }

    #[test]
    fn a_reconnecting_device_opens_again_from_the_tray_a_hide_and_a_wake() {
        let settings = Settings::default();
        for on_its_way in [false, true] {
            for (away, back) in [
                (Some(Event::Hidden), Event::Shown),
                (Some(Event::HidePreview), Event::ShowPreview),
                (None, Event::Resumed),
            ] {
                let mut p = reconnecting_720(&settings);
                if on_its_way {
                    p.handle(Event::TryDevice("card".into()), &settings);
                }
                if let Some(away) = away {
                    assert!(opened(&p.handle(away, &settings)).is_none());
                    assert_eq!(p.session(), None);
                }
                let (_, mode, session) = opened(&p.handle(back.clone(), &settings)).unwrap();
                assert_eq!(mode, self::mode(1280, 720, 60));
                assert_eq!(p.state(), PreviewState::Opening("card".into()));
                p.handle(not_opened(session, DeviceError::Failed("x".into())), &settings);
                // The 30 s after a wake keep their own rule (device preview FR-014).
                let state = if back == Event::Resumed {
                    PreviewState::Disconnected("card".into())
                } else {
                    PreviewState::Failed("card".into())
                };
                assert_eq!(p.state(), state, "{back:?}");
            }
        }
    }

    fn error(session: u64, error: DeviceError) -> Event {
        Event::Session {
            session,
            event: SessionEvent::Error(Failure::now(error, true)),
        }
    }

    fn added(device: Device) -> Event {
        Event::Monitor(MonitorEvent::Added(device))
    }

    fn removed(id: &str) -> Event {
        Event::Monitor(MonitorEvent::Removed(id.into()))
    }

    fn relisted(devices: Vec<Device>, timer: bool) -> Event {
        Event::Relisted { devices, timer }
    }

    fn blocked(device: Option<&str>, node: Option<&str>) -> PreviewState {
        PreviewState::Blocked {
            device: device.map(Into::into),
            node: node.map(Into::into),
        }
    }

    /// A preview whose camera access reads `access` (changed with `set_access`).
    fn with_access(access: Access) -> Machine {
        let mut p = Machine::new();
        p.set_access(access);
        p
    }

    /// The card playing in 1280 × 720 (not its default mode); returns its session.
    fn playing_720(p: &mut Machine, settings: &Settings, devices: Vec<Device>) -> u64 {
        p.handle(listed(devices), settings);
        let session = opened(&p.handle(Event::ChooseMode(choice("1280x720@60")), settings))
            .unwrap()
            .2;
        p.handle(first_frame(session), settings);
        assert_eq!(p.state(), PreviewState::Playing);
        session
    }

    #[test]
    fn each_session_error_shows_its_state_and_asks_for_the_list() {
        let cases = [
            (DeviceError::InUse, PreviewState::InUse("card".into())),
            (
                DeviceError::Blocked {
                    node: Some("/dev/video0".into()),
                },
                blocked(Some("card"), Some("/dev/video0")),
            ),
            (DeviceError::Blocked { node: None }, blocked(Some("card"), None)),
            (DeviceError::Gone, PreviewState::Disconnected("card".into())),
            (DeviceError::NoSignal, PreviewState::NoSignal("card".into())),
            (DeviceError::Failed("boom".into()), PreviewState::Failed("card".into())),
        ];
        for (err, state) in cases {
            let settings = Settings::default();
            let mut p = Machine::new();
            let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
            let out = p.handle(error(session, err.clone()), &settings);
            assert_eq!(p.state(), state, "{err:?}");
            assert!(closes(&out), "{err:?}");
            assert!(has(&out, |c| matches!(c, Command::Relist)), "{err:?}");
            assert!(has(&out, |c| matches!(c, Command::ShowState)), "{err:?}");
            if err == DeviceError::NoSignal {
                // Opened again at once (hardening FR-002).
                let (_, _, new) = opened(&out).unwrap();
                assert_eq!(p.session(), Some(new));
            } else {
                assert_eq!(p.session(), None);
            }
        }
    }

    #[test]
    fn try_again_reopens_in_the_same_mode() {
        for err in [
            DeviceError::InUse,
            DeviceError::NoSignal,
            DeviceError::Blocked { node: None },
            DeviceError::Failed("x".into()),
        ] {
            let settings = Settings::default();
            let mut p = Machine::new();
            let session = playing_720(&mut p, &settings, vec![card()]);
            p.handle(error(session, err.clone()), &settings);
            // Failed: once the tries are over.
            p.handle(Event::GaveUp("card".into()), &settings);
            let (id, mode, new) = opened(&p.handle(Event::TryAgain, &settings)).unwrap();
            assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)), "{err:?}");
            assert!(new > session);
            assert_eq!(p.state(), PreviewState::Opening("card".into()));
        }
    }

    /// NVIDIA Broadcast's camera lists 12 sizes and takes only the one it has (compatibility FR-011).
    #[test]
    fn try_again_follows_a_device_that_changed_its_format() {
        let in_format = |width, height| Device {
            signal: Some(capture::mode::Signal {
                width,
                height,
                fps: (60, 1),
            }),
            ..card()
        };
        let mut settings = Settings::default();
        let run = |settings: &Settings| {
            let mut p = Machine::new();
            let (_, first, session) = opened(&p.handle(listed(vec![in_format(1920, 1080)]), settings)).unwrap();
            p.handle(error(session, DeviceError::Failed("x".into())), settings);
            p.handle(relisted(vec![in_format(1280, 720)], false), settings);
            (first, opened(&p.handle(Event::TryAgain, settings)).unwrap().1)
        };
        assert_eq!(run(&settings), (mode(1920, 1080, 60), mode(1280, 720, 60)));
        // One chosen by hand stays.
        settings.touch_device("card", "Card").mode = "1920x1080@120".into();
        assert_eq!(run(&settings), (mode(1920, 1080, 120), mode(1920, 1080, 120)));
    }

    #[test]
    fn no_signal_opens_the_device_again_until_frames_come() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        let out = p.handle(error(session, DeviceError::NoSignal), &settings);
        let (id, mode, retry) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
        assert!(retry > session);
        assert_eq!(
            p.state(),
            PreviewState::NoSignal("card".into()),
            "no flicker to Opening"
        );
        // Its own No signal: again, in the same mode.
        let out = p.handle(error(retry, DeviceError::NoSignal), &settings);
        let (_, mode, next) = opened(&out).unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        assert!(next > retry);
        assert_eq!(p.state(), PreviewState::NoSignal("card".into()));
        // Frames: the picture is back.
        p.handle(first_frame(next), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
    }

    #[test]
    fn another_failure_after_no_signal_reconnects() {
        // Source fixes FR-001: not Failed, which waits for a click.
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        let out = p.handle(error(session, DeviceError::NoSignal), &settings);
        let (_, _, retry) = opened(&out).unwrap();
        p.handle(error(retry, DeviceError::Failed("open".into())), &settings);
        assert_eq!(p.state(), PreviewState::Reconnecting("card".into()));
    }

    #[test]
    fn no_signal_of_a_device_that_left_or_of_a_hidden_preview_opens_nothing() {
        let settings = Settings::default();
        // Not listed any more: nothing to open; the list read then says Disconnected.
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        let out = p.handle(error(session, DeviceError::NoSignal), &settings);
        assert!(opened(&out).is_none());
        // In the tray: nothing opens until shown.
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::Hidden, &settings);
        assert!(opened(&p.handle(error(session, DeviceError::NoSignal), &settings)).is_none());
    }

    #[test]
    fn try_again_keeps_a_user_choice_to_save() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card(), webcam()]), &settings);
        let session = opened(&p.handle(Event::ChooseDevice("cam".into()), &settings))
            .unwrap()
            .2;
        p.handle(error(session, DeviceError::InUse), &settings);
        let session = opened(&p.handle(Event::TryAgain, &settings)).unwrap().2;
        assert!(saves(&p.handle(first_frame(session), &settings)));
    }

    #[test]
    fn try_again_does_nothing_where_not_offered() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![]), &settings);
        assert!(p.handle(Event::TryAgain, &settings).is_empty());
        let session = opened(&p.handle(added(card()), &settings)).unwrap().2;
        assert!(p.handle(Event::TryAgain, &settings).is_empty(), "opening");
        p.handle(first_frame(session), &settings);
        assert!(p.handle(Event::TryAgain, &settings).is_empty(), "playing");
        p.handle(removed("card"), &settings);
        p.handle(added(webcam()), &settings);
        assert!(p.handle(Event::TryAgain, &settings).is_empty(), "disconnected");
    }

    #[test]
    fn try_again_on_a_device_no_longer_listed_disconnects() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(error(session, DeviceError::Failed("x".into())), &settings);
        // The re-read after the error no longer lists it.
        p.handle(relisted(vec![webcam()], false), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(opened(&p.handle(Event::TryAgain, &settings)).is_none());
    }

    #[test]
    fn disconnected_reopens_the_same_device_in_the_same_mode() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card(), webcam()]);
        let out = p.handle(removed("card"), &settings);
        assert!(closes(&out));
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(p.waiting());
        // Another device plugged in meanwhile only appears in the menu (spec edge case).
        p.handle(removed("cam"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        let out = p.handle(added(webcam()), &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.menus(&settings).0.len(), 1);
        let (id, mode, new) = opened(&p.handle(added(card()), &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
        assert!(new > session);
        assert!(!p.waiting());
    }

    #[test]
    fn a_device_that_comes_back_without_the_mode_opens_its_stored_choice() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        let back = Device::described("card", "ezcap Live GAMER ULTRA", vec![mode(1920, 1080, 60)]);
        assert_eq!(
            opened(&p.handle(added(back), &settings)).unwrap().1,
            mode(1920, 1080, 60)
        );
    }

    #[test]
    fn gone_waits_and_the_user_can_pick_another_device() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(error(session, DeviceError::Gone), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        let (id, ..) = opened(&p.handle(Event::ChooseDevice("cam".into()), &settings)).unwrap();
        assert_eq!(id, "cam");
        // No longer waited for: its return does not switch.
        p.handle(removed("card"), &settings);
        assert!(opened(&p.handle(added(card()), &settings)).is_none());
    }

    #[test]
    fn the_re_read_adds_and_removes_what_the_monitor_missed() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![]), &settings);
        assert!(p.waiting());
        // A missed add while waiting with no devices: the start device opens.
        let out = p.handle(relisted(vec![card()], true), &settings);
        assert_eq!(opened(&out).map(|o| o.0).as_deref(), Some("card"));
        let session = p.session().unwrap();
        p.handle(first_frame(session), &settings);
        // A missed remove of the open device disconnects.
        let out = p.handle(relisted(vec![webcam()], false), &settings);
        assert!(closes(&out));
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert_eq!(p.devices().len(), 1);
        // The same list again changes nothing.
        assert!(p.handle(relisted(vec![webcam()], true), &settings).is_empty());
        // Its return through a re-read reopens it.
        let out = p.handle(relisted(vec![webcam(), card()], true), &settings);
        assert_eq!(opened(&out).map(|o| o.0).as_deref(), Some("card"));
    }

    #[test]
    fn a_device_of_an_error_state_that_leaves_disconnects() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(error(session, DeviceError::InUse), &settings);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(opened(&p.handle(added(card()), &settings)).is_some());
    }

    #[test]
    fn no_devices_with_camera_access_denied_is_blocked() {
        let settings = Settings::default();
        let mut p = with_access(Access::Denied);
        p.handle(listed(vec![]), &settings);
        assert_eq!(p.state(), blocked(None, None));
        assert!(p.waiting());
        // Still denied: Try again stays Blocked.
        let out = p.handle(Event::TryAgain, &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), blocked(None, None));
        // Allowed again, still nothing listed: the re-read shows No devices.
        p.set_access(Access::Allowed);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), PreviewState::NoDevices);
        p.set_access(Access::Denied);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), blocked(None, None));
        // The device listed once allowed opens.
        p.set_access(Access::Allowed);
        assert!(opened(&p.handle(added(card()), &settings)).is_some());
    }

    /// The device as the system names it to a user who may not open it.
    fn refused(device: &Device) -> BlockedCamera {
        BlockedCamera {
            node: "/dev/video0".into(),
            id: device.id.clone(),
            name: device.name.clone(),
        }
    }

    /// Settings whose last used device is the card.
    fn card_used_last() -> Settings {
        let mut settings = Settings::default();
        settings.remember_device("card", "ezcap Live GAMER ULTRA");
        settings
    }

    #[test]
    fn a_device_the_user_may_not_open_is_named_when_no_other_is_listed() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.set_refused(vec![refused(&card())]);
        p.handle(listed(vec![]), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        assert_eq!(p.name("card"), "ezcap Live GAMER ULTRA");
        assert!(p.waiting(), "the list is read again");
        p.handle(Event::TryAgain, &settings);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        // Unplugged: nothing is there.
        p.set_refused(vec![]);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), PreviewState::NoDevices);
        // Plugged in, still not allowed; then allowed: it opens by itself.
        p.set_refused(vec![refused(&card())]);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        p.set_refused(vec![]);
        let out = p.handle(listed(vec![card()]), &settings);
        assert_eq!(opened(&out).unwrap().0, "card");
    }

    #[test]
    fn another_device_opens_over_a_blocked_one_that_is_not_the_last_used() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.set_refused(vec![refused(&card())]);
        assert_eq!(opened(&p.handle(listed(vec![webcam()]), &settings)).unwrap().0, "cam");
        // The same when it comes while the blocked one shows.
        let mut p = Machine::new();
        p.set_refused(vec![refused(&card())]);
        p.handle(listed(vec![]), &settings);
        assert_eq!(opened(&p.handle(added(webcam()), &settings)).unwrap().0, "cam");
    }

    #[test]
    fn the_last_used_device_blocked_is_waited_for_and_opens_once_allowed() {
        let settings = card_used_last();
        let mut p = Machine::new();
        p.set_refused(vec![refused(&webcam()), refused(&card())]);
        assert!(opened(&p.handle(listed(vec![webcam()]), &settings)).is_none());
        assert_eq!(p.state(), blocked(Some("card"), None));
        assert!(p.waiting());
        p.set_refused(vec![]);
        let out = p.handle(listed(vec![webcam(), card()]), &settings);
        assert_eq!(opened(&out).unwrap().0, "card");

        // The user can pick the other one instead.
        let mut p = Machine::new();
        p.set_refused(vec![refused(&card())]);
        p.handle(listed(vec![webcam()]), &settings);
        let out = p.handle(Event::ChooseDevice("cam".into()), &settings);
        assert_eq!(opened(&out).unwrap().0, "cam");

        // Hidden from the start: shown, it is the one waited for.
        let mut p = Machine::starting(true);
        p.set_refused(vec![refused(&card())]);
        p.handle(listed(vec![webcam()]), &settings);
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(opened(&p.handle(Event::ShowPreview, &settings)).is_none());
        assert_eq!(p.state(), blocked(Some("card"), None));
    }

    #[test]
    fn a_device_that_comes_back_blocked_shows_it_and_reopens_in_its_mode_once_allowed() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        p.set_refused(vec![refused(&card())]);
        p.handle(relisted(vec![], true), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        p.set_refused(vec![]);
        let out = p.handle(listed(vec![card()]), &settings);
        assert_eq!(opened(&out).unwrap().1, mode(1280, 720, 60));
    }

    #[test]
    fn a_listed_device_whose_permission_is_taken_away_reopens_once_it_is_back() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
        p.set_refused(vec![refused(&card())]);
        let node = DeviceError::Blocked {
            node: Some("/dev/video0".into()),
        };
        p.handle(error(session, node), &settings);
        assert_eq!(p.state(), blocked(Some("card"), Some("/dev/video0")));
        assert!(p.watches_access());
        assert!(
            opened(&p.handle(Event::AccessCheck, &settings)).is_none(),
            "still refused"
        );
        p.set_refused(vec![]);
        assert_eq!(opened(&p.handle(Event::AccessCheck, &settings)).unwrap().0, "card");
    }

    #[test]
    fn unknown_access_is_not_blocked() {
        let mut p = with_access(Access::Unknown);
        p.handle(listed(vec![]), &Settings::default());
        assert_eq!(p.state(), PreviewState::NoDevices);
    }

    #[test]
    fn access_turned_off_while_playing_is_blocked() {
        let settings = Settings::default();
        // Windows: the session error is mapped to Blocked by the capture crate.
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
        p.handle(first_frame(session), &settings);
        p.handle(error(session, DeviceError::Blocked { node: None }), &settings);
        assert_eq!(p.state(), blocked(Some("card"), None));
        assert!(!p.waiting(), "still listed");

        // The device leaves the list as access goes off: Blocked, not Disconnected, and it opens
        // again when it is listed again.
        let mut p = with_access(Access::Allowed);
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.set_access(Access::Denied);
        let out = p.handle(removed("card"), &settings);
        assert!(closes(&out));
        assert_eq!(p.state(), blocked(Some("card"), None));
        assert!(p.waiting());
        assert!(opened(&p.handle(Event::TryAgain, &settings)).is_none());
        p.set_access(Access::Allowed);
        let (id, mode, new) = opened(&p.handle(added(card()), &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
        assert!(new > session);
    }

    #[test]
    fn errors_after_a_wake_disconnect_and_reopen_once_listed() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        // The wake reopens the device at once.
        let out = p.handle(Event::Resumed, &settings);
        // Open closes the old session first.
        let (_, mode, woke) = opened(&out).unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        assert!(woke > session);
        // Not ready yet: a disconnect, not Failed.
        let out = p.handle(error(woke, DeviceError::Failed("x".into())), &settings);
        assert!(has(&out, |c| matches!(c, Command::Relist)));
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        // The re-read right after the error does not reopen (no loop); the timer's does.
        assert!(opened(&p.handle(relisted(vec![card()], false), &settings)).is_none());
        let again = opened(&p.handle(relisted(vec![card()], true), &settings)).unwrap();
        assert_eq!(again.1, self::mode(1280, 720, 60));
        p.handle(first_frame(again.2), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
        // Playing again: errors map as usual.
        p.handle(error(again.2, DeviceError::Failed("x".into())), &settings);
        assert_eq!(p.state(), reconnecting());
    }

    #[test]
    fn a_device_stuck_after_a_wake_shows_its_error_when_the_time_is_over() {
        for (why, state) in [
            (DeviceError::Failed("x".into()), PreviewState::Failed("card".into())),
            (DeviceError::InUse, PreviewState::InUse("card".into())),
            (DeviceError::NoSignal, PreviewState::NoSignal("card".into())),
        ] {
            let settings = Settings::default();
            let mut p = Machine::new();
            playing_720(&mut p, &settings, vec![card()]);
            let mut session = opened(&p.handle(Event::Resumed, &settings)).unwrap().2;
            // Within the time: tried again each time it is read in the list.
            for _ in 0..3 {
                p.handle(error(session, why.clone()), &settings);
                assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
                session = opened(&p.handle(relisted(vec![card()], true), &settings)).unwrap().2;
            }
            // Over while it opens: the error shows and nothing tries again.
            p.handle(Event::WakeOver, &settings);
            p.handle(error(session, why), &settings);
            assert_eq!(p.state(), state);
            assert!(!p.waiting());
            assert!(opened(&p.handle(relisted(vec![card()], true), &settings)).is_none());
            // Try again opens it; leaving the list and coming back does too.
            let session = opened(&p.handle(Event::TryAgain, &settings)).unwrap().2;
            p.handle(error(session, DeviceError::Failed("x".into())), &settings);
            p.handle(removed("card"), &settings);
            assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
            let (_, mode, _) = opened(&p.handle(added(card()), &settings)).unwrap();
            assert_eq!(mode, self::mode(1280, 720, 60));
        }
    }

    #[test]
    fn a_device_waited_for_when_the_wake_time_is_over_is_tried_once_more() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        let session = opened(&p.handle(Event::Resumed, &settings)).unwrap().2;
        p.handle(error(session, DeviceError::Failed("x".into())), &settings);
        p.handle(Event::WakeOver, &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        let session = opened(&p.handle(relisted(vec![card()], true), &settings)).unwrap().2;
        p.handle(error(session, DeviceError::Failed("x".into())), &settings);
        assert_eq!(p.state(), PreviewState::Failed("card".into()));
    }

    #[test]
    fn an_error_just_before_the_wake_is_noticed_reopens() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(error(session, DeviceError::InUse), &settings);
        assert_eq!(p.state(), PreviewState::InUse("card".into()));
        // The wake is noticed after the error: the device opens again in its mode.
        let (_, mode, woke) = opened(&p.handle(Event::Resumed, &settings)).unwrap();
        assert_eq!(mode, self::mode(1280, 720, 60));
        // Still not ready: a disconnect, reopened by the timer once listed.
        p.handle(error(woke, DeviceError::Failed("x".into())), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(p.waiting());

        // Blocked and Disconnected are left to access and the list.
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(error(session, DeviceError::Blocked { node: None }), &settings);
        assert!(opened(&p.handle(Event::Resumed, &settings)).is_none());
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        assert!(opened(&p.handle(Event::Resumed, &settings)).is_none());
    }

    #[test]
    fn a_wake_with_nothing_open_does_nothing() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![]), &settings);
        assert!(p.handle(Event::Resumed, &settings).is_empty());
        let session = opened(&p.handle(added(card()), &settings)).unwrap().2;
        p.handle(Event::Hidden, &settings);
        assert!(p.handle(Event::Resumed, &settings).is_empty());
        assert!(session > 0);
    }

    #[test]
    fn a_device_that_returns_while_hidden_opens_when_shown() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        p.handle(Event::Hidden, &settings);
        assert!(p.waiting());
        let out = p.handle(added(card()), &settings);
        assert!(opened(&out).is_none(), "nothing opens in the tray");
        assert!(
            !p.waiting(),
            "back in the tray: no 3 s re-read (seen at T046 on CachyOS)"
        );
        let (id, mode, _) = opened(&p.handle(Event::Shown, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));

        // Removed while in the tray: Disconnected, and it opens when shown after it came back.
        p.handle(Event::Hidden, &settings);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(opened(&p.handle(Event::Shown, &settings)).is_none());
        assert!(opened(&p.handle(added(card()), &settings)).is_some());
    }

    #[test]
    fn the_device_showing_would_open_is_known_in_the_tray() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        assert!(p.resting_device().is_none(), "open: the preview's device is `device()`");
        p.handle(Event::Hidden, &settings);
        assert!(p.device().is_none());
        assert!(p.hidden_device().is_none(), "the toolbar's choices are not the tray's");
        assert_eq!(p.resting_device().map(|d| d.id.as_str()), Some("card"));
        p.handle(Event::Shown, &settings);
        assert!(p.resting_device().is_none());
    }

    #[test]
    fn hidden_and_shown_keep_the_mode() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::Hidden, &settings);
        assert_eq!(
            opened(&p.handle(Event::Shown, &settings)).unwrap().1,
            mode(1280, 720, 60)
        );
    }

    #[test]
    fn stale_sessions_are_ignored() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let first = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        let second = opened(&p.handle(Event::ChooseDevice("cam".into()), &settings))
            .unwrap()
            .2;
        assert_ne!(first, second);
        let out = p.handle(first_frame(first), &settings);
        assert!(out.is_empty());
        assert_eq!(p.state(), PreviewState::Opening("cam".into()));
        let out = p.handle(
            Event::Session {
                session: first,
                event: SessionEvent::Error(Failure::now(DeviceError::Gone, true)),
            },
            &settings,
        );
        assert!(out.is_empty());
        assert_eq!(p.state(), PreviewState::Opening("cam".into()));
    }

    #[test]
    fn hidden_to_tray_closes_and_shown_opens_again() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
        p.handle(first_frame(session), &settings);

        let out = p.handle(Event::Hidden, &settings);
        assert!(closes(&out));
        assert_eq!(p.session(), None);
        // Hidden twice does nothing more.
        assert!(p.handle(Event::Hidden, &settings).is_empty());

        let out = p.handle(Event::Shown, &settings);
        let (id, _, new_session) = opened(&out).unwrap();
        assert_eq!(id, "card");
        assert!(new_session > session);
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
        assert!(p.handle(Event::Shown, &settings).is_empty());
    }

    #[test]
    fn a_user_choice_survives_the_tray() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card(), webcam()]), &settings);
        let session = opened(&p.handle(Event::ChooseDevice("cam".into()), &settings))
            .unwrap()
            .2;
        // Hidden before it played: the choice is still saved once it plays after showing.
        p.handle(Event::Hidden, &settings);
        assert!(p.handle(first_frame(session), &settings).is_empty());
        let session = opened(&p.handle(Event::Shown, &settings)).unwrap().2;
        assert!(saves(&p.handle(first_frame(session), &settings)));
    }

    #[test]
    fn removing_the_open_device_disconnects() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card(), webcam()]), &settings);
        let out = p.handle(
            Event::Monitor(MonitorEvent::Removed("webcam-not-open".into())),
            &settings,
        );
        assert!(out.is_empty());
        let out = p.handle(Event::Monitor(MonitorEvent::Removed("card".into())), &settings);
        assert!(closes(&out));
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert_eq!(p.devices().len(), 1);
        // Its name is still known for the state message.
        assert_eq!(p.name("card"), "ezcap Live GAMER ULTRA");
        assert_eq!(p.name("never"), "never");
    }

    #[test]
    fn a_range_choice_applies_and_is_stored_without_reopening() {
        let mut settings = Settings::default();
        settings.touch_device("card", "ezcap Live GAMER ULTRA").color_range = ColorRange::Limited;
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card()]), &settings);
        let session = opened(&out).unwrap().2;
        assert_eq!(p.range(&settings), (RangeChoice::Limited, None));
        let out = p.handle(
            Event::Session {
                session,
                event: SessionEvent::Range(Range::Limited),
            },
            &settings,
        );
        assert!(has(&out, |c| matches!(c, Command::ShowColor)));
        // Named only once video shows (FR-010b).
        assert_eq!(p.range(&settings), (RangeChoice::Limited, None));
        p.handle(first_frame(session), &settings);
        assert_eq!(p.range(&settings), (RangeChoice::Limited, Some(Range::Limited)));

        let out = p.handle(Event::ChooseRange(RangeChoice::Auto), &settings);
        assert!(opened(&out).is_none(), "no reopen");
        assert!(has(&out, |c| matches!(
            c,
            Command::SetColor(ColorChoice {
                range: RangeChoice::Auto,
                ..
            })
        )));
        assert!(has(&out, |c| matches!(
            c,
            Command::SaveRange { id, range: RangeChoice::Auto, .. } if id == "card"
        )));
        assert_eq!(p.range(&settings).0, RangeChoice::Auto);
        // The same choice again does nothing.
        assert!(p.handle(Event::ChooseRange(RangeChoice::Auto), &settings).is_empty());
    }

    #[test]
    fn a_standard_choice_applies_with_the_range_and_is_stored_without_reopening() {
        let mut settings = Settings::default();
        let entry = settings.touch_device("card", "ezcap Live GAMER ULTRA");
        entry.color_range = ColorRange::Limited;
        entry.color_standard = ColorStandard::Bt709;
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card()]), &settings);
        let session = opened(&out).unwrap().2;
        let stored = ColorChoice {
            range: RangeChoice::Limited,
            standard: StandardChoice::Bt709,
        };
        assert!(has(
            &out,
            |c| matches!(c, Command::Open { color, .. } if *color == stored)
        ));
        p.handle(first_frame(session), &settings);

        let out = p.handle(Event::ChooseStandard(StandardChoice::Bt601), &settings);
        assert!(opened(&out).is_none(), "no reopen");
        let chosen = ColorChoice {
            standard: StandardChoice::Bt601,
            ..stored
        };
        assert!(has(&out, |c| *c == Command::SetColor(chosen)));
        assert!(has(&out, |c| matches!(
            c,
            Command::SaveStandard { id, standard: StandardChoice::Bt601, .. } if id == "card"
        )));
        assert!(has(&out, |c| matches!(c, Command::ShowColor)));
        assert_eq!(p.color(&settings), chosen);
        // The same choice again does nothing.
        assert!(
            p.handle(Event::ChooseStandard(StandardChoice::Bt601), &settings)
                .is_empty()
        );
        // The range changes alone: the standard stays.
        p.handle(Event::ChooseRange(RangeChoice::Full), &settings);
        assert_eq!(p.color(&settings).standard, StandardChoice::Bt601);
        // Locked with the range.
        p.set_recorded(Some("card".into()));
        assert!(
            p.handle(Event::ChooseStandard(StandardChoice::Auto), &settings)
                .is_empty()
        );
    }

    #[test]
    fn a_standard_chosen_while_hidden_is_saved_for_that_device() {
        let mut settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::HidePreview, &settings);
        let out = p.handle(Event::ChooseStandard(StandardChoice::Bt601), &settings);
        assert!(!has(&out, |c| matches!(c, Command::Open { .. } | Command::SetColor(_))));
        assert!(has(&out, |c| matches!(
            c,
            Command::SaveStandard { id, standard: StandardChoice::Bt601, .. } if id == "card"
        )));
        settings.touch_device("card", "ezcap Live GAMER ULTRA").color_standard = ColorStandard::Bt601;
        assert_eq!(p.color(&settings).standard, StandardChoice::Bt601);
        assert!(
            p.handle(Event::ChooseStandard(StandardChoice::Bt601), &settings)
                .is_empty()
        );
    }

    #[test]
    fn mode_and_range_are_locked_while_the_device_is_recorded() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(first_frame(session), &settings);
        // Another device recorded: the preview's own stays free.
        p.set_recorded(Some("cam".into()));
        assert!(!p.locked());

        p.set_recorded(Some("card".into()));
        assert!(p.locked());
        assert!(p.handle(Event::ChooseMode(choice("1280x720@60")), &settings).is_empty());
        assert!(p.handle(Event::ChooseRange(RangeChoice::Full), &settings).is_empty());
        assert_eq!(p.session(), Some(session));
        assert_eq!(p.range(&settings).0, RangeChoice::Auto);

        // The device choice stays free; the other device's choices are not locked.
        let cam = opened(&p.handle(Event::ChooseDevice("cam".into()), &settings))
            .unwrap()
            .2;
        assert!(!p.locked());
        assert!(has(&p.handle(Event::ChooseRange(RangeChoice::Full), &settings), |c| {
            matches!(
                c,
                Command::SetColor(ColorChoice {
                    range: RangeChoice::Full,
                    ..
                })
            )
        }));
        assert_eq!(p.session(), Some(cam));

        // Back on the recorded device, then the recording ends: free again.
        p.handle(Event::ChooseDevice("card".into()), &settings);
        assert!(p.locked());
        p.set_recorded(None);
        assert!(!p.locked());
        assert!(opened(&p.handle(Event::ChooseMode(choice("1280x720@60")), &settings)).is_some());
    }

    #[test]
    fn a_hidden_preview_locks_the_recorded_device_it_would_open() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card()]), &settings);
        p.handle(Event::HidePreview, &settings);
        p.set_recorded(Some("card".into()));
        assert!(p.locked());
        assert!(p.handle(Event::ChooseMode(choice("1280x720@60")), &settings).is_empty());
        assert!(p.handle(Event::ChooseRange(RangeChoice::Full), &settings).is_empty());
    }

    #[test]
    fn the_live_locks_its_device_and_the_recording_names_a_shared_lock() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(first_frame(session), &settings);
        p.set_streamed(Some("cam".into()));
        assert_eq!(p.lock(), None);

        p.set_streamed(Some("card".into()));
        assert_eq!(p.lock(), Some(Lock::Live));
        assert!(p.handle(Event::ChooseMode(choice("1280x720@60")), &settings).is_empty());
        assert!(p.handle(Event::ChooseRange(RangeChoice::Full), &settings).is_empty());
        assert_eq!(p.session(), Some(session));

        // Recorded too: the recording's tooltip; it ends, the live's again.
        p.set_recorded(Some("card".into()));
        assert_eq!(p.lock(), Some(Lock::Recording));
        p.set_recorded(None);
        assert_eq!(p.lock(), Some(Lock::Live));
        p.set_streamed(None);
        assert_eq!(p.lock(), None);
        assert!(opened(&p.handle(Event::ChooseMode(choice("1280x720@60")), &settings)).is_some());
    }

    #[test]
    fn a_range_choice_without_a_device_does_nothing() {
        let mut p = Machine::new();
        let settings = Settings::default();
        p.handle(listed(vec![]), &settings);
        assert!(p.handle(Event::ChooseRange(RangeChoice::Full), &settings).is_empty());
        assert_eq!(color_range(RangeChoice::Full), ColorRange::Full);
        assert_eq!(range_choice(color_range(RangeChoice::Limited)), RangeChoice::Limited);
    }

    /// The (id, choice) of the commands' SaveMode, if any.
    fn saved_mode(commands: &[Command]) -> Option<(String, ModeChoice)> {
        commands.iter().find_map(|c| match c {
            Command::SaveMode { id, choice, .. } => Some((id.clone(), choice.clone())),
            _ => None,
        })
    }

    fn choice(text: &str) -> ModeChoice {
        ModeChoice::parse(text).unwrap()
    }

    #[test]
    fn picking_a_device_opens_it_with_its_stored_mode_and_range() {
        let mut settings = Settings::default();
        let entry = settings.touch_device("cam", "HD Pro Webcam C920");
        entry.mode = "640x480@30".into();
        entry.color_range = ColorRange::Limited;
        let mut p = Machine::new();
        p.handle(listed(vec![card(), webcam()]), &settings);
        let out = p.handle(Event::ChooseDevice("cam".into()), &settings);
        let (id, mode, _) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("cam", self::mode(640, 480, 30)));
        assert_eq!(p.range(&settings).0, RangeChoice::Limited);
        assert!(saved_mode(&out).is_none());
        // Without a stored choice: its defaults.
        let out = p.handle(Event::ChooseDevice("card".into()), &settings);
        assert_eq!(opened(&out).unwrap().1, self::mode(1920, 1080, 60));
        assert_eq!(p.range(&settings).0, RangeChoice::Auto);
    }

    #[test]
    fn picking_a_mode_reopens_the_device_and_stores_it() {
        let mut settings = Settings::default();
        let mut p = Machine::new();
        let first = opened(&p.handle(listed(vec![card(), webcam()]), &settings)).unwrap().2;
        p.handle(first_frame(first), &settings);
        let out = p.handle(Event::ChooseMode(choice("1280x720@60")), &settings);
        let (id, mode, session) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
        assert!(session > first);
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
        assert_eq!(saved_mode(&out), Some(("card".into(), choice("1280x720@60"))));
        // A fallback start device is not remembered by picking its mode.
        assert!(!saves(&p.handle(first_frame(session), &settings)));
        assert_eq!(p.state(), PreviewState::Playing);

        // Stored by the app; the mode menu marks it.
        settings.touch_device("card", "ezcap Live GAMER ULTRA").mode = "1280x720@60".into();
        let current = p.menus(&settings).1.into_iter().find(|i| i.current).unwrap();
        assert_eq!(current.pick, Some(Pick::Mode(choice("1280x720@60"))));

        // The same choice again does nothing.
        assert!(p.handle(Event::ChooseMode(choice("1280x720@60")), &settings).is_empty());
        // An automatic choice that opens another mode reopens too.
        let out = p.handle(Event::ChooseMode(ModeChoice::AutoMaxFps), &settings);
        assert_eq!(opened(&out).unwrap().1, self::mode(1920, 1080, 120));
        assert_eq!(saved_mode(&out), Some(("card".into(), ModeChoice::AutoMaxFps)));
    }

    #[test]
    fn a_mode_that_opens_the_same_mode_is_stored_without_reopening() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card()]), &settings);
        // The default opens 1080p60, as does this manual choice.
        let out = p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings);
        assert!(opened(&out).is_none() && !closes(&out), "{out:?}");
        assert_eq!(saved_mode(&out), Some(("card".into(), choice("1920x1080@60"))));
    }

    #[test]
    fn a_stored_mode_the_device_lacks_is_replaced_only_by_a_pick() {
        let mut settings = Settings::default();
        settings.touch_device("card", "ezcap Live GAMER ULTRA").mode = "3840x2160@60".into();
        let mut p = Machine::new();
        let out = p.handle(listed(vec![card()]), &settings);
        // Opens the default and leaves the stored text alone.
        assert_eq!(opened(&out).unwrap().1, mode(1920, 1080, 60));
        assert!(saved_mode(&out).is_none());
        // Picking the mode it already plays stores it.
        let out = p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings);
        assert!(opened(&out).is_none());
        assert_eq!(saved_mode(&out), Some(("card".into(), choice("1920x1080@60"))));
    }

    #[test]
    fn a_mode_pick_without_a_device_or_offered_mode_does_nothing() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![]), &settings);
        assert!(
            p.handle(Event::ChooseMode(ModeChoice::AutoMaxFps), &settings)
                .is_empty()
        );
        p.handle(Event::Monitor(MonitorEvent::Added(webcam())), &settings);
        assert!(
            p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings)
                .is_empty()
        );
    }

    #[test]
    fn a_mode_pick_while_opening_reopens_and_ignores_the_old_session() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![card()]), &settings);
        let old = p.session().unwrap();
        let new = opened(&p.handle(Event::ChooseMode(choice("1280x720@60")), &settings))
            .unwrap()
            .2;
        assert!(p.handle(first_frame(old), &settings).is_empty());
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
        p.handle(first_frame(new), &settings);
        assert_eq!(p.state(), PreviewState::Playing);
    }

    #[test]
    fn the_remembered_device_plugged_in_while_another_plays_does_not_switch() {
        let mut settings = Settings::default();
        settings.preview.device = Some("cam".into());
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
        p.handle(first_frame(session), &settings);
        let out = p.handle(Event::Monitor(MonitorEvent::Added(webcam())), &settings);
        assert!(opened(&out).is_none() && !closes(&out), "{out:?}");
        assert_eq!(p.session(), Some(session));
        assert_eq!(p.menus(&settings).0.len(), 2);
    }

    /// A device from the caps recorded for the capture crate's tests.
    fn recorded(text: &str) -> Device {
        capture::recorded::device(text).expect("a recorded device")
    }

    fn c920() -> Device {
        recorded(include_str!(
            "../../../../../crates/capture/tests/data/c920-windows.txt"
        ))
    }

    fn ezcap() -> Device {
        recorded(include_str!("../../../../../crates/capture/tests/data/ezcap-linux.txt"))
    }

    fn detail(automatic: Option<ModeChoice>, mode: &str) -> Option<Detail> {
        Some(Detail {
            automatic,
            mode: mode.to_string(),
        })
    }

    /// Each row as (text, detail, tags, current), for comparing whole menus; the rate tag reads
    /// `[30 FPS]` after the line it is on.
    fn rows(items: &[Item]) -> Vec<(String, String, String, bool)> {
        items
            .iter()
            .map(|i| {
                let mut text = match &i.text {
                    Label::Plain(text) => text.clone(),
                    Label::NoDevices => "No devices".into(),
                    Label::Automatic => "# Automatic".into(),
                    Label::Modes => "# Modes".into(),
                    Label::Auto(choice) => choice.to_string(),
                };
                let mut detail = i.detail.as_ref().map_or_else(String::new, |d| match &d.automatic {
                    Some(choice) => format!("{choice} · {}", d.mode),
                    None => d.mode.clone(),
                });
                if let Some(rate) = &i.rate {
                    let line = if i.detail.is_some() { &mut detail } else { &mut text };
                    line.push_str(&format!(" [{rate} FPS]"));
                }
                (text, detail, tag_text(i.tags), i.current)
            })
            .collect()
    }

    fn current_index(items: &[Item]) -> usize {
        items.iter().position(|i| i.current).expect("a marked row")
    }

    fn tag_text(tags: Option<Tags>) -> String {
        tags.map_or_else(String::new, |t| format!("{} {}", t.name.unwrap_or("Custom"), t.aspect))
    }

    fn current(items: &[Item]) -> Vec<&Label> {
        items.iter().filter(|i| i.current).map(|i| &i.text).collect()
    }

    #[test]
    fn device_menu_shows_the_mode_each_device_opens_in() {
        let (cam, card) = (c920(), ezcap());
        let items = device_items(&[cam.clone(), card.clone()], Some(&card.id), &Settings::default());
        assert_eq!(
            items[0],
            Item {
                text: Label::Plain("HD Pro Webcam C920".into()),
                detail: detail(Some(ModeChoice::AutoMaxResolution), "1920 × 1080"),
                rate: Some("30".into()),
                tags: Some(capture::mode::tags(1920, 1080)),
                current: false,
                disabled: false,
                pick: Some(Pick::Device(cam.id.clone())),
            }
        );
        // The ezcap's default is the 1080p60 mode itself (FR-008), not an automatic choice.
        assert_eq!(items[1].text, Label::Plain("ezcap Live GAMER ULTRA: ezcap L".into()));
        assert_eq!(items[1].detail, detail(None, "1920 × 1080"));
        assert_eq!(tag_text(items[1].tags), "Full HD 16:9");
        assert!(items[1].current);
        assert_eq!(items[1].pick, Some(Pick::Device(card.id.clone())));
        // Nothing open: nothing marked.
        assert!(current(&device_items(&[cam, card], None, &Settings::default())).is_empty());
    }

    #[test]
    fn device_menu_follows_the_stored_mode_and_falls_back_to_the_default() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        settings.touch_device(&cam.id, &cam.base_name).mode = "auto-max-fps".into();
        let items = device_items(&[cam.clone(), card.clone()], None, &settings);
        assert_eq!(items[0].detail, detail(Some(ModeChoice::AutoMaxFps), "1920 × 1080"));
        assert_eq!(items[1].detail, detail(None, "1280 × 720"));
        assert_eq!(tag_text(items[1].tags), "HD 16:9");

        // A stored mode the device lacks, or rubbish: the default.
        settings.touch_device(&card.id, &card.base_name).mode = "3840x2160@60".into();
        settings.touch_device(&cam.id, &cam.base_name).mode = "rubbish".into();
        let items = device_items(&[cam, card], None, &settings);
        assert_eq!(
            items[0].detail,
            detail(Some(ModeChoice::AutoMaxResolution), "1920 × 1080")
        );
        assert_eq!(items[1].detail, detail(None, "1920 × 1080"));
    }

    #[test]
    fn empty_device_menu_has_one_disabled_row() {
        let items = device_items(&[], None, &Settings::default());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, Label::NoDevices);
        assert!(items[0].disabled);
        assert_eq!(items[0].pick, None);
        // A device without modes is listed without a detail line or tags.
        let items = device_items(&[Device::described("x", "Empty", vec![])], None, &Settings::default());
        assert_eq!((&items[0].detail, items[0].tags), (&None, None));
    }

    #[test]
    fn ezcap_mode_menu() {
        let card = ezcap();
        let choice = mode_choice(&card, None);
        let items = mode_items(&card, &choice);
        let expected = [
            ("# Automatic", "", "", false),
            ("auto-max-resolution", "2560 × 1440 [60 FPS]", "WQHD 16:9", false),
            ("auto-max-fps", "1920 × 1080 [120 FPS]", "Full HD 16:9", false),
            ("# Modes", "", "", false),
            ("3840 × 2160 [30 FPS]", "", "4K UHD 16:9", false),
            ("2560 × 1440 [60 FPS]", "", "WQHD 16:9", false),
            ("2560 × 1440 [50 FPS]", "", "WQHD 16:9", false),
            ("1920 × 1080 [120 FPS]", "", "Full HD 16:9", false),
            // The default (FR-008) marked in the Modes group.
            ("1920 × 1080 [60 FPS]", "", "Full HD 16:9", true),
            ("1920 × 1080 [30 FPS]", "", "Full HD 16:9", false),
            ("1280 × 720 [60 FPS]", "", "HD 16:9", false),
        ];
        let expected: Vec<_> = expected
            .iter()
            .map(|(t, d, b, c)| (t.to_string(), d.to_string(), b.to_string(), *c))
            .collect();
        assert_eq!(rows(&items), expected);
        assert!(items[0].text.is_header() && items[3].text.is_header());
        assert_eq!(items[0].pick, None);
        assert_eq!(items[2].pick, Some(Pick::Mode(ModeChoice::AutoMaxFps)));
        assert_eq!(items[8].pick, ModeChoice::parse("1920x1080@60").map(Pick::Mode));

        // An automatic choice is marked in the Automatic group, not on the mode it opens.
        let items = mode_items(&card, &ModeChoice::AutoMaxFps);
        assert_eq!(current(&items), [&Label::Auto(ModeChoice::AutoMaxFps)]);
    }

    #[test]
    fn c920_mode_menu_has_no_duplicate_automatic_choice() {
        let cam = c920();
        let items = mode_items(&cam, &mode_choice(&cam, None));
        let rows = rows(&items);
        // Auto max FPS resolves to 1080p30 too: only Auto max resolution is shown, and marked
        // (the default).
        assert_eq!(rows[0].0, "# Automatic");
        assert_eq!(
            rows[1],
            (
                "auto-max-resolution".into(),
                "1920 × 1080 [30 FPS]".into(),
                "Full HD 16:9".into(),
                true
            )
        );
        assert_eq!(rows[2].0, "# Modes");
        assert_eq!(rows[3].0, "2304 × 1536 [2 FPS]");
        assert_eq!(rows.iter().filter(|r| r.0.starts_with("auto-")).count(), 1);
        assert_eq!(rows.len(), 3 + cam.modes.len());
        // Each native mode once.
        for (i, a) in rows.iter().enumerate() {
            assert!(!rows[i + 1..].iter().any(|b| b.0 == a.0), "{} twice", a.0);
        }
        // A stored Auto max FPS (hidden as a duplicate) marks the automatic row opening the same
        // mode.
        let items = mode_items(&cam, &ModeChoice::AutoMaxFps);
        assert_eq!(current(&items), [&Label::Auto(ModeChoice::AutoMaxResolution)]);
    }

    #[test]
    fn a_manual_choice_within_half_a_frame_is_marked() {
        let ntsc = Mode {
            fps: (60000, 1001),
            ..mode(1920, 1080, 0)
        };
        let device = Device::described("x", "NTSC card", vec![ntsc]);
        let items = mode_items(&device, &ModeChoice::parse("1920x1080@60").unwrap());
        assert_eq!(current(&items), [&Label::Plain("1920 × 1080".into())]);
        assert_eq!(items[current_index(&items)].rate.as_deref(), Some("59.94"));
        // No mode: no menu rows at all, nothing marked.
        let empty = Device::described("y", "Empty", vec![]);
        assert!(mode_items(&empty, &mode_choice(&empty, None)).is_empty());
    }

    /// The (kind, id, name) of every notice in the commands.
    fn notices(commands: &[Command]) -> Vec<(NoticeKind, &str, &str)> {
        commands
            .iter()
            .filter_map(|c| match c {
                Command::Notice {
                    kind, device_id, name, ..
                } => Some((*kind, device_id.as_str(), name.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Whether each notice in the commands offers **Open**.
    fn offers_open(commands: &[Command]) -> Vec<bool> {
        commands
            .iter()
            .filter_map(|c| match c {
                Command::Notice { open, .. } => Some(*open),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn no_notice_before_or_for_the_first_list() {
        let settings = Settings::default();
        let mut p = Machine::new();
        // Monitor events before its first list are part of the start, not news.
        assert!(notices(&p.handle(added(card()), &settings)).is_empty());
        assert!(notices(&p.handle(removed("card"), &settings)).is_empty());
        assert!(notices(&p.handle(listed(vec![card(), webcam()]), &settings)).is_empty());
    }

    #[test]
    fn a_device_plugged_in_is_connected() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        let out = p.handle(added(webcam()), &settings);
        assert_eq!(notices(&out), [(NoticeKind::Connected, "cam", "HD Pro Webcam C920")]);
        assert_eq!(offers_open(&out), [true]);
        assert!(opened(&out).is_none());
        // The monitor telling again about a device already listed is not news.
        assert!(notices(&p.handle(added(webcam()), &settings)).is_empty());
    }

    #[test]
    fn a_device_plugged_in_with_none_listed_is_connected() {
        let settings = Settings::default();
        let mut p = Machine::new();
        p.handle(listed(vec![]), &settings);
        let out = p.handle(added(card()), &settings);
        assert_eq!(
            notices(&out),
            [(NoticeKind::Connected, "card", "ezcap Live GAMER ULTRA")]
        );
        // It opens by itself: nothing to offer.
        assert_eq!(offers_open(&out), [false]);
        assert!(opened(&out).is_some());
    }

    #[test]
    fn the_device_waited_for_is_reconnected() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        let out = p.handle(removed("card"), &settings);
        assert_eq!(
            notices(&out),
            [(NoticeKind::Disconnected, "card", "ezcap Live GAMER ULTRA")]
        );
        let out = p.handle(added(card()), &settings);
        assert_eq!(
            notices(&out),
            [(NoticeKind::Reconnected, "card", "ezcap Live GAMER ULTRA")]
        );
        assert_eq!(offers_open(&out), [false]);
        assert!(opened(&out).is_some());
    }

    #[test]
    fn any_device_that_leaves_is_disconnected() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        let out = p.handle(removed("cam"), &settings);
        assert_eq!(notices(&out), [(NoticeKind::Disconnected, "cam", "HD Pro Webcam C920")]);
        assert_eq!(p.state(), PreviewState::Playing);
        // A device the list never had is not news.
        assert!(notices(&p.handle(removed("cam"), &settings)).is_empty());
    }

    #[test]
    fn notices_name_the_device_as_the_menu_does() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let twin = |id: &str| Device::described(id, "USB Video", vec![mode(1920, 1080, 60)]);
        p.handle(listed(vec![twin("a")]), &settings);
        let out = p.handle(added(twin("b")), &settings);
        let (_, _, name) = notices(&out)[0];
        let menu_names = p.devices().iter().find(|d| d.id == "b").unwrap().name.clone();
        assert_eq!(name, menu_names);
        let out = p.handle(removed("b"), &settings);
        assert_eq!(notices(&out)[0].2, menu_names);
    }

    #[test]
    fn the_re_read_gives_the_notices_the_monitor_missed() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        let out = p.handle(relisted(vec![card(), webcam()], true), &settings);
        assert_eq!(notices(&out), [(NoticeKind::Connected, "cam", "HD Pro Webcam C920")]);
        let out = p.handle(relisted(vec![card()], true), &settings);
        assert_eq!(notices(&out), [(NoticeKind::Disconnected, "cam", "HD Pro Webcam C920")]);
    }

    #[test]
    fn open_from_a_notice_is_picking_the_device() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(added(webcam()), &settings);
        let out = p.handle(Event::NoticeOpen("cam".into()), &settings);
        let (id, mode, session) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("cam", self::mode(1920, 1080, 30)));
        assert!(saves(&p.handle(first_frame(session), &settings)));
        // Hidden in the tray: it opens when the window is shown.
        p.handle(Event::Hidden, &settings);
        assert!(opened(&p.handle(Event::NoticeOpen("card".into()), &settings)).is_none());
        let (id, ..) = opened(&p.handle(Event::Shown, &settings)).unwrap();
        assert_eq!(id, "card");
        // A device gone meanwhile opens nothing.
        p.handle(removed("cam"), &settings);
        assert!(opened(&p.handle(Event::NoticeOpen("cam".into()), &settings)).is_none());
    }

    // Hiding the preview (preview extras research R5, data-model.md "Machine state").

    /// A preview started with `preview.hidden` true.
    fn started_hidden() -> Machine {
        Machine::starting(true)
    }

    /// The value of the commands' `SaveHidden`, if any.
    fn saved_hidden(commands: &[Command]) -> Option<bool> {
        commands.iter().find_map(|c| match c {
            Command::SaveHidden(hidden) => Some(*hidden),
            _ => None,
        })
    }

    fn shows_state(commands: &[Command]) -> bool {
        has(commands, |c| matches!(c, Command::ShowState))
    }

    #[test]
    fn hiding_a_playing_device_closes_it_and_showing_reopens_it_alike() {
        // A range chosen before is stored (SaveRange), so it opens with it again.
        let mut settings = Settings::default();
        settings.touch_device("card", "ezcap Live GAMER ULTRA").color_range = ColorRange::Full;
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);

        let out = p.handle(Event::HidePreview, &settings);
        assert!(closes(&out));
        assert!(shows_state(&out));
        assert_eq!(saved_hidden(&out), Some(true));
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(p.preview_hidden());
        assert_eq!(p.session(), None);
        assert!(p.device().is_none());
        assert!(!p.waiting());
        // Hidden twice does nothing more.
        assert!(p.handle(Event::HidePreview, &settings).is_empty());

        let out = p.handle(Event::ShowPreview, &settings);
        assert_eq!(saved_hidden(&out), Some(false));
        let Some(Command::Open {
            device,
            mode,
            color,
            session: new,
        }) = out.iter().find(|c| matches!(c, Command::Open { .. }))
        else {
            panic!("no open: {out:?}");
        };
        assert_eq!(
            (device.id.as_str(), mode, color.range),
            ("card", &self::mode(1280, 720, 60), RangeChoice::Full)
        );
        assert!(*new > session);
        assert_eq!(p.state(), PreviewState::Opening("card".into()));
        assert!(!p.preview_hidden());
        // Shown twice does nothing more.
        assert!(p.handle(Event::ShowPreview, &settings).is_empty());
    }

    #[test]
    fn while_hidden_the_toolbar_follows_the_device_showing_would_open() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        p.handle(Event::HidePreview, &settings);
        assert_eq!(p.hidden_device().map(|d| d.id.as_str()), Some("card"));
        let (devices, modes) = p.menus(&settings);
        assert_eq!(current(&devices), [&Label::Plain("ezcap Live GAMER ULTRA".into())]);
        assert_eq!(modes, mode_items(&card(), &mode_choice(&card(), None)));
        assert!(p.modes_reachable());

        // A mode is saved for it and kept for showing; nothing opens.
        let out = p.handle(Event::ChooseMode(choice("1920x1080@60")), &settings);
        assert!(opened(&out).is_none() && !closes(&out), "{out:?}");
        assert!(has(&out, |c| matches!(
            c,
            Command::SaveMode { id, choice, .. } if id == "card" && choice.to_string() == "1920x1080@60"
        )));
        assert_eq!(p.state(), PreviewState::Hidden);
        let (id, mode, _) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1920, 1080, 60)));
    }

    #[test]
    fn a_range_chosen_while_hidden_is_saved_for_that_device() {
        let mut settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(
            Event::Session {
                session,
                event: SessionEvent::Range(Range::Full),
            },
            &settings,
        );
        assert_eq!(p.range(&settings), (RangeChoice::Auto, Some(Range::Full)));
        // No video while hidden: no range is named (FR-010b).
        p.handle(Event::HidePreview, &settings);
        assert_eq!(p.range(&settings), (RangeChoice::Auto, None));

        let out = p.handle(Event::ChooseRange(RangeChoice::Full), &settings);
        assert!(opened(&out).is_none(), "{out:?}");
        assert!(has(&out, |c| matches!(
            c,
            Command::SaveRange { id, range: RangeChoice::Full, .. } if id == "card"
        )));
        assert!(has(&out, |c| matches!(c, Command::ShowColor)));
        assert_eq!(p.state(), PreviewState::Hidden);
        // The app stores it; the toolbar then shows it.
        settings.touch_device("card", "ezcap Live GAMER ULTRA").color_range = ColorRange::Full;
        assert_eq!(p.range(&settings), (RangeChoice::Full, None));
        // The same range again saves nothing.
        assert!(p.handle(Event::ChooseRange(RangeChoice::Full), &settings).is_empty());
    }

    #[test]
    fn started_hidden_without_the_last_device_the_toolbar_shows_the_start_device() {
        let mut settings = Settings::default();
        settings.preview.device = Some("card".into());
        let mut p = started_hidden();
        let out = p.handle(listed(vec![webcam()]), &settings);
        assert!(opened(&out).is_none(), "{out:?}");
        assert_eq!(p.state(), PreviewState::Hidden);
        assert_eq!(p.hidden_device().map(|d| d.id.as_str()), Some("cam"));
        assert_eq!(
            current(&p.menus(&settings).0),
            [&Label::Plain("HD Pro Webcam C920".into())]
        );
        // Hidden is not per device: the card coming back changes nothing.
        let out = p.handle(Event::Monitor(MonitorEvent::Added(card())), &settings);
        assert!(opened(&out).is_none(), "{out:?}");
        assert_eq!(p.state(), PreviewState::Hidden);
        // The shown device leaving is named as missing; showing waits for it.
        p.handle(removed("cam"), &settings);
        assert_eq!(p.missing_name().as_deref(), Some("HD Pro Webcam C920"));
        assert!(p.hidden_device().is_none());
        p.handle(Event::ShowPreview, &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("cam".into()));
    }

    #[test]
    fn hiding_while_opening_cancels_and_its_late_events_are_ignored() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = opened(&p.handle(listed(vec![card()]), &settings)).unwrap().2;
        assert!(closes(&p.handle(Event::HidePreview, &settings)));
        assert!(p.handle(first_frame(session), &settings).is_empty());
        assert!(p.handle(error(session, DeviceError::Gone), &settings).is_empty());
        assert_eq!(p.state(), PreviewState::Hidden);
        // Shown, it opens in the mode it was opening in.
        let (id, mode, _) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1920, 1080, 60)));
    }

    #[test]
    fn hiding_an_error_state_reopens_its_device_when_shown() {
        let settings = Settings::default();
        let mut p = Machine::new();
        let session = playing_720(&mut p, &settings, vec![card()]);
        p.handle(error(session, DeviceError::NoSignal), &settings);
        assert_eq!(p.state(), PreviewState::NoSignal("card".into()));
        let out = p.handle(Event::HidePreview, &settings);
        assert!(closes(&out), "the reopen after No signal closes");
        assert_eq!(p.state(), PreviewState::Hidden);
        // While hidden: Try again, a wake and the access check open nothing.
        assert!(opened(&p.handle(Event::TryAgain, &settings)).is_none());
        assert!(opened(&p.handle(Event::Resumed, &settings)).is_none());
        assert!(!p.watches_access());
        let (id, mode, _) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
    }

    #[test]
    fn hiding_while_disconnected_waits_again_when_shown() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        p.handle(Event::HidePreview, &settings);
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(!p.waiting(), "no 3 s re-read while hidden");
        let out = p.handle(Event::ShowPreview, &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(p.waiting());
        let (id, mode, _) = opened(&p.handle(added(card()), &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
    }

    #[test]
    fn a_device_that_leaves_while_hidden_is_waited_for_when_shown() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        p.handle(Event::HidePreview, &settings);
        let out = p.handle(removed("card"), &settings);
        assert_eq!(
            notices(&out),
            [(NoticeKind::Disconnected, "card", "ezcap Live GAMER ULTRA")]
        );
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(!shows_state(&out));
        let out = p.handle(Event::ShowPreview, &settings);
        assert!(opened(&out).is_none(), "not another device");
        assert_eq!(p.state(), PreviewState::Disconnected("card".into()));
        assert!(p.waiting());
        let (id, mode, _) = opened(&p.handle(added(card()), &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
    }

    #[test]
    fn devices_come_and_go_while_hidden_with_notices_and_nothing_opens() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::HidePreview, &settings);

        // Another device: a notice that offers Open.
        let out = p.handle(added(webcam()), &settings);
        assert!(has(&out, |c| matches!(
            c,
            Command::Notice { kind: NoticeKind::Connected, device_id, open: true, .. } if device_id == "cam"
        )));
        assert!(opened(&out).is_none());
        // The device to show leaves and comes back: Reconnected, opened only when shown.
        p.handle(removed("card"), &settings);
        let out = p.handle(relisted(vec![webcam(), card()], true), &settings);
        assert!(has(&out, |c| matches!(
            c,
            Command::Notice { kind: NoticeKind::Reconnected, device_id, open: false, .. } if device_id == "card"
        )));
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), PreviewState::Hidden);
        // Every device leaves: still Hidden, not "No devices".
        p.handle(removed("cam"), &settings);
        p.handle(removed("card"), &settings);
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(p.devices().is_empty());
        p.handle(added(card()), &settings);
        let (id, mode, _) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
    }

    #[test]
    fn picking_a_device_while_hidden_keeps_it_hidden_and_opens_it_when_shown() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        p.handle(Event::HidePreview, &settings);
        // Remembered at once, as a device that played; nothing opens.
        let out = p.handle(Event::ChooseDevice("cam".into()), &settings);
        assert!(opened(&out).is_none(), "{out:?}");
        assert!(saves(&out));
        assert_eq!(saved_hidden(&out), None);
        assert!(p.preview_hidden());
        assert_eq!(p.state(), PreviewState::Hidden);
        assert_eq!(p.hidden_device().map(|d| d.id.as_str()), Some("cam"));
        let (id, _, session) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!(id, "cam");
        assert!(!saves(&p.handle(first_frame(session), &settings)), "saved already");

        // Open on a notice shows the preview with its device.
        p.handle(Event::HidePreview, &settings);
        let out = p.handle(Event::NoticeOpen("card".into()), &settings);
        assert_eq!(saved_hidden(&out), Some(false));
        assert_eq!(opened(&out).map(|o| o.0).as_deref(), Some("card"));
    }

    #[test]
    fn hidden_survives_the_tray() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card(), webcam()]);
        p.handle(Event::HidePreview, &settings);
        p.handle(Event::Hidden, &settings);
        let out = p.handle(Event::Shown, &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), PreviewState::Hidden);

        // Picked while in the tray it stays hidden; shown, it opens when the window is shown.
        p.handle(Event::Hidden, &settings);
        let out = p.handle(Event::ChooseDevice("cam".into()), &settings);
        assert!(opened(&out).is_none());
        assert_eq!(saved_hidden(&out), None);
        assert!(opened(&p.handle(Event::Shown, &settings)).is_none());
        p.handle(Event::Hidden, &settings);
        assert!(opened(&p.handle(Event::ShowPreview, &settings)).is_none());
        let (id, ..) = opened(&p.handle(Event::Shown, &settings)).unwrap();
        assert_eq!(id, "cam");
        p.handle(Event::HidePreview, &settings);
        p.handle(Event::Hidden, &settings);
        assert!(opened(&p.handle(Event::ShowPreview, &settings)).is_none());
        let (id, ..) = opened(&p.handle(Event::Shown, &settings)).unwrap();
        assert_eq!(id, "cam");
    }

    #[test]
    fn hiding_in_the_tray_keeps_the_device_to_resume() {
        let settings = Settings::default();
        let mut p = Machine::new();
        playing_720(&mut p, &settings, vec![card()]);
        p.handle(Event::Hidden, &settings);
        let out = p.handle(Event::HidePreview, &settings);
        assert!(!closes(&out), "closed by the tray already");
        assert!(opened(&p.handle(Event::Shown, &settings)).is_none());
        let (id, mode, _) = opened(&p.handle(Event::ShowPreview, &settings)).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1280, 720, 60)));
    }

    #[test]
    fn a_start_while_hidden_opens_nothing_until_shown() {
        let settings = Settings::default();
        let mut p = started_hidden();
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(p.preview_hidden());
        let out = p.handle(listed(vec![webcam(), card()]), &settings);
        assert!(opened(&out).is_none());
        assert!(!shows_state(&out));
        assert!(p.listed());
        assert_eq!(p.state(), PreviewState::Hidden);
        // The start order picks when shown.
        let out = p.handle(Event::ShowPreview, &settings);
        let (id, mode, session) = opened(&out).unwrap();
        assert_eq!((id.as_str(), mode), ("card", self::mode(1920, 1080, 60)));
        assert!(!saves(&p.handle(first_frame(session), &settings)), "not a choice");
    }

    #[test]
    fn a_start_while_hidden_with_no_device_shows_no_devices_when_shown() {
        let settings = Settings::default();
        let mut p = started_hidden();
        p.handle(listed(vec![]), &settings);
        assert_eq!(p.state(), PreviewState::Hidden);
        assert!(!p.waiting());
        p.handle(Event::ShowPreview, &settings);
        assert_eq!(p.state(), PreviewState::NoDevices);

        // Shown before the first list: as at start, the list then opens the start device.
        let mut p = started_hidden();
        p.handle(Event::ShowPreview, &settings);
        assert_eq!(p.state(), PreviewState::NoSource);
        assert!(opened(&p.handle(listed(vec![card()]), &settings)).is_some());
    }

    #[test]
    fn a_device_that_comes_while_hidden_with_none_is_shown_from_the_start_order() {
        let settings = Settings::default();
        let mut p = started_hidden();
        p.handle(listed(vec![]), &settings);
        let out = p.handle(added(webcam()), &settings);
        assert!(opened(&out).is_none());
        assert_eq!(p.state(), PreviewState::Hidden);
        assert_eq!(opened(&p.handle(Event::ShowPreview, &settings)).unwrap().0, "cam");
    }

    #[test]
    fn the_preview_button_hides_a_device_and_shows_a_hidden_preview() {
        let hide = |enabled| PreviewButton {
            icon: PreviewIcon::Shown,
            chip: false,
            tooltip: PreviewTip::Hide,
            enabled,
        };
        let device = "card".to_string();
        for state in [
            PreviewState::Playing,
            PreviewState::Opening(device.clone()),
            PreviewState::InUse(device.clone()),
            PreviewState::Disconnected(device.clone()),
            PreviewState::NoSignal(device.clone()),
            PreviewState::Failed(device.clone()),
            blocked(Some("card"), None),
            blocked(Some("card"), Some("/dev/video0")),
        ] {
            assert_eq!(preview_button(&state, false), hide(true), "{state:?}");
        }
        // No device to show (FR-006).
        for state in [PreviewState::NoDevices, PreviewState::NoSource, blocked(None, None)] {
            assert_eq!(preview_button(&state, false), hide(false), "{state:?}");
        }
        assert_eq!(
            preview_button(&PreviewState::Hidden, true),
            PreviewButton {
                icon: PreviewIcon::Hidden,
                chip: true,
                tooltip: PreviewTip::Show,
                enabled: true,
            }
        );
        // From a preview: started hidden, then shown with no device.
        let settings = Settings::default();
        let mut p = started_hidden();
        p.handle(listed(vec![]), &settings);
        assert!(preview_button(&p.state(), p.preview_hidden()).enabled);
        p.handle(Event::ShowPreview, &settings);
        assert!(!preview_button(&p.state(), p.preview_hidden()).enabled);
    }
}
