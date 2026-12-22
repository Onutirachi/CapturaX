//! The winit application (plan, startup and quit sequences): the window, the event loop on the main
//! thread, the Slint UI drawn there and handed to the video thread with the scene.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use slint::{ComponentHandle, Global};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{CursorIcon, Fullscreen, ResizeDirection, Window, WindowId};

use crate::bubbles;
use crate::cli::StartupOptions;
use crate::core::router::{Features as _, Router};
use crate::core::{Msg, Proxy, route};
use crate::cursor::GrabCursors;
use crate::features;
use crate::frame::{self, Escape};
use crate::i18n;
use crate::icon;
use crate::latency;
use crate::notices::{EventNotice, Kind, NoticeAction, Notices};
use crate::panel_common::Panel;
use crate::placement::{self, Rect};
use crate::present_log::{self, Event as LogEvent, Stage};
use crate::preview::{self, Command, Preview, PreviewState};
use crate::recording;
use crate::render::{Inbox, Presentation, Scene, VideoThread};
use crate::screens::Consumer as ScreenConsumer;
use crate::sound::Sound;
use crate::sources::Consumer;
use crate::theme::{self, SystemTheme};
use crate::ui::{
    Category, HotkeyRowData, MenuItem, Menus, NoticeKind, Prefs, Record, RecordCategory, RecordDevice, Stream,
    StreamCategory, Texts, Theme as UiTheme, Ui, WindowState,
};
use platform::autostart;
use platform::snap::{self, ButtonRect, Snap, SnapEvent};
use platform::tray::{self, Activity, Labels, Tray, TrayEvent};

use streamer::StreamingRow;

mod access;
mod device_source;
mod live_device;
mod record_audio;
mod record_quality;
mod recorder;
mod screen_sessions;
mod screen_source;
mod source_cards;
mod source_portal;
mod stream_rows;
mod streamer;
mod view;
use record_audio::AudioUi;
use record_quality::QualityUi;
use recorder::RecordUi;
use source_cards::CardsUi;
use source_portal::CastUi;
use streamer::StreamUi;
pub use view::Shows;

/// Exit code when no renderer could start (contracts/cli.md).
pub const EXIT_NO_RENDERER: i32 = 2;
/// Exit code when `--test-video` cannot play: GStreamer or `videotestsrc` is missing.
pub const EXIT_NO_TEST_VIDEO: i32 = 69;

/// The main loop's tick, which notices a wake from sleep and runs the device list's re-read.
const TICK: Duration = Duration::from_secs(1);
/// A tick this much later than due, by the wall clock, means the system slept: the process does
/// not run meanwhile, and on Linux `Instant` does not count the suspended time.
const WAKE_GAP: Duration = Duration::from_secs(10);
/// How long after a wake a device that does not open is tried again (device preview FR-014).
const WAKE_TRIES: Duration = Duration::from_secs(30);
/// How often the device list is read again while the preview waits for a device (research R1).
const RELIST_EVERY: Duration = Duration::from_secs(3);

/// Events reaching the main thread from the UI's callbacks, the platform layer and the capture
/// crate's threads.
#[derive(Debug, Clone)]
pub enum UserEvent {
    Window(WindowAction),
    DismissNotice,
    Setting(SettingChange),
    /// Another start asked for the window (FR-013): show it, also from the tray, and focus it.
    ShowWindow,
    /// A click or a menu entry of the tray icon (FR-014a).
    Tray(TrayEvent),
    /// The pointer on the maximize button while the system owns it (FR-011).
    Snap(SnapEvent),
    /// The system's theme changed where winit does not report it (FR-017, Linux).
    SystemTheme(Option<platform::theme::Theme>),
    /// The device monitor's events.
    Monitor(capture::MonitorEvent),
    /// An event of the session with this number.
    Session {
        session: u64,
        event: capture::SessionEvent,
    },
    /// The toolbar's color range choice: 0 Auto, 1 Full, 2 Limited.
    ColorRange(i32),
    /// A row of the device menu, by index.
    DevicePicked(i32),
    /// A row of the mode menu, by index.
    ModePicked(i32),
    /// The state message's **Try again** (FR-019).
    TryAgain,
    /// The right dock's screenshot button (screenshot FR-011).
    Screenshot,
    /// The preview button (preview extras FR-006): hides the preview, or shows it while hidden.
    PreviewToggled,
    /// An event notice's button (device FR-027, screenshot FR-008), in the app's balloon or on a
    /// system notification (`system`), which also brings the window back: the action's tag
    /// ([`NoticeAction`]).
    NoticeAction {
        tag: String,
        system: bool,
    },
    /// The video thread's summary of the last second (FR-016).
    Second(crate::stats::Summary),
    /// The device list read again ([`capture::Monitor::relist`]); `timer` for the 3 s re-read.
    Relisted {
        devices: Vec<capture::Device>,
        timer: bool,
    },
    /// The audio monitor's and audio session's events.
    Audio(crate::audio::Event),
    /// An event of the sound player's output-only session (screenshot research R10).
    SoundSession(platform::audio::SessionEvent),
    /// An event of a recording's capture stream (recording research R12).
    Capture {
        number: u64,
        event: platform::audio::CaptureEvent,
    },
    /// An event of a recording's System or app capture, by its tap (recording research R10).
    AppsCapture {
        tap: u64,
        event: platform::audio::CaptureEvent,
    },
    /// The video thread's answer to screenshot `serial`, asked at `asked`: its frame, or none.
    Still {
        serial: u64,
        asked: Instant,
        frame: Option<Arc<crate::render::Frame>>,
    },
    /// The `output`'s frame for screenshot `serial`, none when it gave none (recording FR-036,
    /// direct link FR-036).
    OutputStill {
        serial: u64,
        asked: Instant,
        output: ScreenConsumer,
        still: Option<capture::Still>,
    },
    /// The screenshot worker is done with screenshot `serial` (screenshot FR-008).
    Written {
        serial: u64,
        written: crate::screenshot::Written,
    },
    /// The `hotkeys` thread's events (screenshot FR-012).
    Hotkey(platform::HotkeyEvent),
    /// The Hotkeys category's controls (screenshot FR-016).
    HotkeyUi(HotkeyUi),
    /// The Folders category's rows (screenshot FR-020, recording FR-033).
    FolderUi(Folder, FolderUi),
    /// The wheel over the volume button, in logical pixels (preview audio FR-011).
    VolumeWheel(f32),
    /// The wheel over the ambient light button, in logical pixels (preview extras FR-001a).
    AmbientWheel(f32),
    /// A row of the Audio menu, by index (preview audio FR-008, FR-009).
    AudioPicked(i32),
    /// An endpoint's Exclusive box in the settings panel (preview audio FR-014).
    Exclusive {
        id: String,
        on: bool,
    },
    /// The Record panel's Start and Stop (recording FR-003).
    RecordUi(RecordUi),
    /// The Record panel's Audio category (recording FR-016).
    RecordAudio(AudioUi),
    /// A choice in the Record panel's Quality category (T059).
    RecordQuality(QualityUi),
    /// The app watcher's list while the Record panel is open (recording FR-017, FR-020).
    RecordApps(Vec<platform::apps::App>),
    /// The Record and Stream panels' Screens and Windows tabs (recording FR-008, FR-009; direct
    /// link FR-007).
    SourceCards(source_cards::CardsEvent),
    /// A panel's Linux Screen or window tab (recording FR-010; direct link FR-007).
    SourceCast(Panel, CastUi),
    /// The first frame of the Screen or window card's image session with this number (T042).
    CastImage {
        number: u64,
        still: Option<capture::Still>,
    },
    /// The encoders the probe validated (recording research R4).
    Encoders(Vec<record::encoders::Encoder>),
    /// An event of the recording's screen session with this number (recording T040).
    Screen {
        number: u64,
        event: capture::ScreenEvent,
    },
    /// The first frame of the recording's screen session with this number.
    ScreenFrame {
        number: u64,
    },
    /// An event of a portal session with this number: the recording's (Linux, recording T040) or
    /// the Screen or window tab's (T042).
    Cast {
        serial: u64,
        event: screen_source::Handed<platform::screencast::CastEvent>,
    },
    /// An event of the recorder with this number.
    Recorder {
        serial: u64,
        event: record::pipeline::RecordEvent,
    },
    /// The copy into a plain MP4 with this number ended (recording FR-028).
    Copied {
        serial: u64,
        saved: crate::recording::Saved,
        result: Result<(), record::pipeline::RecordError>,
    },
    /// The Stream panel's Go live and Stop (direct link FR-004).
    StreamUi(StreamUi),
    /// An event of the live's server with this number.
    LiveServer {
        serial: u64,
        event: ::live::server::ServerEvent,
    },
    /// An event of the live's pipeline with this number.
    LiveRecorder {
        serial: u64,
        event: record::pipeline::RecordEvent,
    },
    /// A live's server finished stopping (direct link FR-020).
    LiveStopped,
    /// A router opening made or closed (direct link FR-016).
    Router(crate::router::Event),
    /// What the router says before a live on `port`; none without a router (direct link FR-013).
    RouterChecked {
        port: u16,
        router: Option<::live::links::RouterFound>,
    },
    /// The STUN lookup's answer (direct link FR-013).
    Stun(Option<std::net::Ipv4Addr>),
}

/// The device the preview holds in the source hub.
struct Previewed {
    device: String,
    /// The preview's number for the session it asked for; its events reach the preview under it.
    session: u64,
    /// When the preview asked for it (SC-004).
    asked: Instant,
}

/// The Audio select's menu and value last shown, whose rows the picks index.
#[derive(Debug, PartialEq)]
struct AudioMenus {
    menu: Vec<crate::audio::Item>,
    value: Option<crate::audio::Label>,
    /// The state's tag before the value.
    tag: Option<crate::audio::StateTag>,
    /// The settings panel's Audio category: the inputs and the outputs.
    endpoints: (Vec<crate::audio::ExclusiveRow>, Vec<crate::audio::ExclusiveRow>),
}

/// The watermark's opacity over the background (data-model.md "Video backdrop").
const WATERMARK_OPACITY: f32 = 0.06;

/// What the video thread draws around the video, from the settings (F56, F57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Backdrop {
    black: bool,
    watermark: bool,
    /// The shadow is drawn: Always, or With ambient light (the video thread fades it with the
    /// ambient light, preview extras FR-005).
    shadow: bool,
    /// The shadow is With ambient light.
    shadow_ambient: bool,
    /// The ambient light is on (preview extras FR-001).
    ambient: bool,
    /// The ambient light's intensity in percent (FR-001a).
    ambient_intensity: u8,
}

impl From<&settings::Preview> for Backdrop {
    fn from(p: &settings::Preview) -> Self {
        Self {
            black: p.background == settings::Background::Black,
            watermark: p.watermark,
            shadow: p.shadow != settings::Shadow::Off,
            shadow_ambient: p.shadow == settings::Shadow::Ambient,
            ambient: p.ambient,
            ambient_intensity: p.ambient_intensity,
        }
    }
}

/// What the Hotkeys category asks for (screenshot FR-016), by action.
#[derive(Debug, Clone)]
pub enum HotkeyUi {
    /// A click on the key: starts recording it, or stops when it is recording.
    Record(String),
    /// Another category, or the panel closed: a recording ends without a change.
    Cancel,
    Clear(String),
    Reset(String),
}

/// A folder of the Folders category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// `[screenshot] folder` (screenshot FR-020).
    Screenshots,
    /// `[recording] folder` (recording FR-033).
    Recordings,
}

impl Folder {
    /// The setting's value.
    fn setting(self, s: &settings::Settings) -> &str {
        match self {
            Folder::Screenshots => &s.screenshot.folder,
            Folder::Recordings => &s.recording.folder,
        }
    }

    /// The setting itself, to change it.
    fn setting_mut(self, s: &mut settings::Settings) -> &mut String {
        match self {
            Folder::Screenshots => &mut s.screenshot.folder,
            Folder::Recordings => &mut s.recording.folder,
        }
    }

    /// The folder the setting names.
    fn path(self, setting: &str) -> std::path::PathBuf {
        match self {
            Folder::Screenshots => crate::screenshot::folder(setting),
            Folder::Recordings => crate::recording::folder(setting),
        }
    }

    /// Its row in the settings panel (`Prefs.folder-picker-row`).
    fn row(self) -> i32 {
        match self {
            Folder::Screenshots => 0,
            Folder::Recordings => 1,
        }
    }

    /// Its name in the log.
    fn name(self) -> &'static str {
        match self {
            Folder::Screenshots => "screenshot",
            Folder::Recordings => "recording",
        }
    }
}

/// What a folder row asks for (screenshot FR-020, recording FR-033).
#[derive(Debug, Clone)]
pub enum FolderUi {
    /// **Change**: the system's folder dialog.
    Change,
    /// The dialog's answer: the folder chosen, None when cancelled.
    Picked(Option<std::path::PathBuf>),
    /// **Open**: the file manager on the folder.
    Open,
    /// **Reset**: the default folder again.
    Reset,
}

/// A change made in the settings panel.
#[derive(Debug, Clone)]
pub enum SettingChange {
    /// `auto` or a code from `i18n::LANGUAGES`.
    Language(&'static str),
    Theme(settings::ThemeSetting),
    StartFullscreen(bool),
    KeepInTray(bool),
    StartWithSystem(bool),
    NotificationPosition(settings::NotificationPosition),
    Background(settings::Background),
    Watermark(bool),
    Shadow(settings::Shadow),
    Presentation(settings::Presentation),
    /// A bubble's display (FR-016a, FR-017), chosen from its menu.
    LatencyDisplay(settings::LatencyDisplay),
    FpsDisplay(settings::FpsDisplay),
    ModeDisplay(settings::ModeDisplay),
    RecordingDisplay(settings::RecordingDisplay),
    /// The live bubble's display (direct link FR-038).
    LiveDisplay(settings::LiveDisplay),
    /// A bubble pinned or unpinned (preview extras FR-015), from its Pin toggle or menu item.
    BubblePin(settings::BubbleKind),
    /// A bubble dragged to a corner, at an index of that corner's list (preview extras FR-015).
    BubbleMoved {
        kind: settings::BubbleKind,
        corner: usize,
        index: usize,
    },
    /// The Info bubbles row's Reset (preview extras FR-016).
    BubblesReset,
    /// The preview's volume (0–100) and mute, from the volume button (preview audio FR-011).
    Volume {
        level: u8,
        muted: bool,
    },
    /// The ambient light on or off and its intensity (0–100), from its dock button (preview
    /// extras FR-001, FR-001a).
    Ambient {
        intensity: u8,
        on: bool,
    },
    /// The Record panel's category, opened next time (recording FR-002).
    RecordCategory(settings::RecordCategory),
    /// The Stream panel's category, opened next time (direct link FR-003).
    LiveCategory(settings::LiveCategory),
    /// The Streaming category's Port, 1024–65535 (direct link FR-030).
    StreamingPort(u16),
    /// The Streaming category's UPnP switch (direct link FR-030).
    StreamingUpnp(bool),
    /// The Streaming category's Public address: empty or valid ([`public_address_valid`]).
    PublicAddress(String),
}

/// Whether the Public address field takes `text` (direct link FR-030): empty (no address), or an
/// IPv4 address or a host name by the link rules that the settings file also reads back (it wants a
/// dot in a name).
pub fn public_address_valid(text: &str) -> bool {
    text.is_empty() || (::live::links::valid_public_address(text) && settings::is_public_address(text))
}

/// What the UI asks the window to do.
#[derive(Debug, Clone, Copy)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    ToggleFullscreen,
    StartMove,
}

