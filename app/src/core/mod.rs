//! The contract every feature follows and what flows between the features and the router (code
//! structure FR-003, FR-008, FR-011; contracts/feature.md, data-model.md).
//!
//! A feature's logic decides: [`Logic::handle`] takes an event and a [`Ctx`] and returns what to
//! do as [`Out`] values, reading nothing else and doing no input or output, so it is tested
//! without a window, a device or a clock. Its executor does the input and output; its interface
//! only turns callbacks into messages. The [`router`] queues the messages, hands each to its
//! feature and carries out what it returns, in order.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use settings::Settings;

use crate::features::{
    access, appearance, backdrop, bubbles, device_source, hotkeys, inputs, live, notices, power, preview,
    preview_audio, recording, screen_source, screenshot, settings_panel, sounds, source_tabs, tray, view, window,
};

pub mod backoff;
pub mod proxy;
pub mod route;
pub mod router;
pub mod wheel;

pub use proxy::Proxy;
pub use wheel::Wheel;

/// A feature's decisions: its state, what it does on each event, when it needs a [`Msg::Tick`],
/// what it tells others through [`Facts`], and whether the app may exit.
pub trait Logic {
    type Event;
    type Command;
    type Edit: Apply;

    /// Decides. Pure: reads only `ctx`, changes only `self`.
    fn handle(&mut self, event: Self::Event, ctx: &Ctx) -> Vec<Out<Self::Command, Self::Edit>>;

    /// The next time this feature needs a `Tick`; `None` when it waits for nothing.
    fn next_wake(&self) -> Option<Instant> {
        None
    }

    /// Writes this feature's part of the facts other features may read.
    fn publish(&self, _facts: &mut Facts) {}

    /// Whether the app may exit now (after the feature's `Quit` was handled). Default: yes.
    fn quit_ready(&self) -> bool {
        true
    }
}

/// A settings change as data, applied by the router (FR-006). Pure, tested in the logic.
pub trait Apply {
    fn apply(&self, settings: &mut Settings);
}

/// No settings change: the `Edit` of a feature that saves nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoEdit {}

impl Apply for NoEdit {
    fn apply(&self, _settings: &mut Settings) {
        match *self {}
    }
}

/// What [`Logic::handle`] returns, carried out in order by the router.
#[derive(Debug, Clone, PartialEq)]
pub enum Out<C, E> {
    /// For the feature's own executor.
    Do(C),
    /// A settings edit, applied at once: before the next `Out` and the next event.
    Save(E),
    /// For other features, through the routing table ([`route::route`]).
    Tell(Note),
}

/// What [`Logic::handle`] may read.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    /// The event's time, taken by the router.
    pub now: Instant,
    /// The wall clock, only for a name with the date and time (a screenshot's file).
    pub wall: SystemTime,
    pub settings: &'a Settings,
    pub facts: &'a Facts,
    pub os: Os,
}

/// The system the app runs on, so a logic's Windows and Linux branches both run in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Linux,
}

impl Os {
    /// The system this build runs on.
    pub const CURRENT: Self = if platform::IS_WINDOWS {
        Self::Windows
    } else {
        Self::Linux
    };
}

