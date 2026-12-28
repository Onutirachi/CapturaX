//! The screens and windows a recording can capture (recording research R7, R13).
//!
//! Screens come from `QueryDisplayConfig`: each active path's monitor model and device path, the
//! source mode's desktop position and size, the target's refresh rate; the source's GDI name
//! (`\\.\DISPLAYn`) finds its current `HMONITOR`. Windows come from `EnumWindows` through
//! [`is_listed`]; their icons (the executable's, cached per path, else the window's) are drawn at
//! 64 × 64 twice, over black and over white, and unblended into straight RGBA.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GdiFlush, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW,
    MonitorFromWindow, SelectObject,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Shell::SHDefExtractIconW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, EnumWindows, GCLP_HICON, GCLP_HICONSM, GW_OWNER, GWL_EXSTYLE, GetClassLongPtrW,
    GetClientRect, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, IsIconic, IsWindow, IsWindowVisible,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WINDOWPLACEMENT, WM_GETICON, WPF_RESTORETOMAXIMIZED,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::capture::{Rgba, Screen, Window, WindowState, WindowTraits, app_key, is_listed, refresh_hz, unblend};

/// The icons' size, pixels: large enough for the app to shrink them sharply to any size it shows.
const ICON_SIZE: u32 = 64;

/// How long a window may take to answer `WM_GETICON`, ms; a hung window is skipped at once.
const ICON_TIMEOUT_MS: u32 = 100;

pub(crate) fn screens() -> Vec<Screen> {
    let Some((paths, modes)) = display_config() else {
        return Vec::new();
    };
    let monitors = monitors();
    paths
        .iter()
        .filter_map(|path| {
            // SAFETY: without `QDC_VIRTUAL_MODE_AWARE` the union holds the mode index.
            let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
            let mode = modes
                .get(index)
                .filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)?;
            // SAFETY: a source mode entry holds the source mode.
            let source = unsafe { mode.Anonymous.sourceMode };
            let (model, device_path) = target_name(path)?;
            let gdi_name = source_name(path);
            let handle = monitors
                .iter()
                .find(|(_, name)| Some(name) == gdi_name.as_ref())
                .map_or(0, |(handle, _)| *handle as usize as u64);
            let rate = path.targetInfo.refreshRate;
            Some(Screen {
                path: device_path,
                model,
                left: source.position.x,
                top: source.position.y,
                width: source.width,
                height: source.height,
                refresh_hz: refresh_hz(rate.Numerator, rate.Denominator),
                handle,
            })
        })
        .collect()
}

pub(crate) fn windows() -> Vec<Window> {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into the vector behind `lparam`, which outlives the call.
    unsafe { EnumWindows(Some(collect_window), &mut handles as *mut Vec<HWND> as LPARAM) };
    // SAFETY: no preconditions.
    let own_process = unsafe { GetCurrentProcessId() };
    handles
        .into_iter()
        .filter(|&hwnd| is_listed(&traits(hwnd), own_process))
        .map(read_window)
        .collect()
}

/// The process of every window [`windows`] lists, without reading the windows: the apps open
/// (recording research R13).
pub(crate) fn window_processes() -> Vec<u32> {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into the vector behind `lparam`, which outlives the call.
    unsafe { EnumWindows(Some(collect_window), &mut handles as *mut Vec<HWND> as LPARAM) };
    // SAFETY: no preconditions.
    let own_process = unsafe { GetCurrentProcessId() };
    handles
        .into_iter()
        .map(traits)
        .filter(|traits| is_listed(traits, own_process))
        .map(|traits| traits.process_id)
        .collect()
}

pub(crate) fn window_state(handle: u64) -> Option<WindowState> {
    let hwnd = handle as usize as HWND;
    // SAFETY: both calls accept any value and answer false for a handle that is not a window.
    unsafe {
        if IsWindow(hwnd) == 0 {
            None
        } else if IsIconic(hwnd) != 0 {
            Some(WindowState::Minimized)
        } else {
            Some(WindowState::Normal)
        }
    }
}

/// The active paths and their modes; None when the query fails.
pub(super) fn display_config() -> Option<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    // The topology can change between the two calls: ask again while the buffers are too small.
    for _ in 0..4 {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        // SAFETY: the out pointers are to locals.
        let sized = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) };
        if sized != ERROR_SUCCESS {
            log::warn!("capture: display config sizes failed ({sized:?})");
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: the arrays hold the counts passed with them.
        let queried = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if queried == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if queried != ERROR_SUCCESS {
            log::warn!("capture: display config query failed ({queried:?})");
            return None;
        }
        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        return Some((paths, modes));
    }
    log::warn!("capture: the display config kept changing");
    None
}

/// The target's monitor model and device path; None when the target cannot be read.
fn target_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<(String, String)> {
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: the header starts the packet and states its size.
    let result = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
    if result != 0 {
        log::warn!("capture: target {} name failed ({result})", path.targetInfo.id);
        return None;
    }
    Some((
        from_wide(&name.monitorFriendlyDeviceName),
        from_wide(&name.monitorDevicePath),
    ))
}

