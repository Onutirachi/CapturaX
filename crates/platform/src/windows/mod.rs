//! Windows implementation of the platform layer.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows_sys::Win32::Media::{TIMERR_NOERROR, timeBeginPeriod, timeEndPeriod};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation,
};
use windows_sys::Win32::System::WindowsProgramming::QueryInterruptTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::platform::windows::{MonitorHandleExtWindows, WindowAttributesExtWindows, WindowExtWindows};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

pub(crate) mod apps;
pub(crate) mod audio;
pub mod autostart;
pub(crate) mod camera;
pub(crate) mod capture;
mod cards;
mod filter;
pub(crate) use cards::cards;
mod dpi_rect;
pub(crate) mod files;
pub(crate) mod gpu_capture;
mod hdr;
pub(crate) mod hotkeys;
pub(crate) mod instance;
pub(crate) mod net;
pub(crate) mod notify;
pub(crate) mod power;
pub(crate) mod privacy;
mod registry;
pub(crate) mod sleep;
pub(crate) mod snap;
pub(crate) use snap::{arranged_rect, set_outer_rect};
pub(crate) mod taskbar;
pub(crate) mod theme;
pub(crate) mod thumbnails;
pub(crate) mod tray;

pub(crate) fn qpc() -> i64 {
    let mut count = 0;
    // SAFETY: the out pointer is to a local. The call cannot fail on Windows XP and later.
    unsafe { QueryPerformanceCounter(&mut count) };
    count
}

/// The interrupt time counts the sleep; in 100 ns.
pub(crate) fn uptime() -> std::time::Duration {
    let mut time = 0;
    // SAFETY: the out pointer is to a local; the call returns nothing and does not fail.
    unsafe { QueryInterruptTime(&mut time) };
    std::time::Duration::from_nanos(time.saturating_mul(100))
}

/// The `Instant` of a performance counter position in 100 ns units (WASAPI's `u64QPCPosition`,
/// recording research R2). A position in the future, or none (0), is now.
pub(crate) fn instant_at_qpc_100ns(position: u64) -> std::time::Instant {
    let now = std::time::Instant::now();
    let mut frequency = 0;
    // SAFETY: the out pointer is to a local. The call cannot fail on Windows XP and later.
    unsafe { QueryPerformanceFrequency(&mut frequency) };
    if position == 0 || frequency <= 0 {
        return now;
    }
    let now_100ns = i128::from(qpc()) * 10_000_000 / i128::from(frequency);
    let age = u64::try_from(now_100ns - i128::from(position)).unwrap_or(0);
    now.checked_sub(std::time::Duration::from_nanos(age.saturating_mul(100)))
        .unwrap_or(now)
}

/// The window's native handle; None if winit gives no Win32 handle.
fn hwnd(window: &Window) -> Option<HWND> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

/// `FileTimeToLocalFileTime`: the offset in force now, which is what a screenshot's time (taken
/// a moment ago) needs.
pub(crate) fn utc_offset(time: std::time::SystemTime) -> i32 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    // 100 ns intervals from 1601-01-01 to 1970-01-01.
    const UNIX_TO_FILETIME: u64 = 116_444_736_000_000_000;
    let Ok(since) = time.duration_since(std::time::UNIX_EPOCH) else {
        return 0;
    };
    let ticks = UNIX_TO_FILETIME + (since.as_secs() * 10_000_000);
    let utc = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: both structures are valid for the call, which only reads `utc` and writes `local`.
    if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } == 0 {
        return 0;
    }
    let local = (u64::from(local.dwHighDateTime) << 32) | u64::from(local.dwLowDateTime);
    ((local as i64 - ticks as i64) / 10_000_000) as i32
}

/// The encoders tell it themselves.
pub(crate) fn card_vendor(_node: &Path) -> Option<u32> {
    None
}

pub(crate) fn app_folder() -> Option<PathBuf> {
    super::exe_folder()
}

/// `%APPDATA%\CapturaX`.
pub(crate) fn user_config_folder() -> Option<PathBuf> {
    dirs::config_dir().map(|folder| folder.join("CapturaX"))
}

pub(crate) fn can_raise_window() -> bool {
    true
}

pub(crate) fn has_grab_cursors() -> bool {
    false
}

