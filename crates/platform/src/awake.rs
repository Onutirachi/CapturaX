//! Keeping the displays on while a device's preview plays (device preview FR-035, research R19).

use winit::window::Window;

use crate::os;

/// Keeps the displays on while it lives; the system's own timeouts apply again when it drops or the
/// process ends, however it ends. A guard whose request the system refused does nothing (the reason
/// is logged). It belongs to its window: drop it before the window.
#[must_use = "the displays stay on only while the guard lives"]
pub struct DisplayGuard {
    _os: os::awake::DisplayGuard,
}

/// Asks the system to keep the displays on for `window` until the guard drops. On Wayland the
/// compositor heeds it only while the window is in sight.
pub fn keep_displays_on(window: &Window) -> DisplayGuard {
    DisplayGuard {
        _os: os::awake::DisplayGuard::new(window),
    }
}
