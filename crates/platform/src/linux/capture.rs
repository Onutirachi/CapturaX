//! No screen or window list on Linux: the system's screen sharing portal picks them (recording
//! research R9).

use crate::capture::{Screen, Window, WindowState};

pub fn screens() -> Vec<Screen> {
    Vec::new()
}

pub fn windows() -> Vec<Window> {
    Vec::new()
}

pub fn window_state(_handle: u64) -> Option<WindowState> {
    None
}