pub struct App {
    options: StartupOptions,
    process_start: Instant,
    store: settings::Store,
    ui: Ui,
    notices: Notices,
    window: Option<Arc<Window>>,
    video: Option<VideoThread>,
    /// The video thread's inbox, kept across windows: the source sends to it (research R11).
    inbox: Arc<Inbox>,
    /// A video thread was started: only the first one logs the time to its first present.
    video_started: bool,
    /// Hidden in the tray on Wayland, the window was destroyed; showing makes a new one, back in
    /// fullscreen if it was (research R11).
    window_gone: bool,
    reopen_fullscreen: bool,
    /// The displays kept on while a device's preview plays on screen (device preview FR-035).
    awake: Option<platform::DisplayGuard>,
    /// The test video's session and the precise timers that pace it.
    test_video: Option<(capture::Session, platform::TimerGuard)>,
    /// What the video area shows and which device is open (data-model.md "Preview state").
    preview: Preview,
    /// The device and mode menus last shown, whose rows the toolbar's picks index.
    menus: Option<(Vec<preview::Item>, Vec<preview::Item>)>,
    audio_menus: Option<AudioMenus>,
    /// The Record panel's device rows last shown, whose picks index them (recording FR-007).
    record_devices: Option<Vec<crate::record_panel::DeviceRow>>,
    /// The Record panel's Audio category last shown, whose picks index it (recording FR-016).
    record_audio: Option<crate::record_panel::AudioRows>,
    /// The Quality rows last shown, while the category shows.
    record_quality: Option<crate::record_panel::QualityRows>,
    /// The apps the Audio category offers, while the Record panel is open (recording FR-017).
    record_apps: record_audio::RecordApps,
    /// The Stream panel's rows last shown (direct link T031–T033).
    stream_rows: stream_rows::StreamRows,
    /// The device monitor, unless the test video plays or GStreamer cannot start.
    monitor_devices: Option<capture::Monitor>,
    /// Camera access when the monitor started or was last checked: a monitor started while
    /// access was denied never lists the devices that come back with it (T045).
    monitor_access: capture::Access,
    /// A re-read of the device list is running (`Some(timer)`), and one asked for meanwhile, run
    /// once it is back (a list read before a session error may still hold the device).
    relisting: Option<bool>,
    relist_queued: Option<bool>,
    /// The next tick, and the wall clock at the last one (a wake from sleep); `None` before the
    /// first, so a slow start is not taken for a sleep.
    tick_at: Instant,
    /// When a new source's bubbles may show: after the video's fade-in (preview extras FR-017).
    info_at: Option<Instant>,
    /// Keeps the screens on, and why (hardening FR-011).
    display_hold: Option<(platform::DisplayHold, &'static str)>,
    /// The source's first second with frames came: its bubbles show, all four together.
    info_ready: bool,
    tick_wall: Option<SystemTime>,
    /// The screenshots under way (data-model.md "Screenshot request").
    screenshots: crate::screenshot::Screenshots,
    /// The next `--screenshot-every` screenshot.
    screenshot_at: Option<Instant>,
    /// The `screenshot` thread, started at the first screenshot (research R5).
    screenshot_worker: Option<crate::screenshot::Worker>,
    /// The hotkeys, started once the window exists (screenshot T018).
    hotkeys: Option<crate::hotkeys::AppHotkeys>,
    /// The folder dialog is open: another **Change** is ignored until its answer.
    picking_folder: bool,
    /// The next 3 s re-read while the preview waits for a device.
    relist_at: Instant,
    /// When a wake's reopening tries end ([`WAKE_TRIES`]).
    wake_over_at: Option<Instant>,
    /// When microphone access is read next while the audio input is Blocked.
    audio_access_at: Instant,
    /// The capture sessions, shared by the preview and the recording (recording research R1).
    sources: crate::sources::Hub<crate::sources::Sessions>,
    /// The screen and window sessions, shared by the recording and the live (direct link T045).
    screens: screen_source::ScreenHub,
    /// The preview's device in the hub, its session number and when it was asked for (SC-004).
    previewed: Option<Previewed>,
    /// The session the preview's video comes from, given to the video thread unless **View in
    /// preview** shows the recording's or the live's source (recording FR-015).
    preview_feed: Option<crate::render::Feed>,
    /// Whose source **View in preview** shows instead of the preview's: the recording's or the
    /// live's, the last pressed (recording FR-015, direct link FR-004; app/src/app/view.rs).
    viewing: Option<ScreenConsumer>,
    /// The open device, for the `[source]` line of `--stats` (contracts/stats.md).
    source: Option<crate::stats::Source>,
    /// The video thread's summary of the last second, for the bubbles.
    second: crate::stats::Summary,
    /// The scene last handed to the video thread.
    scene: Option<Scene>,
    /// The video background and watermark settings (F56, F57), for the scene.
    backdrop: Backdrop,
    /// When the UI was last handed over and the monitor's refresh interval: animations redraw at
    /// most once per refresh.
    last_ui: Instant,
    refresh: Duration,
    /// The refresh interval the monitor reports, for the latency estimate; `None` when unknown.
    monitor_refresh: Option<Duration>,
    /// The monitor the refresh interval was read from.
    monitor: Option<MonitorHandle>,
    /// The edge or corner under the pointer, where a press resizes the window.
    resize: Option<ResizeDirection>,
    /// The pointer's shape last set on the window; None after the window or the hands changed.
    cursor: Option<CursorIcon>,
    /// The app's own grab hands for the window's scale, where the system has none.
    grab_cursors: Option<GrabCursors>,
    /// The window moved or resized since the placement was last saved.
    placement_changed: bool,
    /// The video thread holds its presents until the next size reaches it
    /// ([`Inbox::hold_for_resize`](crate::render::Inbox::hold_for_resize)).
    awaiting_size: bool,
    /// When to ask the system to leave fullscreen ([`Self::set_fullscreen`]).
    leave_fullscreen_at: Option<Instant>,
    /// Where the window was snapped when it entered fullscreen: leaving puts it back there, since
    /// winit restores the place before the snap (FR-025, research R10).
    snapped_rect: Option<platform::Rect>,
    /// The single-instance listener; dropped in the quit sequence, which releases the name.
    instance: Option<platform::Serving>,
    /// The tray icon, while Keep in tray is on and the desktop has a tray (FR-014a): closing the
    /// window then hides it instead of quitting.
    tray: Option<Tray>,
    /// What the tray shows running (direct link FR-037).
    activity: Activity,
    tray_available: bool,
    /// The snap layouts flyout's hold on the window (FR-011, Windows 11) and the maximize button's
    /// rectangle it was last given.
    snap: Option<Snap>,
    snap_button: Option<ButtonRect>,
    /// A language or theme switch waiting for its first UI image (SC-005): the log line's label
    /// and when the switch started.
    switch: Option<(String, Instant)>,
    /// A language switch whose first UI image is timed by stage (FR-024; `--stats` or
    /// `--present-log`).
    language_stages: bool,
    /// The system's theme, for the Automatic setting (FR-017).
    system_theme: Option<SystemTheme>,
    /// The window has the keyboard focus: event notices show in the app, else as system
    /// notifications (FR-027).
    focused: bool,
    /// The last event notice shown in the app, its text redone on a language switch, and the
    /// number that shows each one.
    event_notice: Option<EventNotice>,
    /// A live's end the window had no focus to show (direct link FR-033).
    unseen_end: crate::notices::UnseenEnd,
    event_notice_serial: i32,
    /// The preview's sound; None with `--no-audio` or the test video.
    sound: Option<Sound>,
    /// The wheel's moves over the volume button not yet a whole notch.
    volume_wheel: crate::audio::Wheel,
    /// The same over the ambient light button (preview extras FR-001a).
    ambient_wheel: crate::audio::Wheel,
    /// The recording, its recorder, encoders and copies (recording T020).
    recordings: recorder::Recordings,
    /// The live (direct link T026).
    lives: streamer::Lives,
    /// The Stream panel's Access category (direct link T035).
    access: access::Access,
    /// The Record and Stream panels' Screens and Windows tabs (recording T041, direct link T047).
    cards: source_cards::Cards,
    /// The Record and Stream panels' Screen or window tabs (recording T042, direct link T047; Linux).
    portals: source_portal::Portals,
    /// The queue every message goes through (FR-008).
    router: Router<Msg>,
    /// The features that have moved out of `App`, with their executors.
    features: features::All,
    proxy: Proxy,
    pub exit_code: i32,
}

impl App {
    pub fn new(
        options: StartupOptions,
        process_start: Instant,
        store: settings::Store,
        ui: Ui,
        proxy: Proxy,
        instance: Option<platform::Serving>,
    ) -> Self {
        let state = ui.app.global::<WindowState>();
        let screenshot_at = options.screenshot_every.map(|every| Instant::now() + every);
        let tray_available = tray::available();
        let backdrop = Backdrop::from(&store.get().preview);
        ui.app.global::<Prefs>().set_tray_available(tray_available);
        ui.app.set_privacy_settings(platform::IS_WINDOWS);
        let sender = proxy.clone();
        let sound = options.audio().then(|| Sound::new(proxy.clone(), options.stats));
        let send = move |event: UserEvent| {
            let _ = proxy.send_event(event);
        };
        let on = send.clone();
        state.on_minimize(move || on(UserEvent::Window(WindowAction::Minimize)));
        let on = send.clone();
        state.on_toggle_maximize(move || on(UserEvent::Window(WindowAction::ToggleMaximize)));
        let on = send.clone();
        state.on_close(move || on(UserEvent::Window(WindowAction::Close)));
        let on = send.clone();
        state.on_toggle_fullscreen(move || on(UserEvent::Window(WindowAction::ToggleFullscreen)));
        let on = send.clone();
        state.on_start_move(move || on(UserEvent::Window(WindowAction::StartMove)));
        let on = send.clone();
        ui.app.on_dismiss_notice(move || on(UserEvent::DismissNotice));
        let on = send.clone();
        ui.app
            .on_color_range_changed(move |index| on(UserEvent::ColorRange(index)));
        let on = send.clone();
        ui.app.on_device_picked(move |index| on(UserEvent::DevicePicked(index)));
        let on = send.clone();
        ui.app.on_mode_picked(move |index| on(UserEvent::ModePicked(index)));
        let on = send.clone();
        ui.app.on_try_again(move || on(UserEvent::TryAgain));
        let on = send.clone();
        ui.app.on_screenshot(move || on(UserEvent::Screenshot));
        let on = send.clone();
        ui.app.on_preview_toggled(move || on(UserEvent::PreviewToggled));
        let on = send.clone();
        ui.app.on_event_notice_action(move |tag| {
            on(UserEvent::NoticeAction {
                tag: tag.into(),
                system: false,
            })
        });
        let overlay = store.get().overlay;
        ui.app.set_latency_display(latency::latency_index(overlay.latency));
        ui.app.set_fps_display(latency::fps_index(overlay.fps));
        ui.app.set_mode_display(latency::mode_index(overlay.mode));
        ui.app.set_recording_display(recording::bubble_index(overlay.recording));
        ui.app.set_live_display(crate::live::bubble_index(overlay.live));
        show_arrangement(&ui.app, &overlay.bubbles);
        let on = send.clone();
        ui.app.on_bubble_pin_toggled(move |index| {
            if let Some(kind) = bubbles::kind_at(index) {
                on(UserEvent::Setting(SettingChange::BubblePin(kind)));
            }
        });
        let on = send.clone();
        ui.app.on_bubble_moved(move |kind, corner, index| {
            let (Some(kind), Ok(corner), Ok(index)) =
                (bubbles::kind_at(kind), usize::try_from(corner), usize::try_from(index))
            else {
                log::warn!("bubble move to corner {corner} at {index} ignored");
                return;
            };
            on(UserEvent::Setting(SettingChange::BubbleMoved { kind, corner, index }));
        });
        let on = send.clone();
        ui.app.on_latency_display_changed(move |index| {
            on(UserEvent::Setting(SettingChange::LatencyDisplay(
                latency::latency_display(index),
            )));
        });
        let on = send.clone();
        ui.app.on_fps_display_changed(move |index| {
            on(UserEvent::Setting(SettingChange::FpsDisplay(latency::fps_display(
                index,
            ))));
        });
        let on = send.clone();
        ui.app.on_mode_display_changed(move |index| {
            on(UserEvent::Setting(SettingChange::ModeDisplay(latency::mode_display(
                index,
            ))));
        });
        let on = send.clone();
        ui.app.on_recording_display_changed(move |index| {
            on(UserEvent::Setting(SettingChange::RecordingDisplay(
                recording::bubble_display(index),
            )));
        });
        let on = send.clone();
        ui.app.on_live_display_changed(move |index| {
            on(UserEvent::Setting(SettingChange::LiveDisplay(
                crate::live::bubble_display(index),
            )));
        });
        // The saved volume shows at start; the session's bridge reads it when it opens.
        let audio = &store.get().audio;
        ui.app.set_volume(i32::from(audio.volume));
        ui.app.set_muted(audio.muted);
        ui.app
            .set_volume_icon(crate::audio::icon_name(audio.volume, audio.muted).into());
        let on = send.clone();
        ui.app.on_volume_changed(move |level, muted| {
            on(UserEvent::Setting(SettingChange::Volume {
                level: level.clamp(0, 100) as u8,
                muted,
            }));
        });
        // The ambient light shows at start; the scene carries it (preview extras FR-001).
        ui.app.set_ambient(store.get().preview.ambient);
        ui.app
            .set_ambient_intensity(i32::from(store.get().preview.ambient_intensity));
        let on = send.clone();
        ui.app.on_ambient_changed(move |intensity, v| {
            on(UserEvent::Setting(SettingChange::Ambient {
                intensity: intensity.clamp(0, 100) as u8,
                on: v,
            }));
        });
        let on = send.clone();
        ui.app.on_ambient_wheel(move |delta| on(UserEvent::AmbientWheel(delta)));
        let on = send.clone();
        ui.app.on_volume_wheel(move |delta| on(UserEvent::VolumeWheel(delta)));
        let on = send.clone();
        ui.app.on_audio_picked(move |index| on(UserEvent::AudioPicked(index)));
        let on = send.clone();
        bind_record(&ui, &store, on);
        let on = send.clone();
        bind_stream(&ui, &store, on);
        bind_prefs(&ui, &store, send);
        // The Presentation setting reaches the video thread before it starts (FR-022).
        let inbox = Arc::new(Inbox::default());
        inbox.set_presentation(store.get().preview.presentation);
        let preview_hidden = store.get().preview.hidden;
        let sources = {
            let inbox = Arc::clone(&inbox);
            let proxy = sender.clone();
            crate::sources::Hub::new(crate::sources::Sessions {
                context: Box::new(|| capture::ErrorContext {
                    windows: platform::IS_WINDOWS,
                    access: Box::new(camera_access),
                    used_by_others: Box::new(platform::camera_used_by_others),
                }),
                on_frame: Arc::new(move |frame| inbox.send_frame(frame)),
                on_event: Arc::new(move |session, event| {
                    let _ = proxy.send_event(UserEvent::Session { session, event });
                }),
            })
        };
        Self {
            options,
            process_start,
            store,
            ui,
            notices: Notices::default(),
            focused: false,
            event_notice: None,
            unseen_end: Default::default(),
            event_notice_serial: 0,
            window: None,
            video: None,
            inbox,
            video_started: false,
            window_gone: false,
            reopen_fullscreen: false,
            awake: None,
            test_video: None,
            // Hidden by the user before: no device opens until shown (preview extras FR-011).
            preview: Preview::with_access(camera_access, preview_hidden),
            menus: None,
            audio_menus: None,
            record_devices: None,
            stream_rows: stream_rows::StreamRows::default(),
            record_audio: None,
            record_quality: None,
            record_apps: record_audio::RecordApps::default(),
            monitor_devices: None,
            monitor_access: capture::Access::Unknown,
            relisting: None,
            relist_queued: None,
            tick_at: Instant::now(),
            info_at: None,
            display_hold: None,
            info_ready: false,
            screenshots: Default::default(),
            screenshot_at,
            screenshot_worker: None,
            hotkeys: None,
            picking_folder: false,
            tick_wall: None,
            relist_at: Instant::now(),
            wake_over_at: None,
            audio_access_at: Instant::now(),
            screens: crate::screens::Hub::new(screen_sessions::ScreenSessions::new(sender.clone(), sources.numbers())),
            sources,
            previewed: None,
            preview_feed: None,
            viewing: None,
            source: None,
            second: crate::stats::Summary::EMPTY,
            scene: None,
            backdrop,
            last_ui: Instant::now(),
            refresh: Duration::from_millis(16),
            monitor_refresh: None,
            monitor: None,
            resize: None,
            cursor: None,
            grab_cursors: None,
            placement_changed: false,
            awaiting_size: false,
            leave_fullscreen_at: None,
            snapped_rect: None,
            instance,
            tray: None,
            activity: Activity::Idle,
            tray_available,
            snap: None,
            snap_button: None,
            switch: None,
            language_stages: false,
            system_theme: None,
            sound,
            volume_wheel: crate::audio::Wheel::default(),
            ambient_wheel: crate::audio::Wheel::default(),
            recordings: Default::default(),
            lives: Default::default(),
            access: Default::default(),
            cards: Default::default(),
            portals: Default::default(),
            router: Router::new(route::route),
            features: features::All::default(),
            proxy: sender,
            exit_code: 0,
        }
    }

    /// Shows or removes the tray icon to match Keep in tray (FR-014a). Called on the main thread
    /// once the event loop runs (the Windows tray needs its message pump).
    fn sync_tray(&mut self) {
        let wanted = self.tray_available && self.store.get().general.keep_in_tray;
        if wanted == self.tray.is_some() {
            return;
        }
        if !wanted {
            self.tray = None;
            return;
        }
        let icons = Activity::ALL.map(icon::tray_icons);
        let proxy = self.proxy.clone();
        match tray::create(&icons, &self.tray_labels(), move |event| {
            let _ = proxy.send_event(UserEvent::Tray(event));
        }) {
            Ok(tray) => {
                // Keep in tray turned on during a recording or a live.
                tray.set_activity(self.activity);
                self.tray = Some(tray);
            }
            // Without the icon, closing quits: nothing would bring the window back.
            Err(err) => log::warn!("tray: {err}"),
        }
    }

    /// The tray's icon and its Record and Live items, and the taskbar button's icon, when what runs
    /// changed (recording FR-037, FR-038; direct link FR-037).
    fn show_activity(&mut self) {
        let activity = Activity::new(self.recordings.machine.is_recording(), self.lives.machine.is_live());
        if activity == self.activity {
            return;
        }
        self.activity = activity;
        if let Some(tray) = &self.tray {
            tray.set_activity(activity);
        }
        if let (Some(window), Some(icon)) = (&self.window, icon::taskbar_icon(activity)) {
            platform::taskbar::set_taskbar_icon(window, icon);
        }
    }

    /// Starts the device monitor: its events reach the main thread as [`UserEvent::Monitor`].
    fn start_monitor(&mut self) {
        self.monitor_access = camera_access();
        let proxy = self.proxy.clone();
        match capture::Monitor::start(move |event| {
            let _ = proxy.send_event(UserEvent::Monitor(event));
        }) {
            Ok(monitor) => self.monitor_devices = Some(monitor),
            // The video area shows the shell's `no-source` state.
            Err(err) => {
                log::error!("device monitor unavailable: {err}");
                self.ui.app.set_preview_state("no-source".into());
            }
        }
    }

    /// Hands an event to the preview and runs the commands it gives; a state change is logged
    /// with the event that caused it.
    fn preview_event(&mut self, event: preview::Event) {
        let settings = self.store.get();
        let reason = event.reason();
        let before = self.preview.state();
        let was_waiting = self.preview.waiting();
        let commands = self.preview.handle(event, &settings);
        let after = self.preview.state();
        if after != before {
            log::info!("preview state {before:?} -> {after:?} ({reason})");
            self.info_at = (after == PreviewState::Playing).then(|| Instant::now() + crate::render::FADE);
        }
        if self.preview.waiting() && !was_waiting {
            // The first re-read comes a full period after the state's own (no reopen loop faster
            // than the period after an error).
            self.relist_at = Instant::now() + RELIST_EVERY;
        }
        for command in commands {
            self.run(command);
        }
        self.show_menus();
    }

    /// Reads the device list again off the main thread; the result comes back as
    /// [`UserEvent::Relisted`]. One at a time: a request meanwhile runs once the first is back.
    fn relist(&mut self, timer: bool) {
        let Some(monitor) = &self.monitor_devices else {
            return;
        };
        if self.relisting.is_some() {
            self.relist_queued = Some(self.relist_queued.unwrap_or(false) | timer);
            return;
        }
        self.relisting = Some(timer);
        let proxy = self.proxy.clone();
        monitor.relist(move |devices| {
            let _ = proxy.send_event(UserEvent::Relisted { devices, timer });
        });
    }

    /// The main loop's tick: a wake from sleep reopens the device (spec edge case), while the
    /// preview waits for a device the list is read again every 3 s (research R1), and while a
    /// listed device is blocked camera access is read every 3 s (FR-021), and microphone access
    /// while the audio input is Blocked.
    fn tick(&mut self, now: Instant) {
        let wall = SystemTime::now();
        let since = self
            .tick_wall
            .replace(wall)
            .and_then(|last| wall.duration_since(last).ok())
            .unwrap_or_default();
        self.tick_at = now + TICK;
        // The footer's time and size; a quit gives up waiting for the file (recording T020).
        self.recording_event(crate::recording::Event::Tick);
        // The live's footer time (direct link T026).
        self.live_event(crate::live::Event::Tick);
        self.hold_display();
        if since > WAKE_GAP {
            log::info!("woke from sleep: {:.0} s since the last tick", since.as_secs_f64());
            self.wake_over_at = Some(now + WAKE_TRIES);
            self.preview_event(preview::Event::Resumed);
        }
        if self.wake_over_at.take_if(|at| now >= *at).is_some() {
            self.preview_event(preview::Event::WakeOver);
        }
        if self.preview.waiting() && now >= self.relist_at {
            self.relist_at = now + RELIST_EVERY;
            let access = camera_access();
            let restored = self.monitor_access == capture::Access::Denied && access != capture::Access::Denied;
            self.monitor_access = access;
            if restored && self.preview.device().is_none() && self.monitor_devices.is_some() {
                // The running monitor lists nothing: a new one lists the devices again.
                log::info!("camera access is back: the device monitor starts again");
                self.monitor_devices = None;
                self.relisting = None;
                self.relist_queued = None;
                self.start_monitor();
            } else {
                self.relist(true);
            }
        } else if self.preview.watches_access() && now >= self.relist_at {
            // Blocked with the device listed: only camera access is read (FR-021).
            self.relist_at = now + RELIST_EVERY;
            self.preview_event(preview::Event::AccessCheck);
        }
        self.update_awake();
        // The audio input is Blocked: microphone access is read (preview audio data-model.md).
        if let Some(sound) = &mut self.sound
            && sound.controller().watches_access()
            && now >= self.audio_access_at
        {
            self.audio_access_at = now + RELIST_EVERY;
            sound.handle(crate::audio::Event::AccessCheck, &self.store.get());
            self.show_audio();
        }
    }