/// What features may read of each other, rebuilt by the router after each `handle` from every
/// feature's [`Logic::publish`]. A field is added only with a reader that needs it.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// The tray icon shows: closing the window hides it there (tray; read by the window).
    pub tray_shown: bool,
    /// The tray icon is made and waits for the desktop's panel (tray; read by the router for a start
    /// with the system).
    pub tray_waits: bool,
    /// Which window key events the hotkeys take (hotkeys; read by the window's key handling).
    pub window_keys: hotkeys::WindowKeys,
    /// The window was destroyed to hide it in the tray (window; read by the router to make it again).
    pub window_gone: bool,
    /// The pointer is on an edge where a press resizes the window (window; read by the router to
    /// keep the press from Slint).
    pub window_edge: bool,
    /// The refresh interval the window's monitor reports, `None` when unknown (window; read by
    /// the latency estimate).
    pub monitor_refresh: Option<Duration>,
    /// What the video area shows, the devices and the open one (preview; read by the power, the
    /// screenshot, the preview audio, the view, the recording and the live).
    pub preview: Arc<preview::logic::Published>,
    /// Whose source the video area shows and what the bubbles describe of it (view; read by the
    /// power).
    pub view: view::logic::Published,
    /// The computer's audio inputs, the preview's input, and the output the event sounds play on
    /// (preview audio; read by the event sounds and the Stream panel's Audio list).
    pub preview_audio: Arc<preview_audio::logic::Published>,
    /// The devices the recording and the live hold, whether they wait or are missing (device
    /// source; read by the recording, the live and the view, and for the stats lines' tap drops).
    pub device_source: device_source::logic::Holds,
    /// The screens, windows and casts the recording and the live hold, and where each is with them
    /// (screen source; read by the recording, the live and the view, and for the stats lines' tap
    /// drops).
    pub screen_source: screen_source::logic::Holds,
    /// The panels' portal sources: the card's name and size, whether the tab holds an open stream
    /// (source tabs; read by both panels' Quality and the live).
    pub source_tabs: source_tabs::logic::Casts,
    /// Where the recording is, its footer values, the encoder table, and the window picked in this
    /// run with its Audio list (recording; read by the live, the power, the
    /// screenshot, the tray, the source tabs and the view).
    pub recording: recording::logic::Published,
    /// Where the live is (its machine: state, status, the choices applied), the sources its mix
    /// holds (live; read by the power, the
    /// screenshot, the tray, the source tabs and the view).
    pub live: live::logic::Published,
    /// A value the router's tests publish and read.
    #[cfg(test)]
    pub probe: u32,
}

