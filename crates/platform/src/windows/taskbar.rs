//! The taskbar button's icon on Windows: the window's own (`WM_SETICON`), not an overlay badge,
//! whose place Windows chooses and which cannot be cut out of the icon (direct link research R17).

use winit::platform::windows::WindowExtWindows;
use winit::window::{Icon, Window};

use crate::tray::IconImage;

pub(crate) fn set_icon(window: &Window, icon: IconImage<'_>) {
    match Icon::from_rgba(icon.rgba.to_vec(), icon.size, icon.size) {
        Ok(icon) => {
            window.set_window_icon(Some(icon.clone()));
            window.set_taskbar_icon(Some(icon));
        }
        Err(e) => log::warn!("taskbar: icon not set: {e}"),
    }
}