    /// Keeps the screens on while a device plays in a visible preview, a recording runs or a live
    /// runs, and gives the system its idle rules back when none is left (hardening FR-011).
    fn hold_display(&mut self) {
        let shown = self
            .window
            .as_ref()
            .is_some_and(|w| w.is_visible() != Some(false) && w.is_minimized() != Some(true));
        let previewing = shown
            && !self.preview.hidden()
            && !self.preview.preview_hidden()
            && self.preview.state() == PreviewState::Playing;
        let why = display_reason(
            previewing,
            self.recordings.machine.is_recording(),
            self.lives.machine.is_live(),
        );
        match (why, &self.display_hold) {
            (Some(why), Some((_, held))) if *held == why => {}
            (Some(why), _) => {
                log::info!("display: kept on ({why})");
                self.display_hold = Some((platform::DisplayHold::new(&format!("CapturaX: {why}")), why));
            }
            (None, Some(_)) => {
                log::info!("display: idle rules back");
                self.display_hold = None;
            }
            (None, None) => {}
        }
    }

    /// Shows the device and mode menus when they changed (a device came or left, another one
    /// opened, a stored choice changed); an open menu follows at once (spec edge case).
    fn show_menus(&mut self) {
        // The Audio menu follows the open video device, or while hidden the one showing would
        // open (preview extras FR-010a).
        let chosen = self.preview.hidden_device().cloned();
        if let Some(sound) = &mut self.sound {
            sound.video_chosen(chosen.as_ref(), &self.store.get());
        }
        self.show_audio();
        self.show_record_audio();
        let menus = self.preview.menus(&self.store.get());
        self.ui.app.set_modes_reachable(self.preview.modes_reachable());
        // The range belongs to the open device, or while hidden to the one showing would open.
        self.ui
            .app
            .set_device_open(self.preview.device().is_some() || chosen.is_some());
        self.ui
            .app
            .set_device_missing(self.preview.missing_name().unwrap_or_default().into());
        self.show_locks();
        self.show_record_devices();
        // View in preview hides for the preview's device (recording FR-015, direct link FR-004).
        self.show_view();
        if self.menus.as_ref() == Some(&menus) {
            return;
        }
        let app = &self.ui.app;
        let texts = Texts::get(app);
        let model = |items: &[preview::Item]| {
            let rows: Vec<MenuItem> = items.iter().map(|i| crate::ui::menu_item(i, &texts)).collect();
            slint::ModelRc::new(slint::VecModel::from(rows))
        };
        let current = |items: &[preview::Item]| {
            items
                .iter()
                .position(|i| i.current)
                .map_or(-1, |i| i32::try_from(i).unwrap_or(-1))
        };
        app.set_device(current(&menus.0));
        app.set_mode(current(&menus.1));
        app.set_devices(model(&menus.0));
        app.set_modes(model(&menus.1));
        self.menus = Some(menus);
        if self.preview.preview_hidden() {
            // The device showing would open changed, and its stored range with it.
            self.show_range();
        }
        self.request_redraw();
    }

    /// Locks the toolbar's Mode and Color range while its device is recorded or streamed
    /// (recording FR-024, direct link FR-008).
    fn show_locks(&mut self) {
        let lock = self.preview.lock();
        let (locked, by_live) = (lock.is_some(), lock == Some(crate::preview::Lock::Live));
        if self.ui.app.get_choices_locked() != locked || self.ui.app.get_choices_locked_by_live() != by_live {
            self.ui.app.set_choices_locked(locked);
            self.ui.app.set_choices_locked_by_live(by_live);
            self.request_redraw();
        }
    }

    /// The preview's device: the open one, or while hidden the one showing would open.
    fn previews_device(&self) -> Option<&str> {
        self.preview
            .device()
            .or_else(|| self.preview.hidden_device())
            .map(|d| d.id.as_str())
    }

    /// Shows the Record panel's device rows when they changed (recording FR-007): a device came
    /// or left, the preview's device or its mode changed, a choice was saved, a recording began
    /// or ended.
    fn show_record_devices(&mut self) {
        self.show_stream_devices();
        let recorded = self.recordings.device.as_ref().map(|held| held.id.as_str());
        let rows = crate::record_panel::device_rows(
            self.preview.devices(),
            self.previews_device(),
            recorded,
            self.recordings.window.is_some(),
            &self.store.get(),
        );
        self.show_record_quality();
        if self.record_devices.as_ref() == Some(&rows) {
            return;
        }
        let texts = Texts::get(&self.ui.app);
        let model: Vec<RecordDevice> = rows
            .iter()
            .map(|row| RecordDevice {
                item: MenuItem {
                    checked: row.item.current,
                    ..crate::ui::menu_item(&row.item, &texts)
                },
                preview: row.preview,
            })
            .collect();
        Record::get(&self.ui.app).set_devices(slint::ModelRc::new(slint::VecModel::from(model)));
        self.record_devices = Some(rows);
        self.request_redraw();
    }

    /// A device picked in the Devices tab: saved as the recording's source (FR-007, FR-014),
    /// refused while recording (FR-004).
    fn pick_record_device(&mut self, index: usize) {
        if !self.recordings.machine.is_idle() {
            return;
        }
        let Some(id) = self
            .record_devices
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map(|row| row.id.clone())
        else {
            return;
        };
        let device = crate::record_panel::device_choice(&id, self.previews_device());
        self.drop_record_window();
        self.store.update(|s| {
            s.recording.source = settings::RecordSource::Device;
            s.recording.device = device;
        });
        self.show_record_devices();
        self.show_source_cards();
    }

    /// Shows the color range of the toolbar's device.
    fn show_range(&mut self) {
        let (choice, in_use) = self.preview.range(&self.store.get());
        let app = &self.ui.app;
        app.set_color_range(match choice {
            capture::RangeChoice::Auto => 0,
            capture::RangeChoice::Full => 1,
            capture::RangeChoice::Limited => 2,
        });
        app.set_range_full(in_use == Some(capture::Range::Full));
        app.set_range_known(in_use.is_some());
        self.request_redraw();
    }

    /// Shows the menus again even if unchanged: a select marks the row picked itself, which the
    /// preview may not follow.
    fn reset_menus(&mut self) {
        self.menus = None;
        self.audio_menus = None;
        self.record_devices = None;
        self.record_audio = None;
        self.record_quality = None;
        self.stream_rows = stream_rows::StreamRows::default();
        self.show_stream_audio();
        self.show_menus();
    }

    /// Shows the Audio select's menu and value when they changed (an
    /// audio device came or left, the default output changed, a video device opened or closed, a
    /// choice changed). The select's row is the input in use: none without a video device, so its
    /// value stays empty then.
    fn show_audio(&mut self) {
        // The live's Audio list takes the preview's input the first time one plays (US1 #1).
        self.show_stream_audio();
        let menus = {
            let Some(sound) = &self.sound else {
                return;
            };
            let settings = self.store.get();
            let controller = sound.controller();
            let mut menu = controller.menu(&settings);
            let mut tag = controller.tag();
            // A video state shows in the video area: the audio says nothing of it (FR-018), also
            // when its input left a moment before the video did.
            if !matches!(
                self.preview.state(),
                PreviewState::Opening(_) | PreviewState::Playing | PreviewState::NoSignal(_)
            ) {
                use crate::audio::Label;
                menu.retain(|i| !matches!(i.text, Label::Notice(_) | Label::Action(_)));
                tag = None;
            }
            AudioMenus {
                menu,
                value: controller.value(&settings),
                tag,
                endpoints: controller.exclusive_rows(&settings),
            }
        };
        if self.audio_menus.as_ref() == Some(&menus) {
            return;
        }
        let app = &self.ui.app;
        let texts = Texts::get(app);
        let model = |items: &[crate::audio::Item]| {
            let rows: Vec<MenuItem> = crate::ui::audio_items(items, &texts);
            slint::ModelRc::new(slint::VecModel::from(rows))
        };
        let current = menus
            .menu
            .iter()
            .position(|i| i.current && matches!(i.pick, Some(crate::audio::Pick::Input(_))))
            .map_or(-1, |i| i32::try_from(i).unwrap_or(-1));
        app.set_audio_current(current);
        app.set_audio_items(model(&menus.menu));
        app.set_audio_value(
            menus
                .value
                .as_ref()
                .map_or_else(Default::default, |label| crate::ui::audio_label(label, &texts)),
        );
        app.set_audio_off(menus.value == Some(crate::audio::Label::NoAudio));
        let (tag, tag_kind) = crate::ui::audio_tag(menus.tag, &texts);
        app.set_audio_tag(tag);
        app.set_audio_tag_kind(tag_kind.into());
        let prefs = app.global::<Prefs>();
        crate::ui::sync_rows(
            &prefs.get_audio_inputs(),
            crate::ui::endpoint_rows(&menus.endpoints.0),
            |m| prefs.set_audio_inputs(m),
        );
        crate::ui::sync_rows(
            &prefs.get_audio_outputs(),
            crate::ui::endpoint_rows(&menus.endpoints.1),
            |m| prefs.set_audio_outputs(m),
        );
        self.audio_menus = Some(menus);
        self.request_redraw();
    }

    /// Stores an Audio menu pick and hands it to the sound (FR-008, FR-009): the input choice per
    /// video device (`[devices."<id>"] audio`), the output for the app (`[audio] output`).
    fn audio_picked(&mut self, index: i32) {
        let pick = self
            .audio_menus
            .as_ref()
            .and_then(|menus| menus.menu.get(usize::try_from(index).ok()?)?.pick.clone());
        let Some(sound) = &mut self.sound else {
            return;
        };
        let event = match pick {
            Some(crate::audio::Pick::Input(choice)) => {
                let Some(video) = sound.controller().video().cloned() else {
                    log::warn!("audio menu: input {choice} picked without a video device");
                    return;
                };
                log::info!("audio input {choice} chosen for {}", video.id);
                let name = match &choice {
                    ::audio::choice::AudioChoice::Input(id) => {
                        sound.controller().known_name(id).map(|n| (id.clone(), n.to_string()))
                    }
                    _ => None,
                };
                self.store.update(|s| {
                    s.touch_device(&video.id, &video.base_name).audio = choice.to_string();
                    if let Some((id, name)) = &name {
                        s.touch_audio_device(id, name);
                    }
                });
                crate::audio::Event::Input(choice)
            }
            Some(crate::audio::Pick::Output(choice)) => {
                log::info!("audio output {choice} chosen");
                let name = match &choice {
                    ::audio::choice::OutputChoice::Device(id) => {
                        sound.controller().known_name(id).map(|n| (id.clone(), n.to_string()))
                    }
                    _ => None,
                };
                self.store.update(|s| {
                    s.audio.output = choice.to_string();
                    if let Some((id, name)) = &name {
                        s.touch_audio_device(id, name);
                    }
                });
                crate::audio::Event::Output(choice)
            }
            Some(crate::audio::Pick::Action(crate::audio::Action::TryAgain)) => crate::audio::Event::TryAgain,
            Some(crate::audio::Pick::Action(crate::audio::Action::OpenPrivacy)) => {
                platform::open_privacy(platform::Capability::Microphone);
                return;
            }
            None => {
                log::warn!("audio menu: row {index} picks nothing");
                return;
            }
        };
        sound.handle(event, &self.store.get());
    }

    /// Stores an endpoint's Exclusive box (`[audio_devices."<id>"] exclusive`, FR-014) and hands
    /// it to the sound, which reopens the side playing on it (FR-005).
    fn exclusive_changed(&mut self, id: String, on: bool) {
        let Some(sound) = &mut self.sound else {
            return;
        };
        log::info!("audio endpoint {id} exclusive {on}");
        let name = sound.controller().known_name(&id).unwrap_or(&id).to_string();
        self.store.update(|s| s.touch_audio_device(&id, &name).exclusive = on);
        sound.handle(crate::audio::Event::Exclusive(id), &self.store.get());
    }

    /// What a pick of row `index` of a menu does, if it does anything.
    fn picked(&self, modes: bool, index: i32) -> Option<preview::Pick> {
        let (devices, mode_rows) = self.menus.as_ref()?;
        let rows = if modes { mode_rows } else { devices };
        rows.get(usize::try_from(index).ok()?)?.pick.clone()
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::Open {
                device,
                mode,
                range,
                session,
            } => {
                // A new mode of the same device: the sound plays on (User Story 1 scenario 3).
                let same = self.source.as_ref().is_some_and(|source| source.id == device.id);
                self.close_video(!same);
                let acquired = self.sources.acquire(&device, &mode, range, Consumer::Preview);
                self.set_preview_feed(Some(crate::render::Feed {
                    session: acquired.number(),
                    fps: mode.fps_f64(),
                    gpu_performance: true,
                }));
                self.previewed = Some(Previewed {
                    device: device.id.clone(),
                    session,
                    asked: Instant::now(),
                });
                if let Some(sound) = &mut self.sound {
                    sound.video_opened(session, &device, &self.store.get());
                }
                self.source = Some(crate::stats::Source {
                    device: device.name.clone(),
                    id: device.id.clone(),
                    mode,
                    playing: None,
                });
                // A session the recording keeps plays already: the preview gets what it reported.
                if let crate::sources::Acquired::Joined { number, seen } = acquired {
                    self.joined(number, seen);
                }
            }
            Command::Close => self.close_session(),
            Command::Relist => self.relist(false),
            Command::SaveChoice { id, name } => {
                log::info!("device {id} remembered");
                self.store.update(|s| s.remember_device(&id, &name));
            }
            Command::SaveMode { id, name, choice } => {
                self.store
                    .update(|s| s.touch_device(&id, &name).mode = choice.to_string());
            }
            Command::SaveHidden(hidden) => self.store.update(|s| s.preview.hidden = hidden),
            Command::SetRange(range) => {
                if let Some(previewed) = &self.previewed {
                    self.sources.set_range(&previewed.device, range);
                }
            }
            Command::SaveRange { id, name, range } => {
                self.store
                    .update(|s| s.touch_device(&id, &name).color_range = preview::color_range(range));
            }
            Command::ShowRange => self.show_range(),
            Command::ShowState => self.show_preview_state(),
            Command::Notice {
                kind,
                device_id,
                name,
                open,
            } => self.event_notice(EventNotice::Device {
                kind,
                device: device_id,
                name,
                open,
            }),
        }
    }

    /// Tells the user of an event, a device joining or leaving (FR-027) or a screenshot's outcome
    /// (screenshot FR-008): in the app's balloon while the window has focus, else as a system
    /// notification, with the same texts.
    fn event_notice(&mut self, notice: EventNotice) {
        let texts = Texts::get(&self.ui.app);
        let text = notice.text(&texts);
        let action = notice.action();
        let summary = match &notice {
            EventNotice::Device {
                kind,
                device,
                name,
                open,
            } => format!("{name} ({device}) {kind:?}, open {open}"),
            other => format!("{other:?}"),
        };
        let label = action.as_ref().map(|a| a.label(&texts)).unwrap_or_default();
        let tag = action.as_ref().map(NoticeAction::tag).unwrap_or_default();
        if self.focused && self.window.is_some() {
            log::info!("notice: {summary} -> app");
            self.event_notice_serial += 1;
            let app = &self.ui.app;
            app.set_event_notice_kind(notice.kind().into());
            app.set_event_notice_text(text);
            app.set_event_notice_action_label(label);
            app.set_event_notice_tag(tag.into());
            app.set_event_notice_serial(self.event_notice_serial);
            self.event_notice = Some(notice);
            self.request_redraw();
        } else {
            let shown = platform::notify(&platform::Notice {
                title: text.into(),
                action: action.is_some().then(|| label.into()),
                tag,
            });
            let to = if shown {
                "system"
            } else {
                "nowhere (system notifications unavailable)"
            };
            log::info!("notice: {summary} -> {to}");
        }
    }

    /// Starts the hotkeys with the settings' keys (screenshot T018): after the window exists, and
    /// also when the app starts hidden in the tray (FR-015).
    fn start_hotkeys(&mut self) {
        let proxy = self.proxy.clone();
        let texts = Texts::get(&self.ui.app);
        let hotkeys = crate::hotkeys::AppHotkeys::start(
            &self.store.get().hotkeys,
            |action| hotkey_description(&texts, action),
            move |event| {
                let _ = proxy.send_event(UserEvent::Hotkey(event));
            },
        );
        self.hotkeys = Some(hotkeys);
        self.show_hotkeys();
    }

    /// Shows the keys: the Hotkeys category's rows (FR-016) and the buttons' tooltips, which
    /// name the key the user set, also when the system refused it (FR-011); where the desktop
    /// owns the keys (Wayland portal), the desktop's keys as it names them. Called after every
    /// change, after every hotkey event but a press, and after a language switch (the key names
    /// are the locale's).
    fn show_hotkeys(&self) {
        let Some(hotkeys) = &self.hotkeys else {
            return;
        };
        let texts = Texts::get(&self.ui.app);
        let by_desktop = hotkeys.by_desktop();
        let setting = |key: Option<platform::Hotkey>| key.map(|key| key_text(&texts, key)).unwrap_or_default();
        let shown = |action: &str, key: Option<platform::Hotkey>| {
            if by_desktop {
                hotkeys.desktop_key(action).unwrap_or_default().to_string()
            } else {
                setting(key)
            }
        };
        let recording = hotkeys.recording();
        let rows: Vec<HotkeyRowData> = hotkeys
            .bindings()
            .iter()
            .map(|&(action, key)| {
                let default = crate::hotkeys::default_key(action);
                let refusal = match recording {
                    Some((recorded, refusal)) if recorded == action => refusal,
                    _ => None,
                };
                HotkeyRowData {
                    action: action.into(),
                    name: hotkey_description(&texts, action).into(),
                    key: shown(action, key).into(),
                    default_key: setting(default).into(),
                    is_default: key == default,
                    recording: recording.is_some_and(|(recorded, _)| recorded == action),
                    refusal: refusal
                        .map(|refusal| refusal_text(&texts, refusal))
                        .unwrap_or_default()
                        .into(),
                }
            })
            .collect();
        let prefs = self.ui.app.global::<Prefs>();
        prefs.set_hotkeys(slint::ModelRc::new(slint::VecModel::from(rows)));
        prefs.set_hotkeys_window_only(hotkeys.window_only());
        prefs.set_hotkeys_by_desktop(by_desktop);
        self.ui
            .app
            .set_screenshot_key(shown(crate::hotkeys::SCREENSHOT, hotkeys.key(crate::hotkeys::SCREENSHOT)).into());
        self.ui
            .app
            .set_record_key(shown(crate::hotkeys::RECORD, hotkeys.key(crate::hotkeys::RECORD)).into());
        self.ui
            .app
            .set_live_key(shown(crate::hotkeys::LIVE, hotkeys.key(crate::hotkeys::LIVE)).into());
    }