/// A message from one feature to the others, named for what happened, not for who listens. The
/// routing table ([`route::route`]) turns it into the listeners' events, in a fixed order.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// The interface language changed: its catalog is selected (appearance).
    LanguageChanged,
    /// An event notice to show (notices; FR-027).
    ShowNotice(notices::EventNotice),
    /// A hotkey was pressed: its action runs (hotkeys; screenshot FR-012, recording FR-035, direct
    /// link FR-032).
    HotkeyPressed(hotkeys::Action),
    /// An event sound to play (screenshot FR-010).
    PlaySound(audio::sound::Sound),
    /// `--screenshot-every`'s time came (screenshot): a screenshot is asked for as the dock
    /// button does.
    ScreenshotDue,
    /// The window gained or lost the focus (window): where event notices go (FR-027); a key being
    /// recorded is left as it was (screenshot FR-016).
    WindowFocus(bool),
    /// The window came on screen, or may have (window): the screens-on rule reads it again.
    WindowShown,
    /// The window was hidden in the tray (window): the preview lets its device go.
    WindowHidden,
    /// The window was destroyed to hide it (window, research R11): its video thread stops and it
    /// goes; event notices go to the system.
    WindowGone,
    /// The tray icon came with a panel started later (tray): a start that waits for it ends its wait.
    TrayShown,
    /// Started with the system, no panel came in time (window): the window opens instead.
    TrayMissing,
    /// The app is asked to quit: the window closed with no tray (window), the tray's Quit (tray).
    QuitAsked,
    /// The tray's Record was picked (tray): stops a recording, else opens the Record panel.
    TrayRecordPicked,
    /// The tray's Live was picked (tray): stops a live, else opens the Stream panel.
    TrayLivePicked,
    /// The preview let its session go, or is about to take another (preview): the video area lets
    /// its frames go; the sound of `session` (one the hub gave) closes when `sound`.
    PreviewClosed { session: Option<u64>, sound: bool },
    /// The hub gave the preview its session (preview): the video thread takes its frames and the
    /// sound opens the device's input.
    PreviewOpened {
        session: u64,
        device: capture::Device,
        feed: crate::render::Feed,
    },
    /// The preview joined a session the recording or the live kept (preview): what it reported
    /// before reaches the session's listeners again.
    PreviewJoined {
        number: u64,
        seen: crate::services::sources::Seen,
    },
    /// The preview's state changed (preview); `plays`: a device plays now (the bubbles wait for the
    /// fade-in).
    PreviewState { plays: bool },
    /// The preview handled an event: its device, its devices or their choices may have changed.
    PreviewChanged,
    /// A toolbar menu pick was handled (preview): every menu is shown again even if unchanged.
    MenusPicked,
    /// What the info bubbles show may have changed: a second's summary, the fade-in's end, a
    /// display (bubbles); they are shown again for what the video area shows.
    InfoDue,
    /// The video area takes another source (view): its bubbles wait for its own first second.
    NewSource,
    /// The view tap on the recording's or the live's screen, window or cast is made (`true`) or
    /// dropped (view): the screen source acts on the one it holds.
    ViewTap(crate::services::screens::Consumer, bool),
    /// The video area's state message was shown (view): what follows it outside the view (the
    /// audio state, the screens-on rule) is shown again.
    StateShown,
    /// What the preview audio publishes changed (preview audio): the inputs, the preview's input.
    PreviewAudioChanged,
    /// An audio monitor's event (preview audio): the audio inputs follow their endpoints.
    AudioMonitor(platform::audio::AudioEvent),
    /// A preview audio session's input was asked to open on `input` (preview audio; None: it has
    /// none), exclusive or not: a capture stream holding it gives it up.
    PreviewInputAsked { input: Option<String>, exclusive: bool },
    /// The preview audio session's input opened on this endpoint (preview audio): taps on it
    /// read the preview's samples.
    PreviewInputLive(String),
    /// The preview audio session's input failed (preview audio).
    PreviewInputLost,
    /// The preview audio's session was asked to close (preview audio): the number of the one asked
    /// to open before, if any; it holds its input until its `Closed` if it opened.
    PreviewAudioClosing(Option<u64>),
    /// Preview audio session `number` reported `Closed` (preview audio).
    PreviewAudioClosed(u64),
    /// How the preview session's output is (preview audio): the event sounds play on it once open.
    PreviewOutput(preview_audio::logic::OutputState),
    /// A session of the audio inputs or of the event sounds closed (inputs, sounds): a queued
    /// preview audio session may open.
    AudioReleased,
    /// The recording or the live holds this device, or none any more (device source): the preview
    /// locks its toolbar while its own device is held (recording FR-024, direct link FR-008).
    DeviceHeld(crate::services::screens::Consumer, Option<String>),
    /// What changed for the recording's or the live's held device (device source).
    HeldDeviceChanged(crate::services::screens::Consumer, device_source::logic::Change),
    /// An event of the preview's own session, under the preview's number (device source, after
    /// the recording and the live; research R8 case 1).
    PreviewSessionEvent { session: u64, event: capture::SessionEvent },
    /// A held session was lost to No signal (device source, after every listener): it opens again
    /// unless the preview opened it again (hardening FR-002).
    DeviceSignalLost(String),
    /// The monitor reported this device removed (preview): its reconnection ends (reliability FR-006).
    DeviceRemoved(String),
    /// A try of this lost device starts (device source): the preview opens it if it waits for it, then
    /// the device source has the hub open it if it is still lost (reliability FR-007).
    TryDevice(String),
    /// **Try again** while the preview reconnects to this device (preview): its next try is now
    /// (reliability FR-002).
    TryDeviceAgain(String),
    /// The preview no longer reconnects to this device, which does not play (preview).
    PreviewLeftDevice(String),
    /// The PC woke from sleep (preview).
    SystemWoke,
    /// The time the preview waits for this lost device is over (device source, reliability FR-002).
    PreviewGaveUp(String),
    /// This lost device plays again in a session the preview does not hold (device source): the
    /// preview joins it.
    DeviceBack(String),
    /// What changed for the recording's or the live's held screen, window or cast (screen source).
    HeldScreenChanged(crate::services::screens::Consumer, screen_source::logic::Change),
    /// The recording or the live began or ceased to hold a capture of about 60 frames a second at most
    /// (screen source): both panels' Quality warn of it (compatibility FR-005a).
    CaptureCapped,
    /// Whether the recording's or the live's held source waits to play or give frames changed
    /// (device source, screen source): "Starting…" and the port's lock follow.
    SourceWaiting(crate::services::screens::Consumer),
    /// The recording or the live lets its device and its screen go where a start does not go on
    /// (recording, live): **View in preview** returns, the device, the screen and the cast go.
    ReleaseSources(crate::services::screens::Consumer),
    /// The recording or the live lets its device go, another source or device taking its place
    /// (recording, live): **View in preview** returns first.
    ReleaseDevice(crate::services::screens::Consumer),
    /// The recording or the live lets its screen, window or cast go, another source taking its
    /// place (recording, live): **View in preview** returns first; a portal session still alive
    /// goes back to the panel's tab when `hand_back`, else closes (another pick replaces it).
    ReleaseScreen {
        consumer: crate::services::screens::Consumer,
        hand_back: bool,
    },
    /// The recording or the live asks for this device (recording, live): the device source holds
    /// it, opened in `mode` and `color` when the hub has no session for it.
    HoldDevice {
        consumer: crate::services::screens::Consumer,
        device: Box<capture::Device>,
        mode: capture::Mode,
        color: capture::ColorChoice,
    },
    /// A portal cast is about to be held for the panel's consumer (recording, live): the panel's
    /// tab lends its stream, when it holds one, through the cast service.
    LendCast(crate::panels::Panel),
    /// The recording or the live asks for this screen, window or cast (recording, live): the
    /// screen source holds it.
    HoldScreen(crate::services::screens::Consumer, Box<screen_source::logic::Hold>),
    /// The live's screen, window or cast opens again at another size (live, an Apply): the screen
    /// source opens its session again.
    ReopenScreen(crate::services::screens::Consumer, Box<screen_source::logic::Hold>),
    /// Start or Go live with the portal's source and nothing to restore (recording, live): the
    /// panel shows its Screen or window tab, where Choose asks.
    CastTabAsked(crate::panels::Panel),
    /// The recording's or the live's source changed its session or what it shows (recording,
    /// live): **View in preview** follows while it shows it.
    SourceChanged(crate::services::screens::Consumer),
    /// A panel's source tab picked a screen, a window or the portal's source (source tabs).
    SourcePicked(crate::panels::Panel, source_tabs::logic::Pick),
    /// What the panels show was read (source tabs): `record`, `stream`, whether each panel is open.
    /// Quality shows again, a closed Record panel drops its sheet, and the app watcher runs while
    /// either is open (recording FR-017, direct link FR-009).
    PanelsViewed { record: bool, stream: bool },
    /// The apps the Audio lists offer changed (recording: the app watcher's list, or it stopped):
    /// both panels' Audio lists show again.
    AppsChanged,
    /// Escape over a panel's open sheet (window): the sheet closes, not the panel (recording
    /// FR-017).
    SheetEscaped(crate::panels::Panel),
    /// An event notice's button asks for this action (notices): told to the feature it is for.
    NoticeActed(notices::logic::NoticeAction),
    /// A panel's portal source was restored, or its size is now known (source tabs): its Devices
    /// tab and Quality show it again.
    PanelCastChanged(crate::panels::Panel),
    /// The recording or the live built its pipeline (recording, live): the device or the screen it
    /// holds feeds its video, the audio inputs tap `audio` (its sources by their number in the
    /// plan).
    PipelineBuilt {
        consumer: crate::services::screens::Consumer,
        audio: Vec<(usize, inputs::logic::Tapped)>,
    },
    /// The recording stops (recording): its sound's taps go, and the end of stream waits for that. The
    /// device or the screen stays until the file is finished, for its last frames still on their way.
    RecordingStopping,
    /// The recording lets its sources go (recording): the recorder dropped or the file removed waits
    /// for their release.
    RecordingReleasing,
    /// A recording began, or ended (recording): what shows it outside the Record panel follows.
    RecordingChanged(bool),
    /// The recording's source was chosen in the Record panel (recording): both panels' cards show
    /// it.
    RecordSourceChosen,
    /// The live's source was chosen in the Stream panel (live): both panels' cards show it.
    LiveSourceChosen,
    /// A choice was made in the Stream panel (live, access): the pending changes follow, once it is
    /// saved.
    LiveChoicesChanged,
    /// The window is asked to show (tray; recording and live: the tray's Record or Live when idle
    /// opens the panel).
    WindowAsked,
    /// Go live began (live): a "Live ended" not seen yet is forgotten.
    LiveStarting,
    /// The live's port was bound, or refused (live): Access gathers, or shows it closed.
    LiveBound(bool),
    /// A **Viewer limit** was picked (access): a running live takes it at once (FR-017).
    ViewerLimitPicked(u32),
    /// The window the live streams is minimized, or not (screen source): the live's pages show it.
    LiveMinimized(bool),
    /// An Apply asks for the chosen source (live): it is opened and handed back.
    LiveSwap,
    /// An Apply's new source gives frames (live): **View in preview** shows it, or follows the
    /// session opened again.
    LiveSwapped,
    /// The live lets its sources go, or stops their feeding (live): the pipeline is dropped after.
    LiveReleasing(live::logic::Release),
    /// The live's footer was shown (live): the tray, the taskbar, **View in preview** and the
    /// pending changes (the live's own) follow.
    LiveShown,
    /// A live ended by itself (live): "Live ended" names the reason.
    LiveEnded(live::logic::Reason),
    /// The live's encoder failed and will again (live): it leaves the shared table for this run.
    LiveEncoderFailed(String),
    /// The live's router openings are kept, or not (live): Access looks the address up without.
    LiveRouterStarted(bool),
    /// What the live's router says now (live): Access shows it.
    LiveRouterFound(live::router::State),
    /// The PC's addresses, read every 30 s during a live with UPnP on (access): the live's openings
    /// follow them.
    PcAddresses(live::router::Addresses),
    /// The live's server closed (live): Access shows the live ended.
    LiveServerClosed,
    /// The router openings' list was saved (live): written at once, for the cleanup after a crash.
    OpeningsSaved,
    /// A note the router's tests send.
    #[cfg(test)]
    Probe(u32),
}