/// The source's GDI device name (`\\.\DISPLAYn`).
pub(super) fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> Option<String> {
    let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: the header starts the packet and states its size.
    let result = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
    (result == 0).then(|| from_wide(&name.viewGdiDeviceName))
}

/// Every monitor's handle and GDI device name.
fn monitors() -> Vec<(HMONITOR, String)> {
    let mut found: Vec<(HMONITOR, String)> = Vec::new();
    // SAFETY: the callback only pushes into the vector behind `lparam`, which outlives the call.
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect_monitor),
            &mut found as *mut Vec<(HMONITOR, String)> as LPARAM,
        )
    };
    found
}

unsafe extern "system" fn collect_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> i32 {
    // SAFETY: `lparam` is the vector `monitors` passed, alive during the enumeration.
    let found = unsafe { &mut *(lparam as *mut Vec<(HMONITOR, String)>) };
    // SAFETY: zeroed is a valid MONITORINFOEXW.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the size field says the structure is the extended one.
    if unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) } != 0 {
        found.push((monitor, from_wide(&info.szDevice)));
    }
    1
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> i32 {
    // SAFETY: `lparam` is the vector `windows` passed, alive during the enumeration.
    let handles = unsafe { &mut *(lparam as *mut Vec<HWND>) };
    handles.push(hwnd);
    1
}

/// What [`is_listed`] needs of a window.
fn traits(hwnd: HWND) -> WindowTraits {
    let mut cloaked = 0u32;
    let mut process_id = 0u32;
    // SAFETY: every call takes a window handle (a window gone meanwhile answers zero or fails)
    // and the out pointers are to locals of the size passed.
    unsafe {
        let cloaked_read = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        GetWindowThreadProcessId(hwnd, &mut process_id);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        WindowTraits {
            visible: IsWindowVisible(hwnd) != 0,
            titled: GetWindowTextLengthW(hwnd) > 0,
            cloaked: cloaked_read >= 0 && cloaked != 0,
            tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
            owned: !GetWindow(hwnd, GW_OWNER).is_null(),
            app_window: ex_style & WS_EX_APPWINDOW != 0,
            process_id,
        }
    }
}

fn read_window(hwnd: HWND) -> Window {
    let mut process_id = 0u32;
    // SAFETY: the out pointer is to a local.
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    let executable = executable(process_id);
    // SAFETY: any handle is accepted.
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    let (width, height) = window_size(hwnd, minimized);
    // SAFETY: any handle is accepted; with NEAREST a monitor always comes back.
    let screen = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } as usize as u64;
    Window {
        handle: hwnd as usize as u64,
        process_id,
        app: executable.as_deref().map(app_key).unwrap_or_default(),
        title: title(hwnd),
        icon: window_icon(hwnd, executable.as_deref()),
        width,
        height,
        minimized,
        screen,
    }
}

fn title(hwnd: HWND) -> String {
    // SAFETY: any handle is accepted.
    let length = unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize;
    let mut text = vec![0u16; length + 1];
    // SAFETY: the buffer holds the length passed.
    let copied = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&text[..copied.min(length)])
}

/// The client area's size; for a minimized window (no client area) the restored window's whole
/// size, its screen's work area when it restores maximized (hardening FR-010b).
fn window_size(hwnd: HWND, minimized: bool) -> (u32, u32) {
    let size = |rect: RECT| {
        (
            u32::try_from(rect.right - rect.left).unwrap_or(0),
            u32::try_from(rect.bottom - rect.top).unwrap_or(0),
        )
    };
    if minimized {
        // SAFETY: zeroed is a valid WINDOWPLACEMENT; its length field is set before the call.
        let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
        placement.length = size_of::<WINDOWPLACEMENT>() as u32;
        // SAFETY: the out pointer is to a local with its length set.
        if unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0 {
            let maximized = placement.flags & WPF_RESTORETOMAXIMIZED != 0;
            let work = if maximized { work_area(hwnd) } else { None };
            return size(work.unwrap_or(placement.rcNormalPosition));
        }
        return (0, 0);
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: the out pointer is to a local.
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return (0, 0);
    }
    size(rect)
}

/// The work area of the window's screen (a minimized window's is the one it was on).
fn work_area(hwnd: HWND) -> Option<RECT> {
    // SAFETY: zeroed is a valid MONITORINFOEXW.
    let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: any window handle is accepted; the size field says the structure is the extended one.
    let read = unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info.monitorInfo)
    };
    (read != 0).then_some(info.monitorInfo.rcWork)
}

/// The executable's full path; None when the process cannot be opened (a protected one).
pub(crate) fn executable(process_id: u32) -> Option<String> {
    // SAFETY: a failed open returns null, checked below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let mut path = vec![0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer holds `length` characters; the handle is closed once, after the call.
    let read = unsafe {
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        read
    };
    (read != 0).then(|| String::from_utf16_lossy(&path[..length as usize]))
}

