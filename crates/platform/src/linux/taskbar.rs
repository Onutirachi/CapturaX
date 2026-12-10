//! Linux has no taskbar badge (recording research R15): the tray icon shows the state.

use winit::window::Window;

pub fn set_recording(_window: &Window, _recording: bool, _description: &str) {}
