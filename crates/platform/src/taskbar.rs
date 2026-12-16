//! The taskbar button's icon (direct link FR-037, research R17): on Windows it shows what runs with
//! the tray icon's dots; Linux desktops take it from the desktop entry, so there the tray icon alone
//! shows the state.

use winit::window::Window;

use crate::tray::IconImage;

/// Shows `icon` on `window`'s taskbar button. Nothing on Linux.
pub fn set_taskbar_icon(window: &Window, icon: IconImage<'_>) {
    crate::os::taskbar::set_icon(window, icon);
}