/// What the router queues: one feature's event, or a message for every feature.
#[derive(Debug)]
pub enum Msg {
    /// For every feature whose [`Logic::next_wake`] came, in a fixed order.
    Tick,
    /// For every feature: the app is quitting; it exits when every [`Logic::quit_ready`] is true.
    Quit,
    Access(access::Event),
    Appearance(appearance::Event),
    Backdrop(backdrop::Event),
    Bubbles(bubbles::Event),
    DeviceSource(device_source::Event),
    Hotkeys(hotkeys::Event),
    Inputs(inputs::Event),
    Live(live::Event),
    Notices(notices::Event),
    Power(power::Event),
    Preview(preview::Event),
    PreviewAudio(preview_audio::Event),
    Recording(recording::Event),
    ScreenSource(screen_source::Event),
    Screenshot(screenshot::Event),
    SettingsPanel(settings_panel::Event),
    Sounds(sounds::Event),
    SourceTabs(source_tabs::Event),
    Tray(tray::Event),
    View(view::Event),
    Window(window::Event),
    /// An event of capture session `number` (the device hub's): the hub keeps what it reports, then
    /// the device source hands it on (research R8 case 1).
    Session {
        number: u64,
        event: capture::SessionEvent,
    },
    /// An event of portal session `serial` (Linux): a panel's tab's, else the recording's or the
    /// live's screen source's.
    Cast {
        serial: u64,
        event: platform::screencast::CastEvent,
    },
    /// For the router itself: what it does with what it keeps.
    Shell(Shell),
}

