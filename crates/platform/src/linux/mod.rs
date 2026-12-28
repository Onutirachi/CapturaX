//! Linux implementation of the platform layer.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::platform::x11::WindowAttributesExtX11;
use winit::window::{Window, WindowAttributes};

mod activation;
pub(crate) use activation::activate;
pub(crate) mod apps;
pub(crate) mod audio;
pub mod autostart;
pub(crate) mod camera;
pub(crate) mod capture;
mod cards;
pub(crate) use capture::thumbnails;
pub(crate) use cards::{card_vendor, cards};
mod desktop_entry;
pub(crate) mod files;
pub(crate) mod hotkeys;
pub(crate) mod instance;
pub(crate) mod net;
pub(crate) mod notify;
mod nvml;
mod pipewire;
mod portal;
pub(crate) mod power;
pub(crate) mod privacy;
pub(crate) mod screencast;
pub(crate) mod sleep;
pub(crate) mod snap;
pub(crate) mod taskbar;
#[cfg(test)]
mod test_bus;
pub(crate) mod theme;
pub(crate) mod tray;

/// The app id: matches the `.desktop` file the packaged app installs (research R12).
const APP_ID: &str = "capturax";

pub(crate) fn app_folder() -> Option<PathBuf> {
    // An AppImage runs from a read-only mount; its settings belong next to the AppImage file.
    match std::env::var_os("APPIMAGE") {
        Some(image) if !image.is_empty() => Path::new(&image).parent().map(PathBuf::from),
        _ => super::exe_folder(),
    }
}

/// `$XDG_CONFIG_HOME/capturax` when it is an absolute path, else `~/.config/capturax`.
pub(crate) fn user_config_folder() -> Option<PathBuf> {
    dirs::config_dir().map(|folder| folder.join(APP_ID))
}

pub(crate) fn has_grab_cursors() -> bool {
    true
}

/// winit picks Wayland whenever a Wayland display is set, and X11 otherwise.
pub(crate) fn can_raise_window() -> bool {
    let set = |var| std::env::var_os(var).is_some_and(|v| !v.is_empty());
    !(set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET"))
}

pub(crate) fn show_system_message(kind: crate::MessageKind, title: &str, text: &str) {
    // kdialog's `--sorry` is its warning box.
    let (kdialog, zenity) = match kind {
        crate::MessageKind::Error => ("--error", "--error"),
        crate::MessageKind::Warning => ("--sorry", "--warning"),
    };
    let shown = run("kdialog", &["--title", title, kdialog, text])
        || run("zenity", &[zenity, "--title", title, "--text", text]);
    if !shown {
        eprintln!("{title}: {text}");
    }
}

/// Runs a dialog program and waits for it; false when it is missing or failed to show.
fn run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|status| status.code().is_some_and(|c| c == 0 || c == 1))
}

/// Linux timers are already precise.
pub(crate) use nvml::PerformanceGuard;

pub(crate) struct TimerGuard;

impl TimerGuard {
    pub(crate) fn new() -> Self {
        Self
    }
}

pub(crate) fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    let attrs = WindowAttributesExtWayland::with_name(attrs, APP_ID, APP_ID);
    WindowAttributesExtX11::with_name(attrs, APP_ID, APP_ID)
}

pub(crate) fn set_fullscreen_frame(_window: &Window, _fullscreen: bool) {}

pub(crate) fn follow_dpi_rect(_window: &Window) {}

pub(crate) fn drawn_size(window: &Window) -> PhysicalSize<u32> {
    window.inner_size()
}

/// `localtime_r`'s `tm_gmtoff`, declared here like `clock_gettime` below.
pub(crate) fn utc_offset(time: std::time::SystemTime) -> i32 {
    // glibc's `struct tm` on 64-bit Linux.
    #[repr(C)]
    struct Tm {
        fields: [i32; 9],
        gmtoff: i64,
        zone: *const std::ffi::c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let Ok(since) = time.duration_since(std::time::UNIX_EPOCH) else {
        return 0;
    };
    let secs = since.as_secs() as i64;
    let mut tm = Tm {
        fields: [0; 9],
        gmtoff: 0,
        zone: std::ptr::null(),
    };
    // SAFETY: `secs` and `tm` match `time_t` and `struct tm` on 64-bit Linux and outlive the
    // call; a null result means it failed and `tm` is not read.
    if unsafe { localtime_r(&secs, &mut tm) }.is_null() {
        return 0;
    }
    tm.gmtoff as i32
}

/// `CLOCK_MONOTONIC` in nanoseconds.
pub(crate) fn qpc() -> i64 {
    const CLOCK_MONOTONIC: i32 = 1;
    clock(CLOCK_MONOTONIC)
}

/// `CLOCK_BOOTTIME` counts the sleep, `CLOCK_MONOTONIC` does not.
pub(crate) fn uptime() -> std::time::Duration {
    const CLOCK_BOOTTIME: i32 = 7;
    std::time::Duration::from_nanos(u64::try_from(clock(CLOCK_BOOTTIME)).unwrap_or(0))
}

/// A system clock in nanoseconds. Declared here rather than through the `libc` crate: one call, to
/// the C library std already links.
fn clock(clock: i32) -> i64 {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }
    let mut time = Timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: `time` matches `struct timespec` on 64-bit Linux (64-bit `time_t` and `long`) and
    // outlives the call; both clocks always exist, so the call does not fail.
    unsafe { clock_gettime(clock, &mut time) };
    time.tv_sec * 1_000_000_000 + time.tv_nsec
}

/// The `Instant` of a `CLOCK_MONOTONIC` time in nanoseconds (PipeWire's `pw_time.now`,
/// recording research R2). A time in the future is now.
pub(crate) fn instant_at_monotonic_ns(time: i64) -> std::time::Instant {
    let now = std::time::Instant::now();
    let age = u64::try_from(qpc() - time).unwrap_or(0);
    now.checked_sub(std::time::Duration::from_nanos(age)).unwrap_or(now)
}

/// KWin restores a tile itself after fullscreen (checked in the app shell).
pub(crate) fn arranged_rect(_window: &Window) -> Option<crate::Rect> {
    None
}

pub(crate) fn set_outer_rect(_window: &Window, _rect: crate::Rect) {}

/// Wayland does not tell clients about panels; X11's `_NET_WORKAREA` covers all monitors at once.
pub(crate) fn work_area(_monitor: &MonitorHandle) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    None
}
