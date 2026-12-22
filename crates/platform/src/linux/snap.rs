//! No snap layouts flyout on Linux (FR-011): nothing to attach.

use winit::window::Window;

use crate::snap::{ButtonRect, SnapEvent};

pub(crate) struct Snap;

impl Snap {
    pub(crate) fn set_button(&self, _rect: Option<ButtonRect>) {}
}

pub(crate) fn attach(_window: &Window, _on_event: Box<dyn Fn(SnapEvent)>) -> Snap {
    Snap
}
