//! No screen or window list on Linux: the system's screen sharing portal picks them (recording
//! research R9).

use crate::capture::{Screen, Window, WindowState};

pub(crate) fn screens() -> Vec<Screen> {
    Vec::new()
}

pub(crate) fn windows() -> Vec<Window> {
    Vec::new()
}

pub(crate) fn window_state(_handle: u64) -> Option<WindowState> {
    None
}

/// No preview images on Linux: the portal card shows the stream's first frame (research R21).
pub(crate) mod thumbnails {
    use crate::capture::{Rgba, Thumbnail};

    pub(crate) struct Thumbnails;

    impl Thumbnails {
        pub(crate) fn start(_on_image: impl Fn(Thumbnail, Rgba) + Send + Sync + 'static) -> Self {
            Thumbnails
        }

        pub(crate) fn set(&self, _items: Vec<Thumbnail>) {}
    }
}
