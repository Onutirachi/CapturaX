//! Linux takes the taskbar button's icon from the desktop entry: the tray icon shows the state.

use winit::window::Window;

use crate::tray::IconImage;

pub(crate) fn set_icon(_window: &Window, _icon: IconImage<'_>) {}
