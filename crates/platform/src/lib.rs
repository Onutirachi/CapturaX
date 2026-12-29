//! The CapturaX platform layer: the only crate that calls OS-specific APIs (constitution IV,
//! contracts/platform.md). Each function has a Windows and a Linux implementation selected at
//! compile time; the app sees one interface.

use std::path::{Path, PathBuf};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;

pub use os::autostart;

pub mod apps;
pub mod audio;

pub mod capture;

pub mod screencast;

pub mod hotkeys;
/// The live server's socket (spec 20261210-141616-direct-link, research R6).
pub mod net;
pub use hotkeys::{Binding, Hotkey, HotkeyEvent, Hotkeys, Key, Modifier, Modifiers};

mod camera;
pub use camera::{BlockedCamera, CameraFormat, blocked_cameras, camera_current_format, camera_used_by_others};

mod clipboard;
pub use clipboard::{Clipboard, finish as finish_clipboards};

mod files;
pub use files::{
    FolderAnswer, default_screenshots_folder, executable_name, free_space, open_folder, pick_executable, pick_folder,
    show_file, videos_folder,
};

/// Built for Windows: the latency estimate counts the USB transfer there (device-preview
/// data-model.md "Latency estimate"), so the app needs no platform condition of its own.
pub const IS_WINDOWS: bool = cfg!(windows);

mod privacy;
pub use privacy::{Access, Capability, access, open_privacy};

mod activation;
pub use activation::raise_window;

mod gpu;

/// The PCI vendor id of a render node's graphics card (`/dev/dri/renderD128`); none on Windows,
/// where the encoders tell their card's maker themselves.
pub fn card_vendor(node: &Path) -> Option<u32> {
    os::card_vendor(node)
}
pub use gpu::{PerformanceGuard, gpu_performance};

/// A graphics card of the PC (compatibility FR-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicsCard {
    /// Windows' identifier of the card until the next start, as `adapter-luid` gives it.
    pub luid: i64,
    /// The maker's PCI vendor id.
    pub vendor: u32,
    pub name: String,
}

/// The PC's graphics cards, the default one first, without Windows' software renderer. Windows
/// only: empty on Linux, where an encoder tells its render node. It asks the drivers, so not on
/// the main loop.
pub fn cards() -> Vec<GraphicsCard> {
    os::cards()
}

mod notify;
pub use notify::{Notice, NoticeIcon, init_notifications, notify};

pub mod snap;

mod power;
pub use power::DisplayHold;
pub mod taskbar;
pub mod theme;
pub mod tray;

mod single_instance;
mod sleep;
pub use single_instance::{
    ANSWER_WAIT, Answer, Claim, Client, Listener, Reply, Serving, Start, claim_instance, claim_or_show, instance_name,
};

/// The folder the app's settings and log go to first (FR-026): the executable's folder, or on
/// Linux the folder of the AppImage when running from one.
pub fn app_folder() -> PathBuf {
    os::app_folder().unwrap_or_else(|| PathBuf::from("."))
}

/// The per-user folder the settings go to when the application folder is not writable (FR-027):
/// `%APPDATA%\CapturaX` on Windows, `$XDG_CONFIG_HOME/capturax` or `~/.config/capturax` on
/// Linux. None when the system gives no such folder.
pub fn user_config_folder() -> Option<PathBuf> {
    os::user_config_folder()
}

/// Whether the app can keep files in `folder` (FR-026): creates the folder if it is missing,
/// then creates and removes a probe file in it.
pub fn is_writable(folder: &Path) -> bool {
    const PROBE: &str = ".capturax-write-probe";
    if let Err(err) = std::fs::create_dir_all(folder) {
        log::debug!("{} not writable: {err}", folder.display());
        return false;
    }
    let probe = folder.join(PROBE);
    // Not `create_new`: a probe left by a killed start must not make the folder look read-only.
    let created = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe);
    match created.map(drop).and_then(|()| std::fs::remove_file(&probe)) {
        Ok(()) => true,
        Err(err) => {
            log::debug!("{} not writable: {err}", folder.display());
            false
        }
    }
}

/// Whether a window of this app may bring itself to the front when another start asks it to
/// (FR-013): true on Windows and X11, false on Wayland, where only the user's action raises a
/// window.
pub fn can_raise_window() -> bool {
    os::can_raise_window()
}

/// Whether the system has its own grab hands (preview extras FR-015, research R8): true on Linux,
/// where the cursor theme draws `grab` and `grabbing`; false on Windows, which has none (winit
/// shows the four-way arrow), so the app draws its own there.
pub fn has_grab_cursors() -> bool {
    os::has_grab_cursors()
}

/// What a system message is about; it sets the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    /// The app cannot go on (FR-036).
    Error,
    /// Something the user should know, nothing failed (FR-013).
    Warning,
}

/// Shows a blocking message outside the window, for what the window cannot show (FR-013,
/// FR-036). Falls back to stderr where no message box exists.
pub fn show_system_message(kind: MessageKind, title: &str, text: &str) {
    match kind {
        MessageKind::Error => log::error!("{title}: {text}"),
        MessageKind::Warning => log::warn!("{title}: {text}"),
    }
    os::show_system_message(kind, title, text);
}

