//! The window's interface: the title bar's callbacks, and what the window and the monitors report
//! read as the logic takes it.

use slint::ComponentHandle;
use winit::dpi::PhysicalPosition;
use winit::keyboard::{Key, NamedKey};
use winit::monitor::MonitorHandle;
use winit::window::{CursorIcon, ResizeDirection, Window};

use super::logic::{Action, Edge, Event, OwnKey, Pointer, placement};
use crate::core::Proxy;
use crate::panels::Panel;
use crate::ui::{AppWindow, Menus, Record, RecordSheet, Stream, WindowState};

/// Binds the title bar's buttons (FR-006).
pub fn bind(app: &AppWindow, proxy: &Proxy) {
    let state = app.global::<WindowState>();
    let send = |action: Action| {
        let proxy = proxy.clone();
        move || {
            let _ = proxy.send_event(Event::Action(action));
        }
    };
    state.on_minimize(send(Action::Minimize));
    state.on_toggle_maximize(send(Action::ToggleMaximize));
    state.on_close(send(Action::Close));
    state.on_toggle_fullscreen(send(Action::ToggleFullscreen));
    state.on_start_move(send(Action::StartMove));
}

/// The window's own key for `key`, if it is one (FR-007).
pub fn own_key(key: &Key) -> Option<OwnKey> {
    match key {
        Key::Named(NamedKey::F11) => Some(OwnKey::F11),
        Key::Named(NamedKey::Escape) => Some(OwnKey::Escape),
        _ => None,
    }
}

/// Whether a menu is open, and whether the settings, the Record or the Stream panel is.
pub fn open(app: &AppWindow) -> (bool, bool) {
    let menu = app.global::<Menus>().get_open();
    let panel = app.get_settings_open() || app.get_record_open() || app.get_stream_open();
    (menu, panel)
}

/// The open Record or Stream panel whose sheet shows (recording FR-017).
pub fn sheet(app: &AppWindow) -> Option<Panel> {
    if app.get_record_open() && app.global::<Record>().get_sheet() != RecordSheet::None {
        Some(Panel::Record)
    } else if app.get_stream_open() && app.global::<Stream>().get_sheet() != RecordSheet::None {
        Some(Panel::Stream)
    } else {
        None
    }
}

/// The window is neither hidden nor minimized; where the system does not say (minimized on
/// Wayland), it counts as on screen.
pub fn on_screen(window: &Window) -> bool {
    window.is_visible() != Some(false) && window.is_minimized() != Some(true)
}

/// The window can be resized from its edges: neither maximized nor fullscreen.
pub fn resizable(window: &Window) -> bool {
    !window.is_maximized() && window.fullscreen().is_none()
}

/// A connected monitor for [`placement::fit`].
pub fn describe(m: &MonitorHandle) -> placement::Monitor {
    let rect = |p: PhysicalPosition<i32>, s: winit::dpi::PhysicalSize<u32>| placement::Rect {
        x: p.x,
        y: p.y,
        width: s.width,
        height: s.height,
    };
    let bounds = rect(m.position(), m.size());
    placement::Monitor {
        name: m.name(),
        bounds,
        work_area: platform::work_area(m).map_or(bounds, |(p, s)| rect(p, s)),
        scale: m.scale_factor(),
    }
}

pub fn resize_direction(edge: Edge) -> ResizeDirection {
    match edge {
        Edge::North => ResizeDirection::North,
        Edge::South => ResizeDirection::South,
        Edge::East => ResizeDirection::East,
        Edge::West => ResizeDirection::West,
        Edge::NorthEast => ResizeDirection::NorthEast,
        Edge::NorthWest => ResizeDirection::NorthWest,
        Edge::SouthEast => ResizeDirection::SouthEast,
        Edge::SouthWest => ResizeDirection::SouthWest,
    }
}

pub fn cursor_icon(pointer: Pointer) -> CursorIcon {
    match pointer {
        Pointer::Default => CursorIcon::Default,
        Pointer::Grab => CursorIcon::Grab,
        Pointer::Grabbing => CursorIcon::Grabbing,
        Pointer::NsResize => CursorIcon::NsResize,
        Pointer::EwResize => CursorIcon::EwResize,
        Pointer::NwseResize => CursorIcon::NwseResize,
        Pointer::NeswResize => CursorIcon::NeswResize,
    }
}