/// What the router does itself with what it keeps (FR-008): the window, its video thread and the
/// settings file. No feature's state or decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// The window is asked to show (another start, the tray, a system notice's button): made again
    /// when it was destroyed to hide it (research R11).
    ShowWindow,
    /// The window opens as at a start by hand, after a start with the system waited for a panel.
    StartWindow,
    /// The window was destroyed to hide it (window): its video thread stops, then it goes.
    WindowGone,
    /// The settings are written to disk now (the router openings' list, for the cleanup after a
    /// crash).
    FlushSettings,
}

impl From<Shell> for Msg {
    fn from(shell: Shell) -> Self {
        Self::Shell(shell)
    }
}

impl From<preview::Event> for Msg {
    fn from(event: preview::Event) -> Self {
        Self::Preview(event)
    }
}

impl From<appearance::Event> for Msg {
    fn from(event: appearance::Event) -> Self {
        Self::Appearance(event)
    }
}

impl From<hotkeys::Event> for Msg {
    fn from(event: hotkeys::Event) -> Self {
        Self::Hotkeys(event)
    }
}

impl From<screenshot::Event> for Msg {
    fn from(event: screenshot::Event) -> Self {
        Self::Screenshot(event)
    }
}

impl From<tray::Event> for Msg {
    fn from(event: tray::Event) -> Self {
        Self::Tray(event)
    }
}