/// The window's platform attributes: the system shadow and rounded corners of a frameless window
/// on Windows, the app id on Linux (contracts/platform.md).
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    os::window_attributes(attrs)
}

/// Keeps a window that is being dragged or resized onto another monitor's scale on the
/// rectangle the system suggests (Windows; research R5). Call once after creating the window.
pub fn follow_dpi_rect(window: &Window) {
    os::follow_dpi_rect(window);
}

/// Prepares the frameless window's frame for fullscreen or for leaving it: on Windows the shadow's
/// 1 px top strip is removed while fullscreen (research R5). Call before entering fullscreen and
/// after leaving it. Nothing to do on Linux.
pub fn set_fullscreen_frame(window: &Window, fullscreen: bool) {
    os::set_fullscreen_frame(window, fullscreen);
}

/// The size to draw the window's content at, physical pixels: on Windows the inner size without
/// the row the undecorated shadow pushes below the window, while neither maximized nor
/// fullscreen; drawn at the full inner size, the system would squeeze it into the visible rows
/// and blur everything (research R5). The inner size elsewhere.
pub fn drawn_size(window: &Window) -> PhysicalSize<u32> {
    os::drawn_size(window)
}

/// The part of `monitor` not taken by the taskbar or panels, physical pixels in desktop
/// coordinates (FR-012). None where the OS does not say (Linux): use the monitor's bounds.
pub fn work_area(monitor: &MonitorHandle) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    os::work_area(monitor)
}

/// A window's outer rectangle in physical pixels, desktop coordinates.
pub type Rect = (PhysicalPosition<i32>, PhysicalSize<u32>);

/// The local time's offset from UTC at `time`, in seconds east of UTC (screenshot FR-005: file
/// names in local time); 0 when the system cannot tell.
pub fn utc_offset(time: std::time::SystemTime) -> i32 {
    os::utc_offset(time)
}

/// A raw timestamp for the present log (FR-023, research R8): `QueryPerformanceCounter` on
/// Windows, so the lines match PresentMon's `--qpc_time` columns; `CLOCK_MONOTONIC` in
/// nanoseconds on Linux.
pub fn qpc() -> i64 {
    os::qpc()
}

/// How long the PC has slept (suspended or hibernated), counted from the first call (reliability
/// research R11). It only grows, and only a sleep moves it: a paused or busy app does not. A sleep
/// under 10 s may be added a moment after the app runs again, with the system's word of the wake.
pub fn suspended() -> std::time::Duration {
    os::sleep::suspended()
}

/// Where the window is while the system has it snapped (arranged) on Windows, its outer
/// rectangle; None when it is not snapped, and always on Linux, where the compositor restores
/// tiles itself (FR-025, research R10). Read it before entering fullscreen.
pub fn arranged_rect(window: &Window) -> Option<Rect> {
    os::arranged_rect(window)
}

/// Moves and sizes the window to an outer rectangle without changing its z-order or activating
/// it: puts a window that left fullscreen back where [`arranged_rect`] found it, since winit
/// restores the place before the snap (FR-025). Nothing to do on Linux.
pub fn set_outer_rect(window: &Window, rect: Rect) {
    os::set_outer_rect(window, rect);
}

/// Keeps the system's timers precise while it lives: Windows wakes sleeping threads every 15.6 ms
/// by default, which makes GStreamer's live sources deliver frames in bursts (research R9).
/// Nothing to do on Linux.
#[must_use = "timers stay precise only while the guard lives"]
pub struct TimerGuard {
    _os: os::TimerGuard,
}

/// Asks for 1 ms timer resolution until the guard drops.
pub fn precise_timers() -> TimerGuard {
    TimerGuard {
        _os: os::TimerGuard::new(),
    }
}

/// The running executable's folder.
fn exe_folder() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("capturax-platform-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn writable_folder_is_created_and_left_clean() {
        let folder = scratch("writable").join("nested");
        assert!(is_writable(&folder));
        assert!(folder.is_dir());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        // A probe left behind by a killed start does not count against the folder.
        std::fs::write(folder.join(".capturax-write-probe"), b"x").unwrap();
        assert!(is_writable(&folder));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        std::fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    }

    #[test]
    fn folder_under_a_file_is_not_writable() {
        let base = scratch("file");
        std::fs::create_dir_all(&base).unwrap();
        let file = base.join("plain");
        std::fs::write(&file, b"x").unwrap();
        assert!(!is_writable(&file.join("inside")));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn qpc_moves_forward() {
        let first = qpc();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = qpc();
        assert!(first > 0);
        assert!(second > first);
    }

    #[test]
    fn a_paused_app_is_not_a_sleep() {
        assert_eq!(suspended(), std::time::Duration::ZERO);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(suspended(), std::time::Duration::ZERO);
    }

    #[test]
    fn uptime_runs_with_time() {
        let (before, at) = (os::uptime(), std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(100));
        // Windows moves it at each timer tick, up to 15.6 ms apart.
        assert!((os::uptime() - before).abs_diff(at.elapsed()) < std::time::Duration::from_millis(50));
    }
}
