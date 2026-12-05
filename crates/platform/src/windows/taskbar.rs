//! The taskbar button's overlay icon on Windows (recording FR-038, research R15):
//! `ITaskbarList3::SetOverlayIcon` with a red dot at the small icon size, made once.

use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{HSTRING, PCWSTR};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
    ReleaseDC,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO, SM_CXSMICON};
use winit::window::Window;

/// The dot's icon handle (an `HICON` as an integer), made at the first badge and kept for the run.
static ICON: OnceLock<isize> = OnceLock::new();

pub fn set_recording(window: &Window, recording: bool, description: &str) {
    let Some(hwnd) = super::hwnd(window) else {
        return;
    };
    let icon = if recording {
        let icon = *ICON.get_or_init(make_icon);
        if icon == 0 {
            return;
        }
        icon
    } else {
        0
    };
    if let Err(e) = overlay(HWND(hwnd as *mut _), icon, if recording { description } else { "" }) {
        log::warn!("taskbar: badge not set: {e}");
    }
}

/// Sets the overlay `icon` (0: none) with its description.
fn overlay(hwnd: HWND, icon: isize, description: &str) -> windows::core::Result<()> {
    // SAFETY: COM is set up on this thread (apartment-threaded, as winit's OLE already is: then
    // a counted no-op) for the list's life, released before the matching uninitialize.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| {
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            list.HrInit()?;
            let text = HSTRING::from(description);
            let description = if description.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(text.as_ptr())
            };
            list.SetOverlayIcon(hwnd, HICON(icon as *mut _), description)
        })();
        if initialized {
            CoUninitialize();
        }
        result
    }
}

/// The red dot as an icon at the small icon size; 0 when it cannot be made.
fn make_icon() -> isize {
    // SAFETY: plain queries with no pointers.
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
    let size = u32::try_from(size).unwrap_or(16).max(8);
    let rgba = crate::taskbar::dot(size);
    let side = size as i32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            // Top-down rows.
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the DIB section's bits are `size × size` 32-bit pixels, written once before the icon
    // is made from it; the bitmaps are deleted after `CreateIconIndirect` copied them; the screen DC
    // is released.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), dc);
        if color.is_null() || bits.is_null() {
            return 0;
        }
        let out = std::slice::from_raw_parts_mut(bits.cast::<u8>(), rgba.len());
        for (to, [r, g, b, a]) in out.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
            *to = [*b, *g, *r, *a];
        }
        let mask = CreateBitmap(side, side, 1, 1, std::ptr::null());
        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info);
        DeleteObject(color);
        DeleteObject(mask);
        icon as isize
    }
}