/// The executable's icon, else the window's (`WM_GETICON`, the class icon). The executable's
/// comes first: drawn from its own resources at [`ICON_SIZE`], where a window's icon is often a
/// 32 px one. UWP apps' windows belong to `ApplicationFrameHost`, whose icon is not the app's: the
/// window's is used for them.
fn window_icon(hwnd: HWND, executable: Option<&str>) -> Option<Rgba> {
    let own = executable.filter(|path| {
        !path
            .rsplit(['\\', '/'])
            .next()
            .is_some_and(|file| file.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
    });
    if let Some(image) = own.and_then(executable_icon) {
        return Some(image);
    }
    // The window's and the class's icons belong to the window's process: drawn, never destroyed.
    let asked = [ICON_BIG, ICON_SMALL2, ICON_SMALL]
        .into_iter()
        .map(|kind| {
            let mut icon = 0usize;
            // SAFETY: the out pointer is to a local; a hung window is not waited for.
            let answered = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    kind as usize,
                    0,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    ICON_TIMEOUT_MS,
                    &mut icon,
                )
            };
            if answered == 0 { 0 } else { icon }
        })
        // SAFETY: any handle is accepted; zero when the class has no icon.
        .chain([GCLP_HICON, GCLP_HICONSM].map(|index| unsafe { GetClassLongPtrW(hwnd, index) }))
        .find(|&icon| icon != 0);
    asked.and_then(|icon| draw_icon(icon as HICON))
}

/// The executable's first icon at [`ICON_SIZE`] (`SHDefExtractIconW` picks the closest image in
/// its resources), cached per path: the window list is read every 2 s, and the apps' icons are
/// the same (recording research R13).
pub(crate) fn executable_icon(path: &str) -> Option<Rgba> {
    static CACHE: Mutex<Option<HashMap<String, Option<Rgba>>>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(image) = cache.get(path) {
        return image.clone();
    }
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut icon: HICON = null_mut();
    // SAFETY: the path is NUL-terminated; only the large icon is asked for (the small out pointer
    // may be null), at ICON_SIZE in the low word.
    let found = unsafe { SHDefExtractIconW(wide.as_ptr(), 0, 0, &mut icon, null_mut(), ICON_SIZE) };
    let image = if found == 0 && !icon.is_null() {
        let image = draw_icon(icon);
        // SAFETY: the extracted icon is this process's to destroy, once.
        unsafe { DestroyIcon(icon) };
        image
    } else {
        None
    };
    cache.insert(path.to_owned(), image.clone());
    image
}

/// Draws an icon at [`ICON_SIZE`] over black and over white and unblends the two.
fn draw_icon(icon: HICON) -> Option<Rgba> {
    let black = draw_over(icon, 0x00)?;
    let white = draw_over(icon, 0xFF)?;
    Some(Rgba {
        width: ICON_SIZE,
        height: ICON_SIZE,
        pixels: unblend(&black, &white),
    })
}

/// The icon drawn over a gray level, as a top-down 32-bit DIB's bytes (B, G, R, X).
fn draw_over(icon: HICON, background: u8) -> Option<Vec<u8>> {
    let size = ICON_SIZE as i32;
    let bytes = (ICON_SIZE * ICON_SIZE * 4) as usize;
    // SAFETY: zeroed is a valid BITMAPINFO.
    let mut bitmap: BITMAPINFO = unsafe { std::mem::zeroed() };
    bitmap.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size,
        biHeight: -size,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..bitmap.bmiHeader
    };
    // SAFETY: the DC and bitmap are created, used and deleted here; the DIB's bits are `bytes`
    // long while the bitmap lives, and read only after `GdiFlush`.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(dc, &bitmap, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let drawn = if dib.is_null() || bits.is_null() {
            None
        } else {
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), bytes);
            pixels.fill(background);
            let previous = SelectObject(dc, dib);
            let ok = DrawIconEx(dc, 0, 0, icon, size, size, 0, null_mut(), DI_NORMAL) != 0;
            GdiFlush();
            let copy = ok.then(|| pixels.to_vec());
            SelectObject(dc, previous);
            copy
        };
        if !dib.is_null() {
            DeleteObject(dib);
        }
        DeleteDC(dc);
        drawn
    }
}

/// A NUL-terminated (or full) UTF-16 buffer as a string.
pub(super) fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// The window's client area inside its extended frame bounds (what Windows Graphics Capture
/// gives of a window), physical pixels; None when the window cannot be read.
pub(crate) fn client_in_frame(hwnd: windows::Win32::Foundation::HWND) -> Option<crate::capture::ClientArea> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    let hwnd = hwnd.0 as HWND;
    let (mut client, mut frame, mut origin) = (RECT::default(), RECT::default(), POINT { x: 0, y: 0 });
    // SAFETY: the out pointers are to locals of the right sizes; a stale handle makes the calls
    // fail.
    let ok = unsafe {
        GetClientRect(hwnd, &mut client) != 0
            && ClientToScreen(hwnd, &mut origin) != 0
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut frame).cast::<c_void>(),
                size_of::<RECT>() as u32,
            ) >= 0
    };
    ok.then(|| crate::capture::ClientArea {
        left: origin.x - frame.left,
        top: origin.y - frame.top,
        width: u32::try_from(client.right - client.left).unwrap_or(0),
        height: u32::try_from(client.bottom - client.top).unwrap_or(0),
    })
}