    /// Saves `action`'s key in the settings file (FR-018).
    fn save_hotkey(&self, action: &str, key: Option<platform::Hotkey>) {
        self.store
            .update(|s| crate::hotkeys::set_setting(&mut s.hotkeys, action, key));
    }

    /// A control of the Hotkeys category (FR-016).
    fn hotkey_ui(&mut self, ui: HotkeyUi) {
        let Some(hotkeys) = &mut self.hotkeys else {
            return;
        };
        match ui {
            HotkeyUi::Record(_) if hotkeys.by_desktop() => {
                let opened = hotkeys.configure();
                self.ui
                    .app
                    .global::<Prefs>()
                    .set_hotkeys_desktop_dialog_missing(!opened);
            }
            HotkeyUi::Record(action) => {
                if hotkeys.recording().is_some_and(|(recorded, _)| recorded == action) {
                    hotkeys.cancel_recording();
                } else {
                    hotkeys.start_recording(&action);
                }
            }
            HotkeyUi::Cancel => hotkeys.cancel_recording(),
            HotkeyUi::Clear(action) => {
                hotkeys.clear(&action);
                self.save_hotkey(&action, None);
            }
            HotkeyUi::Reset(action) => {
                let key = hotkeys.reset(&action);
                self.save_hotkey(&action, key);
            }
        }
        self.show_hotkeys();
        self.request_redraw();
    }

    /// The Folders category's rows (screenshot FR-020, FR-022, recording FR-033): the dialog's
    /// answer is kept as an absolute path, Reset keeps `"default"`. One folder dialog at a time.
    fn folder_ui(&mut self, folder: Folder, ui: FolderUi) {
        let current = folder.path(folder.setting(&self.store.get()));
        let name = folder.name();
        match ui {
            FolderUi::Change => {
                let Some(window) = self.window.clone() else {
                    return;
                };
                if self.picking_folder {
                    return;
                }
                let proxy = self.proxy.clone();
                let shown = platform::pick_folder(&window, &current, move |picked| {
                    let _ = proxy.send_event(UserEvent::FolderUi(folder, FolderUi::Picked(picked)));
                });
                self.picking_folder = shown;
                let prefs = self.ui.app.global::<Prefs>();
                prefs.set_folder_picker_row(folder.row());
                prefs.set_folder_picker_missing(!shown);
            }
            FolderUi::Picked(picked) => {
                self.picking_folder = false;
                let Some(path) = picked else {
                    return;
                };
                let Some(text) = path.is_absolute().then(|| path.to_str()).flatten() else {
                    log::warn!(
                        "{name} folder {} cannot be kept (not absolute or not UTF-8)",
                        path.display()
                    );
                    return;
                };
                let text = crate::screenshot::picked_folder(text);
                log::info!("{name} folder: {text}");
                self.store.update(|s| *folder.setting_mut(s) = text.to_string());
            }
            // The folder is made at the first screenshot or recording: Open makes it too, as they
            // would, so the file manager has something to show (screenshot FR-021; a recording's
            // Start makes it with its parents).
            FolderUi::Open => {
                let made = match folder {
                    Folder::Screenshots => crate::screenshot::make_folder(&current).map_err(|e| format!("{e:?}")),
                    Folder::Recordings => std::fs::create_dir_all(&current).map_err(|e| e.to_string()),
                };
                if let Err(err) = made {
                    log::warn!("{name} folder {}: {err}", current.display());
                }
                platform::open_folder(&current);
            }
            FolderUi::Reset => {
                log::info!("{name} folder: default");
                self.store
                    .update(|s| *folder.setting_mut(s) = settings::DEFAULT_FOLDER.to_string());
            }
        }
        show_folders(&self.ui, &self.store.get());
        self.request_redraw();
    }

    /// A key event of the window while a key is being recorded (FR-016, FR-017): it goes to the
    /// recorder, not to Slint (Esc cancels the recording, it does not close the panel).
    fn record_hotkey(&mut self, event: &winit::event::KeyEvent) {
        let Some(hotkeys) = &mut self.hotkeys else {
            return;
        };
        if let Some(crate::hotkeys::Recorded::Accepted { action, key }) = hotkeys.record(event) {
            self.save_hotkey(action, Some(key));
        }
        self.show_hotkeys();
        self.request_redraw();
    }

    /// Runs a hotkey's action.
    fn hotkey_action(&mut self, action: &str) {
        log::info!("hotkeys: {action} pressed");
        match action {
            crate::hotkeys::SCREENSHOT => self.request_screenshot(),
            crate::hotkeys::RECORDING_SCREENSHOT => self.request_output_screenshot(ScreenConsumer::Recording),
            crate::hotkeys::LIVE_SCREENSHOT => self.request_output_screenshot(ScreenConsumer::Live),
            crate::hotkeys::RECORD => self.record_key_pressed(),
            crate::hotkeys::LIVE => self.go_live(crate::live::GoFrom::Hotkey),
            _ => {}
        }
    }

    /// A screenshot is asked for (screenshot FR-001; by the hotkey, the dock button and
    /// `--screenshot-every`): the video thread hands over the next frame it presents, which a
    /// short-lived thread passes back to the event loop.
    fn request_screenshot(&mut self) {
        // Hidden to the tray the device is closed, though the state still reads Playing.
        let shows_image =
            !self.preview.hidden() && (self.test_video.is_some() || self.preview.state() == PreviewState::Playing);
        match self.screenshots.request(shows_image) {
            // No sound and no notice: the missing click tells it (FR-008).
            Err(refused) => log::info!("screenshot: not taken ({refused:?})"),
            Ok(crate::screenshot::Command::Take(serial)) => {
                let (reply, answer) = std::sync::mpsc::channel();
                let asked = Instant::now();
                self.inbox.request_still(serial, reply);
                let proxy = self.proxy.clone();
                let spawned = std::thread::Builder::new()
                    .name("screenshot wait".into())
                    .spawn(move || {
                        let frame = answer.recv().ok().flatten().map(Arc::new);
                        let _ = proxy.send_event(UserEvent::Still { serial, asked, frame });
                    });
                if let Err(err) = spawned {
                    log::warn!("screenshot {serial}: cannot wait for its frame: {err}");
                    self.screenshots.not_taken(serial);
                }
            }
            Ok(command) => log::warn!("screenshot: unexpected {command:?}"),
        }
    }

    /// The recording or live screenshot (recording FR-036, direct link FR-036): the output's next
    /// frame at its own size, saved as a screenshot is (PNG, clipboard, notice, flash, sound);
    /// "Not recording" or "Not live" when that output does not run.
    fn request_output_screenshot(&mut self, output: ScreenConsumer) {
        let (runs, recorder) = match output {
            ScreenConsumer::Recording => (
                self.recordings.machine.is_recording(),
                self.recordings.running.as_ref().map(|running| &running.recorder),
            ),
            ScreenConsumer::Live => (self.lives.machine.is_live(), self.lives.recorder()),
        };
        if !runs {
            log::info!("screenshot: {output:?} does not run");
            self.event_notice(match output {
                ScreenConsumer::Recording => EventNotice::NotRecording,
                ScreenConsumer::Live => EventNotice::NotLive,
            });
            return;
        }
        let Some(recorder) = recorder else {
            // An Apply is between its two pipelines: no frame, and as for any other missing one
            // the missing click tells it (screenshot FR-008).
            log::info!("screenshot: {output:?} has no pipeline now");
            return;
        };
        match self.screenshots.request(true) {
            Err(refused) => log::info!("screenshot: {output:?} not taken ({refused:?})"),
            Ok(crate::screenshot::Command::Take(serial)) => {
                let asked = Instant::now();
                let proxy = self.proxy.clone();
                recorder.still(move |still| {
                    let _ = proxy.send_event(UserEvent::OutputStill {
                        serial,
                        asked,
                        output,
                        still,
                    });
                });
            }
            Ok(command) => log::warn!("screenshot: unexpected {command:?}"),
        }
    }

    /// The `output`'s recorder answered screenshot `serial`.
    fn output_still(&mut self, serial: u64, asked: Instant, output: ScreenConsumer, still: Option<capture::Still>) {
        let Some(still) = still else {
            log::info!("screenshot {serial}: no {output:?} frame");
            self.screenshots.not_taken(serial);
            return;
        };
        self.inbox.flash();
        self.shot_taken(serial, asked, crate::screenshot::Image::Still(still, output));
    }

    /// The video thread answered screenshot `serial`.
    fn still(&mut self, serial: u64, asked: Instant, frame: Option<Arc<crate::render::Frame>>) {
        let Some(frame) = frame else {
            log::info!("screenshot {serial}: no frame");
            self.screenshots.not_taken(serial);
            return;
        };
        self.shot_taken(serial, asked, crate::screenshot::Image::Frame(frame));
    }

    /// Screenshot `serial`'s image came: the sound now, then the worker writes and copies it.
    fn shot_taken(&mut self, serial: u64, asked: Instant, image: crate::screenshot::Image) {
        let mut image = Some(image);
        // Until the answer reached the event loop; the worker logs it with the rest.
        let taken = asked.elapsed();
        // The folder and the file name's time are the ones at the frame's arrival.
        let time = crate::screenshot::LocalTime::at(SystemTime::now());
        let folder = crate::screenshot::folder(&self.store.get().screenshot.folder);
        for command in self.screenshots.taken(serial) {
            match command {
                // FR-010: the sound starts when the frame is taken.
                crate::screenshot::Command::PlaySound => {
                    if let Some(sound) = &mut self.sound {
                        sound.play(::audio::sound::Sound::Screenshot, &self.store.get());
                    }
                }
                crate::screenshot::Command::Write(serial) => {
                    let Some(frame) = image.take() else {
                        continue;
                    };
                    let job = crate::screenshot::Job {
                        serial,
                        frame,
                        taken,
                        folder: folder.clone(),
                        time,
                    };
                    self.write_screenshot(job);
                }
                crate::screenshot::Command::Take(_) => {}
            }
        }
    }

    /// Hands a taken frame to the `screenshot` thread, started at the first screenshot with the
    /// clipboard (research R4, R5); its outcome comes back as [`UserEvent::Written`].
    fn write_screenshot(&mut self, job: crate::screenshot::Job) {
        if self.screenshot_worker.is_none() {
            let clipboard = platform::Clipboard::start();
            let proxy = self.proxy.clone();
            let started = crate::screenshot::Worker::start(
                Box::new(move |width, height, rgba, timeout| clipboard.set_image(width, height, rgba, timeout)),
                move |serial, written| {
                    let _ = proxy.send_event(UserEvent::Written { serial, written });
                },
            );
            match started {
                Ok(worker) => self.screenshot_worker = Some(worker),
                Err(err) => log::warn!("screenshot: cannot start its thread: {err}"),
            }
        }
        let serial = job.serial;
        let queued = match &self.screenshot_worker {
            Some(worker) => worker.write(job),
            None => false,
        };
        if !queued {
            // The sound already played: the notice tells that nothing came of it.
            log::warn!("screenshot {serial}: no worker to write it");
            self.screenshot_worker = None;
            let notice = self.screenshots.written(
                serial,
                crate::screenshot::Written {
                    saved: Err(crate::notices::Reason::WriteError),
                    copied: false,
                },
            );
            self.event_notice(notice);
        }
    }

    /// Shows the preview's state in the video area, in the current language.
    fn show_preview_state(&mut self) {
        let state = self.preview.state();
        let name = match &state {
            PreviewState::Blocked { device, .. } => {
                device.as_deref().map(|id| self.preview.name(id)).unwrap_or_default()
            }
            PreviewState::Opening(id)
            | PreviewState::InUse(id)
            | PreviewState::Disconnected(id)
            | PreviewState::NoSignal(id)
            | PreviewState::Failed(id) => self.preview.name(id),
            PreviewState::NoDevices | PreviewState::Playing | PreviewState::NoSource | PreviewState::Hidden => {
                String::new()
            }
        };
        let (id, title, detail) =
            crate::ui::state_message(&state, &name, platform::IS_WINDOWS, &Texts::get(&self.ui.app));
        // View in preview: the recording's or the live's source and its states (recording FR-015).
        let (id, title, detail) = match self.viewed() {
            Some(viewed) => crate::ui::viewed_message(viewed.shows, &viewed.name, &Texts::get(&self.ui.app)),
            None => (id, title, detail),
        };
        // Before the monitor's first list the video area waits as when opening (no message),
        // unless the user hid the preview: that state shows at once (preview extras FR-011).
        let id = if self.viewing.is_none()
            && !self.preview.listed()
            && self.monitor_devices.is_some()
            && !self.preview.preview_hidden()
        {
            "opening"
        } else {
            id
        };
        let app = &self.ui.app;
        let button = preview::preview_button(&state, self.preview.preview_hidden());
        app.set_preview_hidden(button.icon == preview::PreviewIcon::Hidden);
        app.set_preview_enabled(button.enabled);
        app.set_preview_state(id.into());
        app.set_state_title(title.into());
        // Hidden while the recording holds a device: "Recording continues" (spec #6 FR-008).
        let detail = if id == "hidden" && self.recording_continues() {
            Texts::get(app).get_recording_continues().to_string()
        } else {
            detail
        };
        app.set_state_detail(detail.into());
        // The range is named only while video shows (preview extras FR-010b).
        self.show_range();
        self.show_info();
        // The audio state hides behind a video state (FR-018).
        self.show_audio();
        self.update_awake();
    }

    /// Keeps the displays on while a device's video plays in a window on screen, and only then
    /// (device preview FR-035): also the device of a recording or a live shown by View in preview,
    /// not a screen or window, which is this PC's own.
    fn update_awake(&mut self) {
        let playing = match self.viewing {
            Some(consumer) => self.device_plays(consumer),
            None => self.preview.state() == PreviewState::Playing,
        };
        let window = self.window.as_ref().filter(|w| playing && on_screen(w));
        match window {
            Some(window) if self.awake.is_none() => {
                self.awake = Some(platform::keep_displays_on(window));
                log::info!("displays kept on");
            }
            None if self.awake.take().is_some() => log::info!("displays left to the system"),
            _ => {}
        }
    }

    /// Shows the info bubbles (FR-016) while a device plays: its name and mode, and the frame rate
    /// and latency of the video thread's last second once one with frames came; empty (hidden)
    /// otherwise.
    fn show_info(&mut self) {
        let app = &self.ui.app;
        let texts = Texts::get(app);
        // After the video's fade-in, and with the first second's frame rate and latency, so the
        // four bubbles slide in together (preview extras FR-017).
        // View in preview: the recording's source (recording FR-015).
        let viewed = self.viewed();
        let shown = match &viewed {
            Some(viewed) => viewed
                .mode()
                .filter(|_| viewed.shows == view::Shows::Video)
                .map(|mode| (viewed.name.clone(), mode)),
            None => self
                .source
                .as_ref()
                .filter(|_| self.preview.state() == PreviewState::Playing)
                .map(|s| (s.device.clone(), s.mode.clone())),
        };
        let playing = shown.is_some() && self.info_at.is_none();
        self.info_ready |= playing && self.second.latency_ms.is_some();
        let source = shown.as_ref().filter(|_| playing && self.info_ready);
        let (name, size, tag, tag_kind, aspect) = source.map_or_else(Default::default, |(device, mode)| {
            let tags = mode.tags();
            let (tag, kind) = match tags.name {
                Some(name) => (
                    name.into(),
                    tags.family.map_or_else(|| "custom".into(), |f| f.to_string().into()),
                ),
                None => (texts.get_custom_resolution(), "custom".into()),
            };
            let aspect = tags.aspect.to_string().into();
            (device.as_str().into(), mode.size_text().into(), tag, kind, aspect)
        });
        let (fps, latency, parts) = match (source, self.second.latency_ms) {
            (Some((_, mode)), Some(measured)) => {
                let overlay = self.store.get().overlay;
                // The estimate (data-model.md "Latency estimate"): no platform call reports
                // variable refresh in this spec, so `vrr` is false; the calibration absorbs it.
                let platform = latency::Platform::current();
                let estimated = latency::estimate(
                    platform,
                    Duration::from_secs_f64(1.0 / mode.fps_f64()),
                    self.monitor_refresh.unwrap_or(Duration::from_secs_f64(1.0 / 60.0)),
                    false,
                    platform.calibration(),
                );
                let measured = Duration::from_secs_f64(measured / 1e3);
                (
                    latency::fps_text(overlay.fps, self.second.presented, mode.fps),
                    latency::latency_text(overlay.latency, measured, estimated),
                    Some(latency::LatencyParts::new(measured, estimated)),
                )
            }
            _ => Default::default(),
        };
        app.set_info_source(name);
        app.set_info_mode(size);
        app.set_info_mode_tag(tag);
        app.set_info_mode_tag_kind(tag_kind);
        app.set_info_mode_aspect(aspect);
        app.set_info_fps(fps.into());
        app.set_info_latency(latency.into());
        let parts = parts.unwrap_or(latency::LatencyParts {
            measured: String::new(),
            estimated: String::new(),
            total: String::new(),
        });
        app.set_info_latency_measured(parts.measured.into());
        app.set_info_latency_estimated(parts.estimated.into());
        app.set_info_latency_total(parts.total.into());
        self.request_redraw();
    }

    fn close_session(&mut self) {
        self.close_video(true);
    }

    /// Closes the video session; `audio`: its sound closes with it (not when the same device
    /// opens again at once, where the next open hands the sound on).
    fn close_video(&mut self, audio: bool) {
        self.set_preview_feed(None);
        // While viewing the recording's or the live's source, its frames stay (recording FR-015).
        if self.viewing.is_none() {
            self.inbox.clear_video();
            self.new_source_info();
        }
        self.source = None;
        if let Some(previewed) = self.previewed.take() {
            // The session closes unless the recording keeps it (recording research R1).
            self.sources.release(&previewed.device, Consumer::Preview);
            // The audio follows the video session (FR-018).
            if audio && let Some(sound) = &mut self.sound {
                sound.video_closed(previewed.session, &self.store.get());
            }
        }
    }

