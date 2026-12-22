//! The displays kept on (device preview research R19): on Wayland an idle inhibitor on the window's
//! own `wl_surface`, which the compositor heeds only while the window is in sight (winit cannot tell
//! whether it is minimized there); elsewhere, or without that protocol, `Inhibit` of
//! `org.freedesktop.ScreenSaver`, which ends with its bus connection.

use std::sync::mpsc::{Sender, channel};

use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::window::Window;

pub(crate) enum DisplayGuard {
    Wayland {
        _inhibitor: Inhibitor,
    },
    /// The thread that holds the bus connection ends when this goes.
    Bus {
        _held: Sender<()>,
    },
}

impl DisplayGuard {
    pub(crate) fn new(window: &Window) -> Self {
        match Inhibitor::new(window) {
            Ok(Some(inhibitor)) => return Self::Wayland { _inhibitor: inhibitor },
            Ok(None) => {}
            Err(e) => log::info!("displays kept on over the bus: {e}"),
        }
        let (held, released) = channel::<()>();
        // The service may have to start first: never on the caller's thread.
        std::thread::spawn(move || match inhibit() {
            Ok(_connection) => {
                let _ = released.recv();
            }
            Err(e) => log::warn!("cannot keep the displays on: {e}"),
        });
        Self::Bus { _held: held }
    }
}

/// `Inhibit` on a connection of its own: the service ends it when the connection closes.
fn inhibit() -> zbus::Result<zbus::blocking::Connection> {
    let connection = zbus::blocking::Connection::session()?;
    connection.call_method(
        Some("org.freedesktop.ScreenSaver"),
        "/org/freedesktop/ScreenSaver",
        Some("org.freedesktop.ScreenSaver"),
        "Inhibit",
        &("CapturaX", "Preview playing"),
    )?;
    Ok(connection)
}

pub(crate) struct Inhibitor {
    inhibitor: ZwpIdleInhibitorV1,
    connection: Connection,
}

impl Inhibitor {
    /// None when the window is not a Wayland one.
    fn new(window: &Window) -> Result<Option<Self>, String> {
        let display = window.display_handle().map_err(|e| e.to_string())?;
        let handle = window.window_handle().map_err(|e| e.to_string())?;
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(handle)) =
            (display.as_raw(), handle.as_raw())
        else {
            return Ok(None);
        };
        // SAFETY: the display belongs to winit, which outlives the window and so this guard; the
        // backend made from it does not close it when dropped.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
        let manager: ZwpIdleInhibitManagerV1 = globals
            .bind(&queue.handle(), 1..=1, ())
            .map_err(|e| format!("no zwp_idle_inhibit_manager_v1: {e}"))?;
        // SAFETY: the pointer is the live window's `wl_surface` proxy.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()) }
            .map_err(|e| e.to_string())?;
        let surface = WlSurface::from_id(&connection, id).map_err(|e| e.to_string())?;
        let inhibitor = manager.create_inhibitor(&surface, &queue.handle(), ());
        manager.destroy();
        queue.roundtrip(&mut State).map_err(|e| e.to_string())?;
        Ok(Some(Self { inhibitor, connection }))
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        let _ = self.connection.flush();
    }
}

/// Nothing to keep: none of these objects sends an event this needs.
struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpIdleInhibitManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpIdleInhibitManagerV1,
        _: <ZwpIdleInhibitManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpIdleInhibitorV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpIdleInhibitorV1,
        _: <ZwpIdleInhibitorV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