impl From<power::Event> for Msg {
    fn from(event: power::Event) -> Self {
        Self::Power(event)
    }
}

impl From<notices::Event> for Msg {
    fn from(event: notices::Event) -> Self {
        Self::Notices(event)
    }
}

impl From<settings_panel::Event> for Msg {
    fn from(event: settings_panel::Event) -> Self {
        Self::SettingsPanel(event)
    }
}

impl From<window::Event> for Msg {
    fn from(event: window::Event) -> Self {
        Self::Window(event)
    }
}

impl From<bubbles::Event> for Msg {
    fn from(event: bubbles::Event) -> Self {
        Self::Bubbles(event)
    }
}

impl From<view::Event> for Msg {
    fn from(event: view::Event) -> Self {
        Self::View(event)
    }
}

impl From<backdrop::Event> for Msg {
    fn from(event: backdrop::Event) -> Self {
        Self::Backdrop(event)
    }
}

impl From<preview_audio::Event> for Msg {
    fn from(event: preview_audio::Event) -> Self {
        Self::PreviewAudio(event)
    }
}

impl From<device_source::Event> for Msg {
    fn from(event: device_source::Event) -> Self {
        Self::DeviceSource(event)
    }
}

impl From<screen_source::Event> for Msg {
    fn from(event: screen_source::Event) -> Self {
        Self::ScreenSource(event)
    }
}

impl From<inputs::Event> for Msg {
    fn from(event: inputs::Event) -> Self {
        Self::Inputs(event)
    }
}

impl From<sounds::Event> for Msg {
    fn from(event: sounds::Event) -> Self {
        Self::Sounds(event)
    }
}

impl From<source_tabs::Event> for Msg {
    fn from(event: source_tabs::Event) -> Self {
        Self::SourceTabs(event)
    }
}

impl From<recording::Event> for Msg {
    fn from(event: recording::Event) -> Self {
        Self::Recording(event)
    }
}

impl From<access::Event> for Msg {
    fn from(event: access::Event) -> Self {
        Self::Access(event)
    }
}

impl From<live::Event> for Msg {
    fn from(event: live::Event) -> Self {
        Self::Live(event)
    }
}
