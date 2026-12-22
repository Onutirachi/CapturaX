//! The display hold on Linux: `org.freedesktop.ScreenSaver.Inhibit` on the session bus (KDE and
//! GNOME honour it with no dialog). The inhibit lasts as long as the connection that asked, so a
//! thread keeps it and calls `UnInhibit` when the hold is dropped. While the preview plays in
//! sight, an idle inhibitor on the window's own `wl_surface` too (device preview research R19),
//! which the compositor heeds only while the window is in sight (winit cannot tell whether it is
//! minimized there).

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
use zbus::blocking::{Connection as Bus, Proxy as BusProxy};

/// How long the screen saver may take to answer.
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
            let (connection, cookie) = match inhibit(&reason) {
                Ok(held) => held,
                Err(error) => {
                    log::warn!("power: the screen saver did not take the hold: {error}");
                    return;
                }
            };
            // Until the hold is dropped (or the app ends: the sender goes).
            let _ = stopped.recv();
            if let Err(error) = screen_saver(&connection).and_then(|p| p.call::<_, _, ()>("UnInhibit", &(cookie,))) {
                log::warn!("power: the screen saver hold was not released: {error}");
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

fn screen_saver(connection: &Bus) -> zbus::Result<BusProxy<'static>> {
    BusProxy::new(
        connection,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
    )
}

fn inhibit(reason: &str) -> zbus::Result<(Bus, u32)> {
    let connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()?;
    let cookie: u32 = screen_saver(&connection)?.call("Inhibit", &("CapturaX", reason))?;
    log::info!("power: the screen saver holds the screens on (cookie {cookie})");
    Ok((connection, cookie))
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