    /// The next source's bubbles wait for its own first second (preview extras FR-017).
    fn new_source_info(&mut self) {
        self.second = crate::stats::Summary::EMPTY;
        self.info_ready = false;
    }

    /// The preview joined a session that was already open (kept by the recording): it gets the
    /// events the session sent before, under its own number.
    fn joined(&mut self, number: u64, seen: crate::sources::Seen) {
        log::info!("preview: joined the running session {number}");
        if let Some((format, matrix)) = seen.playing {
            self.session_event(number, capture::SessionEvent::Playing { format, matrix });
        }
        if let Some(range) = seen.range {
            self.session_event(number, capture::SessionEvent::Range(range));
        }
        if seen.first_frame {
            self.session_event(number, capture::SessionEvent::FirstFrame);
        }
    }

    /// A session event: the hub keeps what it reports; for the preview's session, the time from
    /// the choice to the first frame is logged (SC-004), then the preview gets it with its own
    /// session number. Events of other sessions (a closed one, one only the recording holds) do
    /// not reach the preview. A session lost to No signal that no preview opened again opens
    /// again for the recording or the live (hardening FR-002).
    fn session_event(&mut self, number: u64, event: capture::SessionEvent) {
        let signal = event == capture::SessionEvent::Error(capture::DeviceError::NoSignal);
        let device = self.sources.event(number, &event).map(str::to_string);
        if let Some(device) = &device {
            self.recorded_session_event(device, &event);
            self.streamed_session_event(device, &event);
        }
        self.previewed_session_event(number, event);
        if signal && let Some(device) = device {
            self.sources.retry_signal(&device);
        }
    }

    /// [`Self::session_event`] for the preview's session.
    fn previewed_session_event(&mut self, number: u64, event: capture::SessionEvent) {
        let Some(previewed) = &self.previewed else {
            return;
        };
        if self.sources.number(&previewed.device) != Some(number) {
            return;
        }
        let session = previewed.session;
        if event == capture::SessionEvent::FirstFrame {
            log::info!(
                "session {number}: first frame {:.0} ms after the choice",
                previewed.asked.elapsed().as_secs_f64() * 1e3
            );
        }
        let range = match &event {
            capture::SessionEvent::Playing { format, matrix } => {
                if let Some(source) = &mut self.source {
                    source.playing = Some((*format, *matrix));
                }
                None
            }
            capture::SessionEvent::Range(range) => Some(*range),
            _ => None,
        };
        self.preview_event(preview::Event::Session { session, event });
        // The session sends the range in use right after `Playing` and on each change.
        if let (Some(range), true) = (range, self.options.stats) {
            let auto = self.preview.range(&self.store.get()).0 == capture::RangeChoice::Auto;
            if let Some(line) = self.source.as_ref().and_then(|s| s.line(range, auto)) {
                crate::render::print_stats(&line);
            }
        }
    }

    fn tray_labels(&self) -> Labels {
        let texts = Texts::get(&self.ui.app);
        Labels {
            title: texts.get_app_name().into(),
            open: texts.get_tray_open().into(),
            quit: texts.get_tray_quit().into(),
            record: texts.get_tray_record().into(),
            stop_recording: texts.get_tray_stop_recording().into(),
            live: texts.get_tray_live().into(),
            stop_live: texts.get_tray_stop_live().into(),
        }
    }

    /// Closing the window: hidden in the tray while there is one, else the app quits (FR-014,
    /// FR-014a). Hidden, the video thread stops presenting.
    fn close(&mut self) {
        let (Some(window), Some(_)) = (self.window.clone(), &self.tray) else {
            // A recording is finished first (recording T020).
            self.quit();
            return;
        };
        window.set_visible(false);
        self.inbox.set_shown(false);
        self.update_awake();
        if let Some(video) = &self.video {
            video.set_visible(false);
        }
        self.preview_event(preview::Event::Hidden);
        // Wayland cannot hide a window: it stayed on screen, frozen. It goes instead (research R11).
        if window.is_visible().is_none() {
            self.destroy_window(window);
        }
        log::info!("window hidden in the tray");
    }

    /// Destroys the window to hide it where it cannot be hidden: its placement is saved, the video
    /// thread stops before the window goes (it holds the surface), and the UI forgets the pointer.
    fn destroy_window(&mut self, window: Arc<Window>) {
        if std::mem::take(&mut self.placement_changed) {
            self.save_placement(&window);
        }
        self.reopen_fullscreen = window.fullscreen().is_some() && self.leave_fullscreen_at.is_none();
        if let Some(mut video) = self.video.take() {
            video.stop();
        }
        self.snap = None;
        self.snap_button = None;
        // It holds the window's surface.
        self.awake = None;
        self.window = None;
        drop(window);
        self.monitor = None;
        self.resize = None;
        self.awaiting_size = false;
        self.leave_fullscreen_at = None;
        self.snapped_rect = None;
        self.scene = None;
        self.ui.app.global::<WindowState>().set_fullscreen(false);
        self.ui.window_gone();
        self.window_gone = true;
    }

    /// The system message `renderer-unavailable` (FR-036): its title and text in the resolved
    /// language.
    pub fn renderer_unavailable(&self) -> (slint::SharedString, slint::SharedString) {
        let texts = Texts::get(&self.ui.app);
        (texts.get_app_name(), texts.get_renderer_unavailable())
    }

    /// The command line this run started with.
    pub fn options(&self) -> &StartupOptions {
        &self.options
    }

    /// Queues a notice; it shows at once if none is on screen.
    pub fn notify(&mut self, notice: crate::notices::Notice) {
        if self.notices.push(notice) {
            self.show_notice();
        }
    }

    fn show_notice(&mut self) {
        let app = &self.ui.app;
        match self.notices.current() {
            Some(n) => {
                app.set_notice_kind(match n.kind {
                    Kind::Info => NoticeKind::Info,
                    Kind::Warning => NoticeKind::Warning,
                });
                let texts = Texts::get(app);
                app.set_notice_title((n.title)(&texts));
                app.set_notice_text((n.text)(&texts, &n.arg));
                app.set_notice_visible(true);
            }
            None => app.set_notice_visible(false),
        }
        self.request_redraw();
    }

    /// Shows the interface in `language` within this main loop turn (FR-022): Slint's texts and
    /// the ones Rust handed out (tray menu, window title, the notice on screen).
    fn apply_language(&mut self, language: &str) {
        let started = Instant::now();
        crate::ui::select_language(language);
        let stages = self.options.stats || present_log::enabled();
        if stages {
            let ms = started.elapsed().as_secs_f64() * 1e3;
            present_log::stage(Stage::Catalog, ms, self.options.stats);
        }
        let catalog_end = Instant::now();
        if let Some(tray) = &self.tray {
            tray.set_labels(&self.tray_labels());
        }
        if let Some(window) = &self.window {
            window.set_title(Texts::get(&self.ui.app).get_app_name().as_str());
        }
        set_language_items(&self.ui);
        if let Some(hotkeys) = &mut self.hotkeys {
            let texts = Texts::get(&self.ui.app);
            hotkeys.register(|action| hotkey_description(&texts, action));
        }
        self.show_hotkeys();
        // The menus' named texts are read again from the new catalog.
        self.reset_menus();
        self.show_notice();
        if let Some(notice) = &self.event_notice {
            let texts = Texts::get(&self.ui.app);
            self.ui.app.set_event_notice_text(notice.text(&texts));
            let label = notice.action().map(|a| a.label(&texts)).unwrap_or_default();
            self.ui.app.set_event_notice_action_label(label);
        }
        self.show_preview_state();
        if stages {
            let ms = catalog_end.elapsed().as_secs_f64() * 1e3;
            present_log::stage(Stage::Property, ms, self.options.stats);
            self.language_stages = true;
        }
        self.switch = Some((format!("language switch {language}"), started));
        self.request_redraw();
    }

    /// Shows the dark or light theme the setting and the system's theme give (FR-016, FR-017);
    /// the logo, shadows and backdrop follow `Theme.dark`. A change after the start is logged as
    /// `theme switch` when its first UI image goes to the video thread (SC-005).
    fn apply_theme(&mut self) {
        let dark = theme::resolve(self.store.get().general.theme, self.system_theme);
        let tokens = self.ui.app.global::<UiTheme>();
        if tokens.get_dark() == dark {
            return;
        }
        let started = Instant::now();
        tokens.set_dark(dark);
        if self.window.is_some() {
            let name = if dark { "dark" } else { "light" };
            self.switch = Some((format!("theme switch {name}"), started));
        }
        self.request_redraw();
    }

    fn system_theme_changed(&mut self, system: Option<SystemTheme>) {
        log::info!("system theme {system:?}");
        self.system_theme = system;
        self.apply_theme();
    }

    /// The watermark's color and opacity for the scene: the ground's text tone (white on the dark
    /// theme and on black, black on the light theme) at 6%, none when off (data-model.md "Video
    /// backdrop").
    fn watermark(&self) -> [f32; 4] {
        if !self.backdrop.watermark {
            return [0.0; 4];
        }
        let light = !self.backdrop.black && !self.ui.app.global::<UiTheme>().get_dark();
        let tone = if light { 0.0 } else { 1.0 };
        [tone, tone, tone, WATERMARK_OPACITY]
    }

    /// The shadow's strength: half on the light theme's ground, where a black shadow looks dirty;
    /// none when off. With ambient light it is the full strength: the video thread multiplies it
    /// by the ambient light's toggle fade (`Scene.shadow_ambient`, preview extras FR-005).
    fn shadow_strength(&self) -> f32 {
        if !self.backdrop.shadow {
            0.0
        } else if !self.backdrop.black && !self.ui.app.global::<UiTheme>().get_dark() {
            0.5
        } else {
            1.0
        }
    }

    /// Applies the video background and watermark settings: the scene and the state messages'
    /// tones (light text on black in both themes).
    fn apply_backdrop(&mut self) {
        self.backdrop = Backdrop::from(&self.store.get().preview);
        self.ui.app.set_video_black(self.backdrop.black);
        self.request_redraw();
    }