/// Windows raises a window with `focus_window`; no activation token is ever offered here.
pub(crate) fn activate(_window: &Window, _token: &str) -> Result<bool, String> {
    Ok(false)
}

pub(crate) fn show_system_message(kind: crate::MessageKind, title: &str, text: &str) {
    let icon = match kind {
        crate::MessageKind::Error => MB_ICONERROR,
        crate::MessageKind::Warning => MB_ICONWARNING,
    };
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | icon | MB_SETFOREGROUND,
        );
    }
}

/// 1 ms timer resolution while it lives; only ended if it was granted.
/// Nothing to request: Windows keeps the GPU's clocks up under the preview's load (research R7).
pub(crate) struct PerformanceGuard;

impl PerformanceGuard {
    pub(crate) fn new(_pci_bus_id: Option<&str>) -> Self {
        Self
    }
}

pub(crate) struct TimerGuard(bool);

impl TimerGuard {
    pub(crate) fn new() -> Self {
        // Windows 11 ignores the request while the window is covered or minimized unless the
        // process opts out of that throttling (StateMask 0 = never ignore it).
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        // SAFETY: `state` is a valid PROCESS_POWER_THROTTLING_STATE that outlives the call, and its
        // size is passed; the pseudo handle of the current process needs no closing.
        let kept = unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                (&raw const state).cast(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            )
        } != 0;
        if !kept {
            log::warn!("timer resolution: may be ignored while the window is covered");
        }
        // SAFETY: plain call; balanced by timeEndPeriod in Drop when granted.
        let granted = unsafe { timeBeginPeriod(1) } == TIMERR_NOERROR;
        if !granted {
            log::warn!("timer resolution: 1 ms not granted");
        }
        Self(granted)
    }
}

impl Drop for TimerGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the granted timeBeginPeriod(1) above.
            unsafe { timeEndPeriod(1) };
        }
    }
}

pub(crate) fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    // Keeps the system shadow (and the rounded corners on Windows 11) without the frame.
    attrs.with_undecorated_shadow(true)
}

pub(crate) use dpi_rect::follow_dpi_rect;

pub(crate) fn set_fullscreen_frame(window: &Window, fullscreen: bool) {
    // Without the shadow, winit no longer moves the client area 1 px down (WM_NCCALCSIZE).
    window.set_undecorated_shadow(!fullscreen);
}

/// The client area minus what lies past the window's rectangle: for the undecorated shadow winit
/// moves the client 1 px down without shrinking it (WM_NCCALCSIZE), so its last row is outside
/// the window. Measured from the rectangles rather than from winit's flags, which follow a
/// maximize late.
pub(crate) fn drawn_size(window: &Window) -> PhysicalSize<u32> {
    let size = window.inner_size();
    let Ok(handle) = window.window_handle() else {
        return size;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return size;
    };
    let hwnd = handle.hwnd.get() as HWND;
    let mut outer = RECT::default();
    let mut client = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: the handle is valid for the window's life; the out pointers are to locals.
    let ok = unsafe {
        GetWindowRect(hwnd, &mut outer) != 0
            && GetClientRect(hwnd, &mut client) != 0
            && ClientToScreen(hwnd, &mut origin) != 0
    };
    if !ok {
        return size;
    }
    let hidden_right = (origin.x + client.right - outer.right).max(0) as u32;
    let hidden_below = (origin.y + client.bottom - outer.bottom).max(0) as u32;
    PhysicalSize::new(
        size.width.saturating_sub(hidden_right),
        size.height.saturating_sub(hidden_below),
    )
}

pub(crate) fn work_area(monitor: &MonitorHandle) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the handle comes from winit's monitor list (a stale one makes the call fail), and
    // `info` is a MONITORINFO with its size set that outlives the call.
    if unsafe { GetMonitorInfoW(monitor.hmonitor() as HMONITOR, &raw mut info) } == 0 {
        return None;
    }
    let r = info.rcWork;
    let size = (
        u32::try_from(r.right - r.left).ok()?,
        u32::try_from(r.bottom - r.top).ok()?,
    );
    Some((PhysicalPosition::new(r.left, r.top), PhysicalSize::new(size.0, size.1)))
}
