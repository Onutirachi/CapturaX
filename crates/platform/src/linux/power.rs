//! The display hold on Linux: `org.freedesktop.ScreenSaver.Inhibit` on the session bus (KDE and
//! GNOME honour it with no dialog). The inhibit lasts as long as the connection that asked, so a
//! thread keeps it and calls `UnInhibit` when the hold is dropped.

use std::sync::mpsc;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};

/// How long the screen saver may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct Hold(Option<mpsc::Sender<()>>);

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
        match spawned {
            Ok(_) => Hold(Some(stop)),
            Err(error) => {
                log::warn!("power: no thread for the display hold: {error}");
                Hold(None)
            }
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(stop) = self.0.take() {
            let _ = stop.send(());
        }
    }
}

fn screen_saver(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(
        connection,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
    )
}

fn inhibit(reason: &str) -> zbus::Result<(Connection, u32)> {
    let connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()?;
    let cookie: u32 = screen_saver(&connection)?.call("Inhibit", &("CapturaX", reason))?;
    log::info!("power: the screen saver holds the screens on (cookie {cookie})");
    Ok((connection, cookie))
}