    /// Saves and shows the ambient light's state and intensity (FR-001, FR-001a); the next scene
    /// carries them.
    fn set_ambient(&mut self, intensity: u8, on: bool) {
        self.store.update(|s| {
            s.preview.ambient = on;
            s.preview.ambient_intensity = intensity;
        });
        self.ui.app.set_ambient(on);
        self.ui.app.set_ambient_intensity(i32::from(intensity));
        self.apply_backdrop();
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Shows the window for another start (FR-013): out of the tray or the taskbar, then to the
    /// front where the platform allows it (winit's focus needs a visible, restored window; on
    /// Wayland the activation token of the click that asked for it, research R15). Before
    /// the window exists there is nothing to do: it is about to be shown. A window destroyed to
    /// hide it is made again (research R11).
    fn show_window(&mut self, event_loop: &ActiveEventLoop) {
        self.preview_event(preview::Event::Shown);
        if self.window.is_none() && std::mem::take(&mut self.window_gone) {
            let Some(window) = self.open_window(event_loop) else {
                return;
            };
            self.window = Some(window.clone());
            if std::mem::take(&mut self.reopen_fullscreen) {
                self.set_fullscreen(&window, true);
            }
            self.update_ui();
            window.set_visible(true);
            self.update_shown();
            platform::raise_window(&window);
            log::info!("window made again out of the tray");
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };
        if let Some(video) = &self.video {
            video.set_visible(true);
        }
        window.set_visible(true);
        window.set_minimized(false);
        self.update_shown();
        platform::raise_window(&window);
        self.request_redraw();
    }

    /// Tells the video thread whether the window is on screen, for Follow the monitor (research
    /// R9). Where the system does not say, it counts as on screen.
    fn update_shown(&mut self) {
        if let Some(w) = &self.window {
            self.inbox.set_shown(on_screen(w));
        }
        self.update_awake();
    }

    /// Reads the refresh interval of the monitor the window is on, when it is another monitor:
    /// reading it is slow on Windows, and a window move sends many events.
    fn update_refresh(&mut self, window: &Window) {
        let monitor = window.current_monitor();
        if monitor == self.monitor {
            return;
        }
        self.monitor = monitor;
        if let Some(mhz) = self
            .monitor
            .as_ref()
            .and_then(|m| m.refresh_rate_millihertz())
            .filter(|r| *r > 0)
        {
            self.refresh = Duration::from_secs_f64(1000.0 / f64::from(mhz));
            self.monitor_refresh = Some(self.refresh);
        } else {
            self.monitor_refresh = None;
        }
        // The video thread presents UI changes between slow video frames when a refresh fits
        // (research R16).
        self.inbox.set_refresh(self.refresh);
    }

    /// Advances timers and animations, draws the UI if Slint says it changed, and hands it to the
    /// video thread with the scene when either changed.
    fn update_ui(&mut self) {
        let Some(video) = &self.video else { return };
        self.ui.update_timers();
        let mut image = self.ui.draw_if_needed();
        if let Some(image) = &mut image
            && std::mem::take(&mut self.language_stages)
        {
            image.language = true;
            present_log::stage(Stage::Draw, image.draw_ms, self.options.stats);
        }
        let size = self.ui.size();
        let scene = Scene {
            video: self.ui.video_area(),
            backdrop: if self.backdrop.black {
                [0.0; 3]
            } else {
                self.ui.backdrop()
            },
            watermark: self.watermark(),
            shadow: [self.ui.scale(), self.shadow_strength()],
            shadow_ambient: self.backdrop.shadow_ambient,
            ambient: self.backdrop.ambient,
            ambient_intensity: f32::from(self.backdrop.ambient_intensity) / 100.0,
            size: (size.width, size.height),
        };
        if image.is_some() || self.scene != Some(scene) {
            if image.is_some()
                && let Some((label, started)) = self.switch.take()
            {
                log::info!("{label} {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
            }
            video.inbox().send_ui(image, scene);
            self.scene = Some(scene);
            self.last_ui = Instant::now();
        }
        self.sync_snap_button();
        if let Some(w) = self.window.clone() {
            self.update_cursor(&w);
        }
    }

    /// Hands the maximize button's rectangle, as just laid out, to the snap layouts flyout
    /// (FR-011). None in fullscreen (no title bar) and while a menu is open (it takes every click).
    fn sync_snap_button(&mut self) {
        let (Some(snap), Some(w)) = (&self.snap, &self.window) else {
            return;
        };
        let app = &self.ui.app;
        let shown = w.fullscreen().is_none() && !app.global::<Menus>().get_open();
        let button = shown
            .then(|| {
                let position = PhysicalPosition::new(app.get_max_button_x(), app.get_max_button_y());
                let size = PhysicalSize::new(
                    u32::try_from(app.get_max_button_width()).unwrap_or(0),
                    u32::try_from(app.get_max_button_height()).unwrap_or(0),
                );
                frame::snap_button(position, size, w.scale_factor(), !w.is_maximized())
            })
            .flatten();
        if button == self.snap_button {
            return;
        }
        snap.set_button(button);
        self.snap_button = button;
        if button.is_none() {
            let state = app.global::<WindowState>();
            state.set_max_hover(false);
            state.set_max_pressed(false);
        }
    }

    fn act(&mut self, action: WindowAction) {
        let Some(w) = self.window.clone() else { return };
        match action {
            WindowAction::Close => self.close(),
            WindowAction::Minimize => w.set_minimized(true),
            WindowAction::ToggleMaximize => w.set_maximized(!w.is_maximized()),
            WindowAction::ToggleFullscreen => self.set_fullscreen(&w, w.fullscreen().is_none()),
            WindowAction::StartMove => {
                // A maximized window restores under the pointer: the system does it.
                if let Err(err) = w.drag_window() {
                    log::warn!("window move: {err}");
                }
            }
        }
        self.request_redraw();
    }

    /// Borderless fullscreen on the monitor the window is on (research R5); leaving it returns to
    /// the window's state before, maximized, snapped or neither.
    ///
    /// Leaving waits two refreshes with the video thread holding its presents, so a frame of the
    /// fullscreen size already queued by the driver reaches the compositor before the change: on
    /// Wayland a frame of the old size after it made KWin put the window off its place.
    fn set_fullscreen(&mut self, w: &Window, on: bool) {
        if !on && let Some(video) = &self.video {
            if self.leave_fullscreen_at.is_none() {
                video.inbox().hold_for_resize();
                self.leave_fullscreen_at = Some(Instant::now() + 2 * self.refresh);
            }
            return;
        }
        self.apply_fullscreen(w, on);
    }

    /// Asks the system for the change; see [`Self::set_fullscreen`].
    fn apply_fullscreen(&mut self, w: &Window, on: bool) {
        present_log::event(LogEvent::Fullscreen(on));
        self.leave_fullscreen_at = None;
        if on {
            if w.fullscreen().is_none() {
                self.snapped_rect = platform::arranged_rect(w);
            }
            platform::set_fullscreen_frame(w, true);
        } else if let Some(video) = &self.video {
            // Held again from here: the first present after the change must have the new size.
            video.inbox().hold_for_resize();
            self.awaiting_size = true;
        }
        w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        if !on {
            platform::set_fullscreen_frame(w, false);
            // After winit's own restore, which ran inside set_fullscreen on this thread.
            if let Some(rect) = self.snapped_rect.take() {
                platform::set_outer_rect(w, rect);
            }
        }
        self.ui.app.global::<WindowState>().set_fullscreen(on);
        self.set_resize(w, None);
    }

    fn set_resize(&mut self, w: &Window, direction: Option<ResizeDirection>) {
        self.resize = direction;
        self.update_cursor(w);
    }

    /// Sets the pointer's shape from the resize edge and the UI's `pointer-cursor` (the bubbles'
    /// grab hands, research R8), which Slint does not pass to the window. After each pointer event
    /// and each UI update, so a change from a timer (the chrome hiding) is seen too.
    fn update_cursor(&mut self, w: &Window) {
        let cursor = frame::cursor(self.resize, self.ui.app.get_pointer_cursor());
        if Some(cursor) != self.cursor {
            self.cursor = Some(cursor);
            match self.grab_cursors.as_ref().and_then(|c| c.pick(cursor)) {
                Some(own) => w.set_cursor(own),
                None => w.set_cursor(cursor),
            }
        }
    }

    /// Makes the app's grab hands for the window's scale when it changed (none where the system
    /// draws its own), so the next `update_cursor` sets the shape again.
    fn make_grab_cursors(&mut self, event_loop: &ActiveEventLoop, scale: f64) {
        if self.grab_cursors.as_ref().is_some_and(|c| c.scale() == scale) {
            return;
        }
        self.grab_cursors = GrabCursors::new(event_loop, scale);
        self.cursor = None;
    }

    /// The window's own keys, before Slint sees them: F11 and Esc (FR-007). Returns true when the
    /// key was used here.
    fn window_key(&mut self, w: &Window, key: &Key) -> bool {
        match key {
            Key::Named(NamedKey::F11) => {
                self.set_fullscreen(w, w.fullscreen().is_none());
                true
            }
            Key::Named(NamedKey::Escape) => {
                let open = self.ui.app.global::<Menus>().get_open();
                // A sheet over the Record or Stream panel closes before the panel (recording
                // FR-017).
                if !open && (self.close_record_sheet() || self.close_stream_sheet()) {
                    return true;
                }
                let panel =
                    self.ui.app.get_settings_open() || self.ui.app.get_record_open() || self.ui.app.get_stream_open();
                match frame::escape(open, panel, w.fullscreen().is_some()) {
                    Escape::ToSlint | Escape::Nothing => false,
                    Escape::ClosePanel => {
                        self.ui.app.set_settings_open(false);
                        self.ui.app.set_record_open(false);
                        self.ui.app.set_stream_open(false);
                        true
                    }
                    Escape::LeaveFullscreen => {
                        self.set_fullscreen(w, false);
                        true
                    }
                }
            }
            _ => false,
        }
    }

    /// Saves where the window is (FR-012, data-model.md "Window placement"): not while fullscreen
    /// or minimized; while maximized only the flag, so the size to restore to is kept. Called once
    /// the events of a change are handled: on Windows, maximizing sends `Moved` before winit's
    /// `is_maximized` turns true.
    /// Keeps the preview's volume (FR-012), shows its icon and gives the open bridge its gain at
    /// once, without reopening anything (FR-011).
    fn set_volume(&mut self, level: u8, muted: bool) {
        self.store.update(|s| {
            s.audio.volume = level;
            s.audio.muted = muted;
        });
        self.ui
            .app
            .set_volume_icon(crate::audio::icon_name(level, muted).into());
        if let Some(sound) = &mut self.sound {
            sound.handle(crate::audio::Event::Volume { level, muted }, &self.store.get());
        }
    }

    fn save_placement(&mut self, w: &Window) {
        let size = w.inner_size();
        if w.fullscreen().is_some() || w.is_minimized() == Some(true) || size.width == 0 || size.height == 0 {
            return;
        }
        self.update_refresh(w);
        let monitor = self.monitor.as_ref().and_then(MonitorHandle::name);
        let maximized = w.is_maximized();
        let scale = w.scale_factor();
        // None where the OS does not give it (Wayland).
        let position = w.outer_position().ok();
        let logical = |physical: u32| (f64::from(physical) / scale).round() as u32;
        self.store.update(|s| {
            let saved = &mut s.window;
            saved.maximized = maximized;
            if maximized {
                // Maximized on another monitor: restore centered there.
                if monitor != saved.monitor {
                    saved.monitor = monitor;
                    saved.x = None;
                    saved.y = None;
                }
                return;
            }
            saved.width = logical(size.width).max(settings::MIN_WIDTH);
            saved.height = logical(size.height).max(settings::MIN_HEIGHT);
            saved.x = position.map(|p| p.x);
            saved.y = position.map(|p| p.y);
            saved.monitor = monitor;
        });
    }

    /// Creates the window, hidden, at the saved placement and starts its video thread (plan.md,
    /// start sequence step 5). On failure the loop exits with its exit code and None returns.
    fn open_window(&mut self, event_loop: &ActiveEventLoop) -> Option<Arc<Window>> {
        let window = match self.create_window(event_loop) {
            Ok(w) => w,
            Err(err) => {
                log::error!("window: {err:#}");
                self.exit_code = EXIT_NO_RENDERER;
                event_loop.exit();
                return None;
            }
        };
        self.ui.set_scale(window.scale_factor() as f32);
        self.ui.set_size(platform::drawn_size(&window));
        platform::follow_dpi_rect(&window);
        self.cursor = None;
        self.make_grab_cursors(event_loop, window.scale_factor());
        let proxy = self.proxy.clone();
        self.snap = Some(snap::attach(&window, move |event| {
            let _ = proxy.send_event(UserEvent::Snap(event));
        }));
        self.update_refresh(&window);
        let presentation = Presentation {
            backend: self.options.backend,
            present: self.options.present,
        };
        let first = (!self.video_started).then_some(self.process_start);
        if let Some(sound) = &mut self.sound {
            sound.stats_origin(Instant::now());
        }
        let proxy = self.proxy.clone();
        let on_second = Box::new(move |summary| {
            let _ = proxy.send_event(UserEvent::Second(summary));
        });
        match VideoThread::start(
            window.clone(),
            self.inbox.clone(),
            presentation,
            first,
            self.options.stats,
            on_second,
        ) {
            Ok(video) => {
                // Once per run, with the presenting GPU's vendor (recording research R4).
                self.probe_encoders(video.vendor());
                self.video = Some(video);
            }
            Err(err) => {
                // main.rs shows the system message `renderer-unavailable` once the loop ends.
                log::error!("no usable renderer: {err}");
                self.exit_code = EXIT_NO_RENDERER;
                event_loop.exit();
                return None;
            }
        }
        self.video_started = true;
        Some(window)
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<Arc<Window>> {
        let handles: Vec<MonitorHandle> = event_loop.available_monitors().collect();
        let primary = event_loop
            .primary_monitor()
            .and_then(|p| handles.iter().position(|m| *m == p))
            .unwrap_or(0);
        let monitors: Vec<placement::Monitor> = handles.iter().map(describe).collect();
        let placed = placement::fit(&self.store.get().window, &monitors, primary);
        log::info!("window placement {placed:?}");
        // Logical size at the chosen monitor's scale: winit converts it with the scale of the
        // monitor the window is created on, also on Wayland where the scale is not known yet.
        let scale = placed.monitor.map_or(1.0, |i| monitors[i].scale);
        let size = LogicalSize::new(f64::from(placed.size.0) / scale, f64::from(placed.size.1) / scale);
        let mut attrs = Window::default_attributes()
            .with_title(Texts::get(&self.ui.app).get_app_name().as_str())
            .with_visible(false)
            .with_decorations(false)
            .with_inner_size(size)
            .with_maximized(placed.maximized)
            .with_min_inner_size(LogicalSize::new(settings::MIN_WIDTH, settings::MIN_HEIGHT))
            .with_window_icon(crate::icon::window_icon());
        if let Some((x, y)) = placed.position {
            attrs = attrs.with_position(PhysicalPosition::new(x, y));
        }
        Ok(Arc::new(event_loop.create_window(platform::window_attributes(attrs))?))
    }
}

/// The Folders category's rows: `[screenshot] folder` (screenshot FR-020) and `[recording]
/// folder` (recording FR-033).
fn show_folders(ui: &Ui, settings: &settings::Settings) {
    use crate::screenshot::short_folder;
    let prefs = ui.app.global::<Prefs>();
    let setting = &settings.screenshot.folder;
    let folder = crate::screenshot::folder(setting);
    prefs.set_screenshot_folder(short_folder(&folder).into());
    prefs.set_screenshot_folder_path(folder.display().to_string().into());
    prefs.set_screenshot_default_folder(short_folder(&platform::default_screenshots_folder()).into());
    prefs.set_screenshot_folder_is_default(setting == settings::DEFAULT_FOLDER);
    let setting = &settings.recording.folder;
    let folder = crate::recording::folder(setting);
    prefs.set_recording_folder(short_folder(&folder).into());
    prefs.set_recording_folder_path(folder.display().to_string().into());
    prefs.set_recording_default_folder(short_folder(&crate::recording::default_folder()).into());
    prefs.set_recording_folder_is_default(setting == settings::DEFAULT_FOLDER);
}

/// Shows the saved settings in the settings panel and saves each change from it (FR-025, FR-029).
fn bind_prefs(ui: &Ui, store: &settings::Store, send: impl Fn(UserEvent) + Clone + 'static) {
    let prefs = ui.app.global::<Prefs>();
    let general = store.get().general;
    prefs.set_start_fullscreen(general.start_fullscreen);
    prefs.set_keep_in_tray(general.keep_in_tray);
    prefs.set_notification_position(position_index(general.notification_position));
    set_notification_position(ui, general.notification_position);
    // Read from the system each time the panel opens: the user may change it in the system's
    // own tools (FR-014b).
    let app = ui.app.as_weak();
    prefs.on_opened(move || {
        if let Some(app) = app.upgrade() {
            app.global::<Prefs>().set_start_with_system(autostart::state());
        }
    });
    prefs.set_version(env!("CARGO_PKG_VERSION").into());
    // Exclusive mode is Windows only (preview audio FR-014, FR-016).
    prefs.set_exclusive_available(platform::IS_WINDOWS);
    let on = send.clone();
    prefs.on_exclusive_changed(move |id, v| {
        on(UserEvent::Exclusive { id: id.into(), on: v });
    });
    let on = send.clone();
    prefs.on_hotkey_record(move |action| on(UserEvent::HotkeyUi(HotkeyUi::Record(action.into()))));
    let on = send.clone();
    prefs.on_hotkey_cancel(move || on(UserEvent::HotkeyUi(HotkeyUi::Cancel)));
    let on = send.clone();
    prefs.on_hotkey_clear(move |action| on(UserEvent::HotkeyUi(HotkeyUi::Clear(action.into()))));
    let on = send.clone();
    prefs.on_hotkey_reset(move |action| on(UserEvent::HotkeyUi(HotkeyUi::Reset(action.into()))));
    show_folders(ui, &store.get());
    let folder_ui = |folder: Folder, ui: FolderUi| {
        let on = send.clone();
        move || on(UserEvent::FolderUi(folder, ui.clone()))
    };
    prefs.on_screenshot_folder_change(folder_ui(Folder::Screenshots, FolderUi::Change));
    prefs.on_screenshot_folder_open(folder_ui(Folder::Screenshots, FolderUi::Open));
    prefs.on_screenshot_folder_reset(folder_ui(Folder::Screenshots, FolderUi::Reset));
    prefs.on_recording_folder_change(folder_ui(Folder::Recordings, FolderUi::Change));
    prefs.on_recording_folder_open(folder_ui(Folder::Recordings, FolderUi::Open));
    prefs.on_recording_folder_reset(folder_ui(Folder::Recordings, FolderUi::Reset));
    set_language_items(ui);
    prefs.set_language(i18n::choice_index(&general.language));
    prefs.set_theme(theme::choice_index(general.theme));
    let on = send.clone();
    prefs.on_language_changed(move |index| {
        if let Some(choice) = i18n::choice(index) {
            on(UserEvent::Setting(SettingChange::Language(choice)));
        }
    });
    let on = send.clone();
    prefs.on_theme_changed(move |index| {
        if let Some(theme) = theme::choice(index) {
            on(UserEvent::Setting(SettingChange::Theme(theme)));
        }
    });
    let on = send.clone();
    prefs.on_start_fullscreen_changed(move |v| on(UserEvent::Setting(SettingChange::StartFullscreen(v))));
    let on = send.clone();
    prefs.on_keep_in_tray_changed(move |v| on(UserEvent::Setting(SettingChange::KeepInTray(v))));
    let on = send.clone();
    prefs.on_start_with_system_changed(move |v| on(UserEvent::Setting(SettingChange::StartWithSystem(v))));
    let on = send.clone();
    prefs.on_notification_position_changed(move |index| {
        on(UserEvent::Setting(SettingChange::NotificationPosition(
            position_choice(index),
        )));
    });
    // Preview (F56–F58): the segments' order is the enums' order.
    let preview = store.get().preview;
    prefs.set_background(match preview.background {
        settings::Background::Theme => 0,
        settings::Background::Black => 1,
    });
    prefs.set_watermark(preview.watermark);
    ui.app
        .set_video_black(preview.background == settings::Background::Black);
    prefs.set_shadow(match preview.shadow {
        settings::Shadow::Always => 0,
        settings::Shadow::Ambient => 1,
        settings::Shadow::Off => 2,
    });
    prefs.set_presentation(match preview.presentation {
        settings::Presentation::LowestLatency => 0,
        settings::Presentation::FollowMonitor => 1,
    });
    let on = send.clone();
    prefs.on_background_changed(move |index| {
        let background = if index == 1 {
            settings::Background::Black
        } else {
            settings::Background::Theme
        };
        on(UserEvent::Setting(SettingChange::Background(background)));
    });
    let on = send.clone();
    prefs.on_watermark_changed(move |v| on(UserEvent::Setting(SettingChange::Watermark(v))));
    let on = send.clone();
    prefs.on_bubbles_reset(move || on(UserEvent::Setting(SettingChange::BubblesReset)));
    let on = send.clone();
    prefs.on_shadow_changed(move |index| {
        let shadow = match index {
            0 => settings::Shadow::Always,
            2 => settings::Shadow::Off,
            _ => settings::Shadow::Ambient,
        };
        on(UserEvent::Setting(SettingChange::Shadow(shadow)));
    });
    let on = send.clone();
    prefs.on_presentation_changed(move |index| {
        let presentation = if index == 1 {
            settings::Presentation::FollowMonitor
        } else {
            settings::Presentation::LowestLatency
        };
        on(UserEvent::Setting(SettingChange::Presentation(presentation)));
    });
    // Streaming (direct link FR-030): the field checks the address as it is typed.
    let streaming = store.get().streaming;
    prefs.set_streaming_port(i32::from(streaming.port));
    prefs.set_streaming_upnp(streaming.upnp);
    prefs.set_public_address(streaming.public_address.into());
    prefs.on_public_address_valid(|text| public_address_valid(&text));
    let on = send.clone();
    prefs.on_streaming_port_changed(move |port| {
        if let Ok(port) = u16::try_from(port).map(|p| p.max(*settings::STREAMING_PORTS.start())) {
            on(UserEvent::Setting(SettingChange::StreamingPort(port)));
        }
    });
    let on = send.clone();
    prefs.on_streaming_upnp_changed(move |upnp| on(UserEvent::Setting(SettingChange::StreamingUpnp(upnp))));
    prefs.on_public_address_changed(move |text| {
        let text = text.trim().to_owned();
        if public_address_valid(&text) {
            send(UserEvent::Setting(SettingChange::PublicAddress(text)));
        }
    });
}

/// The Stream panel's state (direct link FR-003): the last category used, Source the first time,
/// its changes saved. Opening the panel opens no device or capture.
fn bind_stream(ui: &Ui, store: &settings::Store, send: impl Fn(UserEvent) + Clone + 'static) {
    let stream = ui.app.global::<Stream>();
    stream.set_category(match store.get().live.category {
        settings::LiveCategory::Source => StreamCategory::Source,
        settings::LiveCategory::Audio => StreamCategory::Audio,
        settings::LiveCategory::Quality => StreamCategory::Quality,
        settings::LiveCategory::Access => StreamCategory::Access,
    });
    let on = send.clone();
    stream.on_category_changed(move |category| {
        let category = match category {
            StreamCategory::Source => settings::LiveCategory::Source,
            StreamCategory::Audio => settings::LiveCategory::Audio,
            StreamCategory::Quality => settings::LiveCategory::Quality,
            StreamCategory::Access => settings::LiveCategory::Access,
        };
        on(UserEvent::Setting(SettingChange::LiveCategory(category)));
    });
    let on = send.clone();
    stream.on_go_live(move |popover| {
        use crate::live::GoFrom;
        let from = if popover { GoFrom::Popover } else { GoFrom::Panel };
        on(UserEvent::StreamUi(StreamUi::GoLive(from)));
    });
    let on = send.clone();
    stream.on_stop(move |popover| {
        use crate::live::StopFrom;
        let from = if popover { StopFrom::Popover } else { StopFrom::Button };
        on(UserEvent::StreamUi(StreamUi::Stop(from)));
    });
    let on = send.clone();
    stream.on_apply(move || on(UserEvent::StreamUi(StreamUi::Apply)));
    let on = send.clone();
    stream.on_view(move || on(UserEvent::StreamUi(StreamUi::View)));
    let on = send.clone();
    stream.on_device_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::StreamUi(StreamUi::Device(index)));
        }
    });
    // Access (direct link T035): shown or hidden, a path picked, Copy and the card's button. The
    // panel opening or closing also starts or stops the Source category's cards (T047).
    let cards = |ui: CardsUi| UserEvent::SourceCards(source_cards::CardsEvent::Ui(ui));
    let on = send.clone();
    stream.on_view_changed(move || {
        on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Shown)));
        on(cards(CardsUi::ViewChanged));
    });
    let on = send.clone();
    stream.on_source_view_changed(move || on(cards(CardsUi::ViewChanged)));
    let on = send.clone();
    stream.on_screen_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(cards(CardsUi::Screen(Panel::Stream, index)));
        }
    });
    let on = send.clone();
    stream.on_window_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(cards(CardsUi::Window(Panel::Stream, index)));
        }
    });
    let on = send.clone();
    stream.on_title_bar_toggled(move |on_| on(cards(CardsUi::TitleBar(Panel::Stream, on_))));
    let on = send.clone();
    stream.on_cast_choose(move || on(UserEvent::SourceCast(Panel::Stream, CastUi::Choose)));
    let on = send.clone();
    stream.on_cast_picked(move || on(UserEvent::SourceCast(Panel::Stream, CastUi::Picked)));
    let on = send.clone();
    stream.on_link_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Path(index))));
        }
    });
    let on = send.clone();
    stream.on_copy_link(move || on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Copy))));
    let on = send.clone();
    stream.on_popover_opened(move || on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Popover))));
    let on = send.clone();
    stream.on_viewer_limit_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::ViewerLimit(
                index,
            ))));
        }
    });
    let limit = store.get().live.viewer_limit;
    let chosen = settings::LIVE_VIEWER_LIMITS.iter().position(|&l| l == limit);
    stream.set_viewer_limit(chosen.unwrap_or(0) as i32);
    let on = send.clone();
    stream.on_password_edited(move |text| {
        on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Password(
            text.into(),
        ))));
    });
    stream.set_password(store.get().live.password.into());
    let on = send.clone();
    stream.on_link_settings(move || on(UserEvent::StreamUi(StreamUi::Access(access::AccessUi::Settings))));
    stream_rows::bind_audio(&stream, ui, send);
}

