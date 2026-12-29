//! The display hold on Linux. On the session bus, the first of [`WAYS`] that takes it: the
//! freedesktop screen saver (KDE and GNOME, with no dialog), else GNOME's session manager (MATE and
//! Cinnamon have it too), else the freedesktop power manager (Xfce), else the desktop portal. In an
//! X11 session the X server's own screen saver and display power timers too, always: the portal may
//! say yes and do nothing. Each lasts as long as the connection that asked, so a thread keeps both
//! and gives them back when the hold is dropped (compatibility FR-029, research R10). While the
//! preview plays in sight, an idle inhibitor on the window's own `wl_surface` too (device preview
//! research R19), which the compositor heeds only while the window is in sight (winit cannot tell
//! whether it is minimized there).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::window::Window;
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use zbus::blocking::Connection as Bus;
use zbus::zvariant::{OwnedObjectPath, Value};

/// How long each service may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct Hold {
    stop: Option<mpsc::Sender<()>>,
    surface: Option<Surface>,
}

/// The window's idle inhibitor, and the window it holds alive: fields drop in order, so the
/// inhibitor goes before its surface can.
struct Surface {
    _inhibitor: Inhibitor,
    _window: Arc<Window>,
}

impl Hold {
    pub(crate) fn new(reason: &str) -> Hold {
        let (stop, stopped) = mpsc::channel::<()>();
        let reason = reason.to_string();
        let spawned = std::thread::Builder::new().name("display-hold".into()).spawn(move || {
            // First: it answers at once, and a service that hangs would hold it back.
            let x11 = super::hotkeys::x11_session().then(suspend_x11).and_then(|suspended| {
                suspended
                    .inspect_err(|error| log::warn!("power: the X server did not take the hold: {error}"))
                    .ok()
            });
            let bus = inhibit(&reason);
            // Until the hold is dropped (or the app ends: the sender goes).
            let _ = stopped.recv();
            // Its connection ends here, which ends its suspension.
            drop(x11);
            if let Some((bus, held)) = bus
                && let Err(error) = held.release(&bus)
            {
                log::warn!("power: the hold on the session bus was not released: {error}");
            }
        });
        let stop = match spawned {
            Ok(_) => Some(stop),
            Err(error) => {
                log::warn!("power: no thread for the display hold: {error}");
                None
            }
        };
        Hold { stop, surface: None }
    }

    /// The idle inhibitor on `window`'s surface where it is a Wayland one; `None` drops it.
    pub(crate) fn keep_surface(&mut self, window: Option<&Arc<Window>>) {
        let Some(window) = window else {
            self.surface = None;
            return;
        };
        if self.surface.is_some() {
            return;
        }
        match Inhibitor::new(window) {
            Ok(Some(inhibitor)) => {
                self.surface = Some(Surface {
                    _inhibitor: inhibitor,
                    _window: window.clone(),
                });
            }
            // Not a Wayland window: the bus inhibit alone.
            Ok(None) => {}
            Err(e) => log::info!("power: no idle inhibitor on the window: {e}"),
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.surface = None;
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// Keeps the X server from starting its screen saver and from turning the displays off, for as long
/// as the connection lives.
fn suspend_x11() -> Result<RustConnection, String> {
    fn text(error: impl std::fmt::Display) -> String {
        error.to_string()
    }
    let (connection, _) = x11rb::connect(None).map_err(text)?;
    // `Suspend` came with 1.1.
    let version = connection
        .screensaver_query_version(1, 1)
        .map_err(text)?
        .reply()
        .map_err(text)?;
    let version = (version.server_major_version, version.server_minor_version);
    if version < (1, 1) {
        return Err(format!("its screen saver extension is {}.{}", version.0, version.1));
    }
    connection.screensaver_suspend(1).map_err(text)?.check().map_err(text)?;
    connection.flush().map_err(text)?;
    log::info!("power: the X server holds the screens on");
    Ok(connection)
}

/// "Idle" in the flags of GNOME's session manager, which the portal shares.
const IDLE: u32 = 8;

/// A service of the session bus that keeps the screens on.
#[derive(Debug, Clone, Copy)]
enum Way {
    ScreenSaver,
    SessionManager,
    PowerManagement,
    Portal,
}

/// In the order they are tried. The portal is last: it answers yes before its backend has done
/// anything, so nothing after it would ever be tried.
const WAYS: [Way; 4] = [Way::ScreenSaver, Way::SessionManager, Way::PowerManagement, Way::Portal];

/// What ends a hold.
enum Held {
    Cookie(Way, u32),
    Request(OwnedObjectPath),
}

impl Way {
    /// The service, its object and its interface.
    fn address(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Way::ScreenSaver => (
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
                "org.freedesktop.ScreenSaver",
            ),
            Way::SessionManager => (
                "org.gnome.SessionManager",
                "/org/gnome/SessionManager",
                "org.gnome.SessionManager",
            ),
            Way::PowerManagement => (
                "org.freedesktop.PowerManagement",
                "/org/freedesktop/PowerManagement/Inhibit",
                "org.freedesktop.PowerManagement.Inhibit",
            ),
            Way::Portal => (
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Inhibit",
            ),
        }
    }

    fn inhibit(self, bus: &Bus, reason: &str) -> zbus::Result<Held> {
        const APP: &str = "CapturaX";
        let (service, path, interface) = self.address();
        let (service, interface) = (Some(service), Some(interface));
        let reply = match self {
            Way::ScreenSaver | Way::PowerManagement => {
                bus.call_method(service, path, interface, "Inhibit", &(APP, reason))
            }
            // The 0 stands for no X window.
            Way::SessionManager => bus.call_method(service, path, interface, "Inhibit", &(APP, 0u32, reason, IDLE)),
            Way::Portal => {
                let options = HashMap::from([("reason", Value::from(reason))]);
                bus.call_method(service, path, interface, "Inhibit", &("", IDLE, options))
            }
        }?;
        Ok(match self {
            Way::Portal => Held::Request(reply.body().deserialize()?),
            _ => Held::Cookie(self, reply.body().deserialize()?),
        })
    }
}

impl Held {
    fn release(&self, bus: &Bus) -> zbus::Result<()> {
        match self {
            Held::Cookie(way, cookie) => {
                let (service, path, interface) = way.address();
                let method = match way {
                    Way::SessionManager => "Uninhibit",
                    _ => "UnInhibit",
                };
                bus.call_method(Some(service), path, Some(interface), method, cookie)?;
            }
            Held::Request(path) => {
                let (service, ..) = Way::Portal.address();
                bus.call_method(
                    Some(service),
                    path,
                    Some("org.freedesktop.portal.Request"),
                    "Close",
                    &(),
                )?;
            }
        }
        Ok(())
    }
}

/// The first service that takes the hold, and the connection it lasts with.
fn inhibit(reason: &str) -> Option<(Bus, Held)> {
    let bus = zbus::blocking::connection::Builder::session().and_then(|b| b.method_timeout(TIMEOUT).build());
    let bus = match bus {
        Ok(bus) => bus,
        Err(error) => {
            log::warn!("power: no session bus for the display hold: {error}");
            return None;
        }
    };
    for way in WAYS {
        match way.inhibit(&bus, reason) {
            Ok(held) => {
                log::info!("power: {way:?} holds the screens on");
                return Some((bus, held));
            }
            Err(error) => log::info!("power: {way:?} did not take the hold: {error}"),
        }
    }
    log::warn!("power: no service on the session bus took the display hold");
    None
}

struct Inhibitor {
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