/// The Record panel's state (recording FR-002): the last category used, its changes saved.
fn bind_record(ui: &Ui, store: &settings::Store, send: impl Fn(UserEvent) + Clone + 'static) {
    let record = ui.app.global::<Record>();
    record.set_category(match store.get().recording.category {
        settings::RecordCategory::Source => RecordCategory::Source,
        settings::RecordCategory::Audio => RecordCategory::Audio,
        settings::RecordCategory::Quality => RecordCategory::Quality,
    });
    let on = send.clone();
    record.on_category_changed(move |category| {
        let category = match category {
            RecordCategory::Source => settings::RecordCategory::Source,
            RecordCategory::Audio => settings::RecordCategory::Audio,
            RecordCategory::Quality => settings::RecordCategory::Quality,
        };
        on(UserEvent::Setting(SettingChange::RecordCategory(category)));
    });
    let stream = Stream::get(&ui.app);
    source_cards::init(&record, &stream, &store.get());
    source_portal::init(&record, &stream, &store.get());
    record_quality::init(&record, &send);
    let on = send.clone();
    record.on_start(move || on(UserEvent::RecordUi(RecordUi::Start)));
    let on = send.clone();
    record.on_device_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordUi(RecordUi::Device(index)));
        }
    });
    let on = send.clone();
    record.on_stop(move || on(UserEvent::RecordUi(RecordUi::Stop)));
    let on = send.clone();
    record.on_view(move || on(UserEvent::RecordUi(RecordUi::View)));
    let volume = |value: i32| u8::try_from(value.clamp(0, 100)).unwrap_or(100);
    let on = send.clone();
    record.on_system_toggled(move |on_| on(UserEvent::RecordAudio(AudioUi::System(on_))));
    let on = send.clone();
    record.on_system_volume_changed(move |value| on(UserEvent::RecordAudio(AudioUi::SystemVolume(volume(value)))));
    let on = send.clone();
    record.on_source_volume_changed(move |index, value| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordAudio(AudioUi::Volume(index, volume(value))));
        }
    });
    let on = send.clone();
    record.on_source_removed(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordAudio(AudioUi::Remove(index)));
        }
    });
    let on = send.clone();
    let weak = ui.app.as_weak();
    record.on_source_moved(move |from, to| {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        if let Some(app) = weak.upgrade() {
            record_audio::move_shown_source(&app.global::<Record>().get_audio_sources(), from, to);
        }
        on(UserEvent::RecordAudio(AudioUi::Move(from, to)));
    });
    let on = send.clone();
    record.on_input_added(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordAudio(AudioUi::AddInput(index)));
        }
    });
    let on = send.clone();
    record.on_app_added(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordAudio(AudioUi::AddApp(index)));
        }
    });
    let on = send.clone();
    record.on_app_typed(move |text| on(UserEvent::RecordAudio(AudioUi::TypedApp(text.into()))));
    let on = send.clone();
    record.on_app_browse(move || on(UserEvent::RecordAudio(AudioUi::Browse)));
    let on = send.clone();
    record.on_app_switched(move |index, on_| {
        if let Ok(index) = usize::try_from(index) {
            on(UserEvent::RecordAudio(AudioUi::InSystem(index, on_)));
        }
    });
    let on = send.clone();
    record.on_app_excluded(move |text| on(UserEvent::RecordAudio(AudioUi::ExcludedApp(text.into()))));
    let cards = |ui: CardsUi| UserEvent::SourceCards(source_cards::CardsEvent::Ui(ui));
    let on = send.clone();
    record.on_view_changed(move || on(cards(CardsUi::ViewChanged)));
    let on = send.clone();
    record.on_screen_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(cards(CardsUi::Screen(Panel::Record, index)));
        }
    });
    let on = send.clone();
    record.on_window_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            on(cards(CardsUi::Window(Panel::Record, index)));
        }
    });
    let on = send.clone();
    record.on_title_bar_toggled(move |on_| on(cards(CardsUi::TitleBar(Panel::Record, on_))));
    let on = send.clone();
    record.on_cast_choose(move || on(UserEvent::SourceCast(Panel::Record, CastUi::Choose)));
    record.on_cast_picked(move || send(UserEvent::SourceCast(Panel::Record, CastUi::Picked)));
}

/// The notification position's cell in the settings panel's grid (FR-032): top left, top right,
/// bottom left, bottom right.
fn position_index(position: settings::NotificationPosition) -> i32 {
    use settings::NotificationPosition as P;
    match position {
        P::TopLeft => 0,
        P::TopRight => 1,
        P::BottomLeft => 2,
        P::BottomRight => 3,
    }
}

fn position_choice(index: i32) -> settings::NotificationPosition {
    use settings::NotificationPosition as P;
    match index {
        0 => P::TopLeft,
        1 => P::TopRight,
        3 => P::BottomRight,
        _ => P::BottomLeft,
    }
}

/// Places the in-app notices in their corner, at once for one on screen (FR-032).
fn set_notification_position(ui: &Ui, position: settings::NotificationPosition) {
    ui.app.set_notification_position(position.as_str().into());
}

/// The settings panel's Language entries (FR-024): Automatic in the interface's language, then
/// each language's name in itself. Set again after a language switch.
/// A hotkey action's name in the current language, for the desktop's shortcut list.
fn hotkey_description(texts: &Texts<'_>, action: &str) -> String {
    match action {
        crate::hotkeys::SCREENSHOT => texts.get_hotkey_screenshot().into(),
        crate::hotkeys::RECORDING_SCREENSHOT => texts.get_hotkey_recording_screenshot().into(),
        crate::hotkeys::RECORD => texts.get_hotkey_record().into(),
        crate::hotkeys::LIVE_SCREENSHOT => texts.get_hotkey_live_screenshot().into(),
        crate::hotkeys::LIVE => texts.get_hotkey_live().into(),
        other => other.to_string(),
    }
}

/// A key as the UI shows it, with the platform's modifier names and the locale's key names.
fn key_text(texts: &Texts<'_>, key: platform::Hotkey) -> String {
    use platform::Key;
    crate::hotkeys::shown(key, platform::IS_WINDOWS, |key| {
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
fn refusal_text(texts: &Texts<'_>, refusal: crate::hotkeys::Refusal) -> String {
    match refusal {
        crate::hotkeys::Refusal::NotAllowed => texts
            .invoke_hotkey_not_allowed(if platform::IS_WINDOWS { "Win" } else { "Super" }.into())
            .into(),
    }
}

fn set_language_items(ui: &Ui) {
    let automatic = Texts::get(&ui.app).get_automatic();
    let items: Vec<MenuItem> = std::iter::once(automatic)
        .chain(i18n::LANGUAGES.iter().map(|l| l.native_name.into()))
        .map(|text| MenuItem {
            text,
            ..Default::default()
        })
        .collect();
    ui.app
        .global::<Prefs>()
        .set_languages(slint::ModelRc::new(slint::VecModel::from(items)));
}

/// A connected monitor for [`placement::fit`].
fn describe(m: &MonitorHandle) -> placement::Monitor {
    let rect = |p: PhysicalPosition<i32>, s: winit::dpi::PhysicalSize<u32>| Rect {
        x: p.x,
        y: p.y,
        width: s.width,
        height: s.height,
    };
    let bounds = rect(m.position(), m.size());
    placement::Monitor {
        name: m.name(),
        bounds,
        work_area: platform::work_area(m).map_or(bounds, |(p, s)| rect(p, s)),
        scale: m.scale_factor(),
    }
}

/// The window is neither hidden nor minimized; where the system does not say (minimized on
/// Wayland), it counts as on screen.
fn on_screen(window: &Window) -> bool {
    window.is_visible() != Some(false) && window.is_minimized() != Some(true)
}

impl App {
    /// Queues `msg` and drains the queue: a moved feature's message goes to the router, an
    /// unmoved one to today's handling, in the queue's order (FR-008).
    fn dispatch(&mut self, event_loop: &ActiveEventLoop, msg: Msg) {
        self.router.queue(msg);
        while let Some(msg) = self.router.pop() {
            match msg {
                Msg::Legacy(event) => self.legacy_event(event_loop, event),
                msg => self.router.handle(msg, &mut self.features, &self.store),
            }
        }
    }

    /// Today's handling of an event whose code has not moved into a feature yet.
    fn legacy_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        // Slint starts an animation at its clock's time when a property changes, and the clock
        // moves only when timers are updated: after the app was idle it is old, so a change made
        // here would start an animation already partly or fully over. Move it to now first.
        self.ui.update_timers();
        match event {
            UserEvent::Window(action) => self.act(action),
            UserEvent::TryAgain => self.preview_event(preview::Event::TryAgain),
            UserEvent::Screenshot => {
                log::info!("screenshot: dock button");
                self.request_screenshot();
            }
            UserEvent::PreviewToggled => self.preview_event(if self.preview.preview_hidden() {
                preview::Event::ShowPreview
            } else {
                preview::Event::HidePreview
            }),
            UserEvent::NoticeAction { tag, system } => match NoticeAction::from_tag(&tag) {
                NoticeAction::Open(device) => {
                    // Chosen before the window shows: while hidden, the preview opens it when shown.
                    self.preview_event(preview::Event::NoticeOpen(device));
                    if system {
                        self.show_window(event_loop);
                    }
                }
                NoticeAction::Show(path) => platform::show_file(&path),
                action @ (NoticeAction::Settings | NoticeAction::RecordingFolder) => {
                    if system {
                        self.show_window(event_loop);
                    }
                    // The screenshots' or the recordings' folder row, lit until the pointer passes
                    // over it (FR-008, recording FR-035b); also when the panel is already open.
                    let prefs = self.ui.app.global::<Prefs>();
                    prefs.set_settings_category(Category::Folders);
                    prefs.set_folder_flag(i32::from(action == NoticeAction::RecordingFolder));
                    self.ui.app.set_settings_open(true);
                    self.request_redraw();
                }
                NoticeAction::RecordSource => {
                    if system {
                        self.show_window(event_loop);
                    }
                    // The Record panel on its source category with the devices lit (recording
                    // FR-035b), saved as a pick.
                    let record = self.ui.app.global::<Record>();
                    record.set_category(RecordCategory::Source);
                    record.set_devices_flag(true);
                    self.store
                        .update(|s| s.recording.category = settings::RecordCategory::Source);
                    self.ui.app.set_record_open(true);
                    self.request_redraw();
                }
                // A new start as the hotkey's: the window left as it is (recording FR-035b).
                NoticeAction::RetryRecording => self.start_recording(),
                NoticeAction::LiveSettings => {
                    if system {
                        self.show_window(event_loop);
                    }
                    // The settings on Streaming with the Port row lit (direct link FR-033).
                    self.open_streaming_settings(StreamingRow::Port);
                }
                NoticeAction::LiveSource => {
                    if system {
                        self.show_window(event_loop);
                    }
                    // The Stream panel on Source (direct link FR-033), saved as a pick.
                    Stream::get(&self.ui.app).set_category(StreamCategory::Source);
                    Stream::get(&self.ui.app).set_devices_flag(true);
                    self.store.update(|s| s.live.category = settings::LiveCategory::Source);
                    self.ui.app.set_stream_open(true);
                    self.request_redraw();
                }
                // Go live again with the saved choices, the window left as it is (FR-033).
                NoticeAction::RetryLive => self.go_live(crate::live::GoFrom::Panel),
            },
            UserEvent::DismissNotice => {
                self.notices.dismiss();
                self.show_notice();
            }
            UserEvent::Setting(change) => match change {
                SettingChange::Language(choice) => {
                    self.store.update(|s| s.general.language = i18n::to_setting(choice));
                    self.apply_language(i18n::resolve(choice, i18n::system_locale().as_deref()));
                }
                SettingChange::Theme(theme) => {
                    self.store.update(|s| s.general.theme = theme);
                    self.apply_theme();
                }
                SettingChange::StartFullscreen(on) => self.store.update(|s| s.general.start_fullscreen = on),
                SettingChange::StreamingPort(port) => {
                    self.store.update(|s| s.streaming.port = port);
                    self.ui.app.global::<Prefs>().set_streaming_port(i32::from(port));
                    self.access_settings_changed();
                }
                SettingChange::StreamingUpnp(upnp) => {
                    self.store.update(|s| s.streaming.upnp = upnp);
                    self.access_settings_changed();
                }
                SettingChange::PublicAddress(address) => {
                    self.ui
                        .app
                        .global::<Prefs>()
                        .set_public_address(address.as_str().into());
                    self.store.update(|s| s.streaming.public_address = address);
                    self.access_settings_changed();
                }
                SettingChange::NotificationPosition(position) => {
                    self.store.update(|s| s.general.notification_position = position);
                    set_notification_position(&self.ui, position);
                }
                SettingChange::Background(background) => {
                    self.store.update(|s| s.preview.background = background);
                    self.apply_backdrop();
                }
                SettingChange::Watermark(on) => {
                    self.store.update(|s| s.preview.watermark = on);
                    self.apply_backdrop();
                }
                SettingChange::Shadow(shadow) => {
                    self.store.update(|s| s.preview.shadow = shadow);
                    self.apply_backdrop();
                }
                // The next scene carries it; the video thread fades the glow (FR-001, FR-002).
                SettingChange::Ambient { intensity, on } => self.set_ambient(intensity, on),
                // Applies at once, without reopening the device (FR-022).
                SettingChange::Presentation(presentation) => {
                    self.store.update(|s| s.preview.presentation = presentation);
                    self.inbox.set_presentation(presentation);
                }
                SettingChange::LatencyDisplay(display) => {
                    self.store.update(|s| s.overlay.latency = display);
                    self.show_info();
                }
                SettingChange::FpsDisplay(display) => {
                    self.store.update(|s| s.overlay.fps = display);
                    self.show_info();
                }
                // The bubble shows its tags itself; only the setting is stored.
                SettingChange::ModeDisplay(display) => self.store.update(|s| s.overlay.mode = display),
                SettingChange::RecordingDisplay(display) => {
                    self.store.update(|s| s.overlay.recording = display);
                    self.show_recording();
                }
                SettingChange::LiveDisplay(display) => {
                    self.store.update(|s| s.overlay.live = display);
                    self.show_live();
                }
                // Saved at once; the layout takes the new arrays (FR-016).
                SettingChange::BubblePin(kind) => {
                    self.store.update(|s| bubbles::toggle_pin(&mut s.overlay.bubbles, kind));
                    show_arrangement(&self.ui.app, &self.store.get().overlay.bubbles);
                }
                SettingChange::BubbleMoved { kind, corner, index } => {
                    self.store
                        .update(|s| bubbles::move_to(&mut s.overlay.bubbles, kind, corner, index));
                    show_arrangement(&self.ui.app, &self.store.get().overlay.bubbles);
                }
                SettingChange::BubblesReset => {
                    self.store.update(|s| bubbles::reset(&mut s.overlay));
                    show_arrangement(&self.ui.app, &self.store.get().overlay.bubbles);
                }
                SettingChange::Volume { level, muted } => self.set_volume(level, muted),
                SettingChange::RecordCategory(category) => {
                    self.store.update(|s| s.recording.category = category);
                    self.show_record_quality();
                }
                SettingChange::LiveCategory(category) => {
                    self.store.update(|s| s.live.category = category);
                    self.show_stream_quality();
                    self.access_ui(access::AccessUi::Shown);
                }
                SettingChange::KeepInTray(on) => {
                    self.store.update(|s| s.general.keep_in_tray = on);
                    self.sync_tray();
                }
                // The system's autostart entry holds it, not the settings file (FR-014b).
                SettingChange::StartWithSystem(on) => {
                    let set = autostart::executable().and_then(|exe| autostart::set(on, &exe));
                    if let Err(err) = set {
                        log::warn!("start with the system: {err}");
                    }
                    self.ui.app.global::<Prefs>().set_start_with_system(autostart::state());
                }
            },
            UserEvent::ShowWindow | UserEvent::Tray(TrayEvent::Open) => self.show_window(event_loop),
            // A recording is finished first (recording T020).
            UserEvent::Tray(TrayEvent::Quit) => self.quit(),
            // Idle: the window with the Record panel; recording: stop (FR-037).
            UserEvent::Tray(TrayEvent::Record) => {
                self.recording_event(crate::recording::Event::Stop(crate::recording::StopFrom::Tray));
            }
            // Not live: the window with the Stream panel; live: stop (direct link FR-037).
            UserEvent::Tray(TrayEvent::Live) => {
                self.live_event(crate::live::Event::Stop(crate::live::StopFrom::Tray));
            }
            UserEvent::RecordUi(ui) => self.record_ui(ui),
            UserEvent::RecordAudio(ui) => self.record_audio_ui(ui),
            UserEvent::RecordQuality(ui) => self.record_quality_ui(ui),
            UserEvent::RecordApps(running) => self.record_apps(running),
            UserEvent::SourceCards(event) => self.source_cards_event(event),
            UserEvent::SourceCast(panel, ui) => self.cast_ui(panel, ui),
            UserEvent::CastImage { number, still } => self.cast_image(number, still),
            UserEvent::Encoders(validated) => self.encoders_ready(validated),
            UserEvent::Recorder { serial, event } => self.recorder_event(serial, event),
            UserEvent::StreamUi(ui) => self.stream_ui(ui),
            UserEvent::LiveServer { serial, event } => self.live_server_event(serial, event),
            UserEvent::LiveRecorder { serial, event } => self.live_recorder_event(serial, event),
            UserEvent::LiveStopped => self.live_stopped(),
            UserEvent::Router(event) => self.router_event(event),
            UserEvent::RouterChecked { port, router } => self.router_checked(port, router),
            UserEvent::Stun(address) => self.stun_answered(address),
            UserEvent::Screen { number, event } => {
                if self.cast_shot(number) {
                    self.cast_shot_event(number, event);
                } else {
                    self.screen_event(number, event);
                }
            }
            UserEvent::ScreenFrame { number } => self.screen_frame(number),
            UserEvent::Cast { serial, event } => {
                if let Some(event) = event.take() {
                    if self.panel_cast(serial) {
                        self.panel_cast_event(serial, event);
                    } else {
                        self.cast_event(serial, event);
                    }
                }
            }
            UserEvent::Copied { serial, saved, result } => self.copied(serial, saved, result),
            UserEvent::SystemTheme(theme) => self.system_theme_changed(theme.map(SystemTheme::from)),
            UserEvent::Monitor(event) => {
                // A session the recording keeps opens again before the preview sees the device.
                if let capture::MonitorEvent::Added(device) = &event {
                    self.sources.added(device);
                }
                self.preview_event(preview::Event::Monitor(event));
            }
            UserEvent::Session { session, event } => self.session_event(session, event),
            UserEvent::Audio(event) => {
                if let Some(sound) = &mut self.sound {
                    sound.handle(event, &self.store.get());
                }
                self.show_audio();
            }
            UserEvent::SoundSession(event) => {
                if let Some(sound) = &mut self.sound {
                    sound.sound_session(event);
                }
            }
            UserEvent::AppsCapture { tap, event } => {
                if let Some(sound) = &mut self.sound {
                    sound.apps_capture_event(tap, event);
                }
            }
            UserEvent::Capture { number, event } => {
                if let Some(sound) = &mut self.sound {
                    sound.capture_event(number, event);
                }
            }
            // A select marks the row picked itself: the menus are shown again from the choices.
            UserEvent::AudioPicked(index) => {
                self.audio_picked(index);
                self.audio_menus = None;
                self.show_audio();
            }
            // The box shows the saved value (it does not flip itself).
            UserEvent::Exclusive { id, on } => {
                self.exclusive_changed(id, on);
                self.audio_menus = None;
                self.show_audio();
            }
            UserEvent::Hotkey(event) => {
                let pressed = matches!(event, platform::HotkeyEvent::Pressed(_));
                let actions = self.hotkeys.as_mut().map(|h| h.event(event)).unwrap_or_default();
                for action in actions {
                    self.hotkey_action(action);
                }
                // `WindowOnly` changes the category's line; `Bound` the desktop's keys.
                if !pressed {
                    self.show_hotkeys();
                }
            }
            UserEvent::HotkeyUi(ui) => self.hotkey_ui(ui),
            UserEvent::FolderUi(folder, ui) => self.folder_ui(folder, ui),
            // The level moves and the sound plays again, as with the slider.
            UserEvent::VolumeWheel(delta) => {
                let notches = self.volume_wheel.notches(delta);
                let level = self.store.get().audio.volume;
                let moved = ::audio::volume::wheel(level, notches);
                if notches != 0 {
                    self.ui.app.set_volume(i32::from(moved));
                    self.ui.app.set_muted(false);
                    self.set_volume(moved, false);
                }
            }
            // ±5 % a notch, turning the light on, as with the slider (FR-001a).
            UserEvent::AmbientWheel(delta) => {
                let notches = self.ambient_wheel.notches(delta);
                if notches != 0 {
                    let intensity = self.store.get().preview.ambient_intensity;
                    self.set_ambient(::audio::volume::wheel(intensity, notches), true);
                }
            }
            UserEvent::ColorRange(index) => {
                let range = match index {
                    1 => capture::RangeChoice::Full,
                    2 => capture::RangeChoice::Limited,
                    _ => capture::RangeChoice::Auto,
                };
                self.preview_event(preview::Event::ChooseRange(range));
            }
            UserEvent::DevicePicked(index) => {
                match self.picked(false, index) {
                    Some(preview::Pick::Device(id)) => {
                        log::info!("device {id} chosen");
                        self.preview_event(preview::Event::ChooseDevice(id));
                    }
                    pick => log::warn!("device menu: row {index} picks {pick:?}"),
                }
                self.reset_menus();
            }
            UserEvent::ModePicked(index) => {
                match self.picked(true, index) {
                    Some(preview::Pick::Mode(choice)) => {
                        log::info!("mode {choice} chosen");
                        self.preview_event(preview::Event::ChooseMode(choice));
                    }
                    pick => log::warn!("mode menu: row {index} picks {pick:?}"),
                }
                self.reset_menus();
            }
            UserEvent::Still { serial, asked, frame } => self.still(serial, asked, frame),
            UserEvent::OutputStill {
                serial,
                asked,
                output,
                still,
            } => self.output_still(serial, asked, output, still),
            UserEvent::Written { serial, written } => {
                let notice = self.screenshots.written(serial, written);
                self.event_notice(notice);
            }
            UserEvent::Second(summary) => {
                self.second = summary;
                // On Wayland the window has no monitor yet when it is created and no `Moved`
                // event follows, so the refresh is read again while it is unknown.
                if self.monitor.is_none()
                    && let Some(window) = self.window.clone()
                {
                    self.update_refresh(&window);
                }
                self.show_info();
            }
            UserEvent::Relisted { devices, timer } => {
                self.relisting = None;
                let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
                if timer {
                    log::debug!("devices read again (3 s timer): {names:?}");
                } else {
                    log::info!("devices read again after the error: {names:?}");
                }
                self.preview_event(preview::Event::Relisted { devices, timer });
                if let Some(timer) = self.relist_queued.take() {
                    self.relist(timer);
                }
            }
            UserEvent::Snap(event) => {
                let state = self.ui.app.global::<WindowState>();
                match event {
                    SnapEvent::Hover(on) => state.set_max_hover(on),
                    SnapEvent::Press(on) => state.set_max_pressed(on),
                    SnapEvent::Click => self.act(WindowAction::ToggleMaximize),
                }
                self.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(window) = self.open_window(event_loop) else {
            return;
        };
        self.system_theme = platform::theme::current(&window).map(SystemTheme::from);
        log::info!("system theme {:?}", self.system_theme);
        self.apply_theme();
        let proxy = self.proxy.clone();
        platform::theme::watch(move |theme| {
            let _ = proxy.send_event(UserEvent::SystemTheme(theme));
        });
        if let Some(size) = self.options.test_video {
            if let Err(err) = capture::test_source::available() {
                let err = format!("test video unavailable: {err}");
                log::error!("{err}");
                eprintln!("{err}");
                self.exit_code = EXIT_NO_TEST_VIDEO;
                event_loop.exit();
                return;
            }
            // Through the capture crate in NV12, like a device (contracts/cli.md); no device is
            // opened.
            // The GPU request only for comparison runs (contracts/platform.md).
            self.set_preview_feed(Some(crate::render::Feed {
                session: 0,
                fps: f64::from(size.fps),
                gpu_performance: self.options.stats,
            }));
            let inbox = self.inbox.clone();
            let session = capture::Session::test_video(
                size.width,
                size.height,
                size.fps,
                0,
                move |frame| inbox.send_frame(frame),
                |event| log::info!("test video: {event:?}"),
            );
            // Paces `videotestsrc` evenly on Windows (app shell research R9).
            self.test_video = Some((session, platform::precise_timers()));
        } else {
            self.start_monitor();
            // After the video monitor (plan "Startup and quit").
            if let Some(sound) = &mut self.sound {
                sound.start();
            }
        }
        // The test video plays at once; a preview hidden by the user shows its state at once
        // (preview extras FR-011); else the video area waits as when opening until the monitor's
        // first list (main.slint's initial state).
        if self.test_video.is_some() {
            self.ui.app.set_preview_state("playing".into());
        } else if self.preview.preview_hidden() {
            self.show_preview_state();
        }
        self.window = Some(window.clone());
        self.start_hotkeys();
        self.sync_tray();
        // Started by the system with Keep in tray on: only the tray icon, whatever Start in
        // fullscreen says (FR-014b). Without a tray the window opens as usual.
        if self.options.autostart && self.tray.is_some() {
            if let Some(video) = &self.video {
                video.set_visible(false);
            }
            // No device opens until the window is shown.
            self.preview_event(preview::Event::Hidden);
            log::info!("started hidden in the tray");
            return;
        }
        // The start mode (FR-012a): fullscreen on the monitor the window was placed on; leaving it
        // returns to that placement. The command line's choice is not saved.
        if self
            .options
            .starts_fullscreen(self.store.get().general.start_fullscreen)
        {
            self.set_fullscreen(&window, true);
        }
        self.update_ui();
        window.set_visible(true);
        self.update_shown();
        log::info!(
            "window shown {:.0} ms after start",
            self.process_start.elapsed().as_secs_f64() * 1e3
        );
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, msg: Msg) {
        self.dispatch(event_loop, msg);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // Slint starts an animation at its clock's time when a property changes, and the clock
        // moves only when timers are updated: after the app was idle it is old, so a change made
        // here would start an animation already partly or fully over. Move it to now first.
        self.ui.update_timers();
        match event {
            WindowEvent::CloseRequested => self.close(),
            WindowEvent::Focused(focused) => {
                present_log::event(LogEvent::Focus(focused));
                // Where event notices go (FR-027): the app's balloon while focused.
                log::info!("window focus {focused}");
                self.focused = focused;
                // Where minimizing cannot be read (Wayland), focus is the sign the window is back.
                if focused {
                    self.update_shown();
                    if let Some(reason) = self.unseen_end.focused() {
                        self.event_notice(EventNotice::LiveEnded(reason));
                    }
                } else if let Some(hotkeys) = &mut self.hotkeys
                    && hotkeys.recording().is_some()
                {
                    // A key being recorded is left as it was (screenshot FR-016).
                    hotkeys.cancel_recording();
                    self.show_hotkeys();
                    self.request_redraw();
                }
            }
            WindowEvent::Resized(_) => {
                self.update_shown();
                if let Some(w) = self.window.clone() {
                    self.ui.set_size(platform::drawn_size(&w));
                    self.ui.app.global::<WindowState>().set_maximized(w.is_maximized());
                }
                self.placement_changed = true;
                // Paced as other UI images: each size is a new image, texture and surface setup.
                // Not when the video thread holds its presents for this size.
                if std::mem::take(&mut self.awaiting_size) || Instant::now() >= self.last_ui + self.refresh {
                    self.update_ui();
                } else {
                    self.request_redraw();
                }
            }
            WindowEvent::ThemeChanged(theme) => self.system_theme_changed(Some(theme.into())),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.ui.set_scale(scale_factor as f32);
                self.make_grab_cursors(event_loop, scale_factor);
                self.request_redraw();
            }
            WindowEvent::Moved(_) => {
                if let Some(video) = &self.video {
                    video.inbox().window_moved();
                }
                if let Some(window) = self.window.clone() {
                    self.update_refresh(&window);
                }
                self.placement_changed = true;
            }
            // Paced to the refresh as in `about_to_wait`, which draws it later when not due yet.
            WindowEvent::RedrawRequested => {
                if Instant::now() >= self.last_ui + self.refresh {
                    self.update_ui();
                }
            }
            // A key being recorded (screenshot FR-016, research R14): neither Slint nor the
            // window's own keys see it.
            WindowEvent::KeyboardInput { ref event, .. }
                if self.hotkeys.as_ref().is_some_and(|h| h.recording().is_some()) =>
            {
                self.record_hotkey(event);
            }
            // Only where global keys do not work (research R8); the key does not reach Slint.
            WindowEvent::KeyboardInput { ref event, .. }
                if self.hotkeys.as_ref().is_some_and(|h| !h.window_key(event).is_empty()) =>
            {
                let actions = self.hotkeys.as_ref().map(|h| h.window_key(event)).unwrap_or_default();
                for action in actions {
                    self.hotkey_action(action);
                }
            }
            WindowEvent::ModifiersChanged(ref modifiers) => {
                if let Some(hotkeys) = &mut self.hotkeys {
                    hotkeys.set_modifiers(modifiers.state());
                }
                if self.ui.window_event(&event) {
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { ref event, .. }
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && self
                        .window
                        .clone()
                        .is_some_and(|w| self.window_key(&w, &event.logical_key)) =>
            {
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.ui.window_event(&event) {
                    self.request_redraw();
                }
                if let Some(w) = self.window.clone() {
                    let resizable = !w.is_maximized() && w.fullscreen().is_none();
                    let direction = frame::resize_direction(self.ui.size(), w.scale_factor(), position, resizable);
                    self.set_resize(&w, direction);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.resize.is_some() => {
                if let (Some(w), Some(direction)) = (&self.window, self.resize)
                    && let Err(err) = w.drag_resize_window(direction)
                {
                    log::warn!("window resize: {err}");
                }
            }
            other => {
                let pointer = matches!(
                    other,
                    WindowEvent::MouseInput { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseWheel { .. }
                );
                if self.ui.window_event(&other) {
                    self.request_redraw();
                }
                if pointer && let Some(w) = self.window.clone() {
                    self.update_cursor(&w);
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // The recording or the live asked to show the window with its panel (recording T020,
        // direct link T026).
        let recording_panel = std::mem::take(&mut self.recordings.show_window);
        if std::mem::take(&mut self.lives.show_window) || recording_panel {
            self.show_window(event_loop);
        }
        if std::mem::take(&mut self.placement_changed)
            && let Some(w) = self.window.clone()
        {
            // Read again once the change's events are handled: the shadow's hidden row comes and
            // goes with a maximize after its `Resized` (research R5).
            self.ui.set_size(platform::drawn_size(&w));
            self.save_placement(&w);
        }
        // Keep Slint timers and animations running between video frames, so they do not step at
        // the video's frame rate. Read before updating: an update clears the flag until the next
        // draw reads the animated properties again.
        let mut animating = self.ui.has_active_animations();
        // At most one UI image per refresh (research R3), also for input: each image is uploaded
        // by the video thread, and pointer moves alone asked for hundreds a second.
        let due = Instant::now() >= self.last_ui + self.refresh;
        if due {
            self.update_ui();
            // A timer fired in this update may have started an animation (the chrome hiding):
            // its first frame was just drawn, so the flag is set again.
            animating |= self.ui.has_active_animations();
        }
        if let (Some(at), Some(w)) = (self.leave_fullscreen_at, self.window.clone())
            && Instant::now() >= at
        {
            self.apply_fullscreen(&w, false);
        }
        // The features whose wake time came get their tick (FR-007).
        if self.features.next_wake().is_some_and(|at| Instant::now() >= at) {
            self.dispatch(event_loop, Msg::Tick);
        }
        let mut wake = self.ui.next_timer();
        if let Some(at) = self.features.next_wake() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        if animating || !due {
            let next = (self.last_ui + self.refresh).max(Instant::now() + Duration::from_millis(1));
            wake = Some(wake.map_or(next, |w| w.min(next)));
        }
        if let Some(at) = self.leave_fullscreen_at {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        let now = Instant::now();
        if let Some(at) = self.info_at {
            if now >= at {
                self.info_at = None;
                self.ui.update_timers();
                self.show_info();
            } else {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        if now >= self.tick_at {
            self.ui.update_timers();
            self.tick(now);
        }
        if let (Some(at), Some(every)) = (self.screenshot_at, self.options.screenshot_every)
            && now >= at
        {
            self.request_screenshot();
            self.screenshot_at = Some(now + every);
        }
        if let Some(at) = self.screenshot_at {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        wake = Some(wake.map_or(self.tick_at, |w| w.min(self.tick_at)));
        // Start waiting for the recorded device to play gives up at its limit (recording T026).
        self.tick_device(now);
        if let Some(at) = self.device_wait_until() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The same for a screen, window or cast, and the recorded window's check (T040).
        self.tick_screen(now);
        if let Some(at) = self.screen_wake() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The Record panel's shown card tab reads its list again (T041).
        self.tick_cards(now);
        if let Some(at) = self.cards_wake() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // Start's "Starting…" (FR-003).
        self.show_record_starting();
        // A start with no first frame fails at its limit (FR-028).
        if let Some(at) = self.recordings.machine.start_by() {
            if now >= at {
                self.recording_event(crate::recording::Event::Tick);
            } else {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        // A quit waiting for the recording's file gives up at its limit (recording T020).
        if let Some(at) = self.recordings.machine.quit_by() {
            if now >= at {
                self.recording_event(crate::recording::Event::Tick);
            } else {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        // The `[record]` line (recording T032).
        if let Some(at) = self.print_record_stats(now) {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // The `[live]` line (direct link T041).
        if let Some(at) = self.print_live_stats(now) {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // A start with no key chunk served fails at its limit, a quit waiting for the live's end
        // gives up at its own (direct link T026).
        self.tick_live(now);
        if let Some(at) = self.live_wake() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // Access gathers again every 30 s during a live (direct link T035).
        self.tick_access(now);
        if let Some(at) = self.access_wake() {
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // Quit once the recording's file is finished and the live has ended.
        if self.recordings.quit && self.lives.quit {
            event_loop.exit();
            return;
        }
        if let Some(sound) = &mut self.sound {
            sound.print_stats(now);
            sound.open_queued(now);
            sound.tick_sounds(now);
            sound.tick_inputs(now);
            for at in [
                sound.next_stats(),
                sound.next_open(),
                sound.next_sounds(),
                sound.next_inputs(),
            ]
            .into_iter()
            .flatten()
            {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Quit sequence (FR-014): the session and the test video stop first so no frame arrives
        // during the stop, then the audio session (at most 1 s, research R9) and the device
        // monitor; the video thread holds the surface, so it stops while the window still exists;
        // then the settings are flushed and the window destroyed. An audio thread still alive
        // ends with the process (`main` exits with `std::process::exit`).
        self.awake = None;
        self.close_session();
        self.drop_recordings();
        self.drop_lives();
        self.drop_panel_cast();
        self.screens.close_all();
        self.sources.close_all();
        if let Some(sound) = &mut self.sound {
            sound.quit();
        }
        if let Some(mut monitor) = self.monitor_devices.take() {
            monitor.stop();
        }
        if let Some((test_video, _timers)) = self.test_video.take() {
            test_video.close();
        }
        if let Some(mut video) = self.video.take() {
            video.stop();
        }
        // The screenshots already taken are written and copied first (research R5).
        if let Some(mut worker) = self.screenshot_worker.take() {
            worker.stop(crate::screenshot::QUIT_WAIT);
        }
        self.store.flush();
        // Releasing the name before the window is destroyed lets a start during the rest of the
        // quit become the new instance.
        self.tray = None;
        self.instance = None;
        self.snap = None;
        self.window = None;
        log::info!("quit");
    }
}

/// The camera privacy switch, for the session's error mapping (research R6).
fn camera_access() -> capture::Access {
    match platform::access(platform::Capability::Camera) {
        platform::Access::Allowed => capture::Access::Allowed,
        platform::Access::Denied => capture::Access::Denied,
        platform::Access::Unknown => capture::Access::Unknown,
    }
}

/// Hands the bubbles' arrangement to the layout (preview extras research R6), at start and after
/// each change.
fn show_arrangement(app: &crate::ui::AppWindow, arrangement: &settings::Arrangement) {
    let arrays = bubbles::slint_arrays(arrangement);
    app.set_bubble_corner(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.corner)));
    app.set_bubble_rank(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.rank)));
    app.set_bubble_pinned(slint::ModelRc::new(slint::VecModel::from_slice(&arrays.pinned)));
}

/// Why the screens are kept on, if they are (hardening FR-011): a recording or a live runs, or a
/// device plays in a visible preview.
fn display_reason(previewing: bool, recording: bool, live: bool) -> Option<&'static str> {
    if recording {
        Some("recording")
    } else if live {
        Some("live")
    } else if previewing {
        Some("preview")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_public_address_field_takes_what_the_file_reads_back() {
        for text in ["", "203.0.113.7", "me.duckdns.org", "my-pc.example.com"] {
            assert!(public_address_valid(text), "{text}");
        }
        // A name without a dot, a URL, a port, IPv6, a bad label or a numeric last label.
        for text in [
            "localhost",
            "http://me.duckdns.org",
            "me.duckdns.org:8787",
            "2001:db8::1",
            "-me.duckdns.org",
            "1.2.3.4.5",
            "me..org",
        ] {
            assert!(!public_address_valid(text), "{text}");
        }
    }

    #[test]
    fn the_screens_stay_on_while_anything_shows_or_runs() {
        assert_eq!(display_reason(false, false, false), None);
        assert_eq!(display_reason(true, false, false), Some("preview"));
        assert_eq!(display_reason(true, true, false), Some("recording"));
        assert_eq!(display_reason(false, false, true), Some("live"));
        assert_eq!(display_reason(false, true, true), Some("recording"));
    }
}
