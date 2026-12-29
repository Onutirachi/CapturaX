//! The Linux tray icon and the panel that shows it, on a session bus of its own with a stand-in
//! panel (compatibility FR-029).
#![cfg(target_os = "linux")]

use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use capturax_platform::tray::{self, Labels};

/// Set in the copy of this program that runs on the bus of its own.
const ON_OWN_BUS: &str = "CAPTURAX_TEST_OWN_BUS";
const WAIT: Duration = Duration::from_secs(5);

/// Whether the caller is on a bus of its own; if not, runs the test `name` again on one.
fn on_own_bus(name: &str) -> bool {
    if std::env::var_os(ON_OWN_BUS).is_some() {
        return true;
    }
    let status = Command::new("dbus-run-session")
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(ON_OWN_BUS, "1")
        .status()
        .expect("dbus-run-session (package dbus or dbus-daemon)");
    assert!(status.success(), "{name} failed on its own bus");
    false
}

/// The part of `org.kde.StatusNotifierWatcher` an item talks to, as Plasma answers it: a host is
/// always registered (kde/plasma-workspace, statusnotifierwatcher.cpp).
struct Panel(Sender<String>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Panel {
    fn register_status_notifier_item(&self, service: String) {
        let _ = self.0.send(service);
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }
}

/// A panel that runs until the connection drops, and the items that register with it.
fn panel() -> (zbus::blocking::Connection, Receiver<String>) {
    let (sender, items) = channel();
    let connection = zbus::blocking::connection::Builder::session()
        .unwrap()
        .serve_at("/StatusNotifierWatcher", Panel(sender))
        .unwrap()
        .name("org.kde.StatusNotifierWatcher")
        .unwrap()
        .build()
        .unwrap();
    (connection, items)
}

fn icon() -> tray::Tray {
    let labels = Labels {
        title: "CapturaX".into(),
        ..Labels::default()
    };
    tray::create(&[const { Vec::new() }; 4], &labels, |_| ()).expect("an icon with no panel")
}

#[test]
fn the_icon_shows_with_each_panel_that_comes() {
    if !on_own_bus("the_icon_shows_with_each_panel_that_comes") {
        return;
    }
    assert!(!tray::available());
    let (sender, told) = channel();
    tray::watch(move |available| sender.send(available).unwrap());
    assert_eq!(told.recv_timeout(WAIT), Ok(false));
    let icon = icon();

    // Started later, and then restarted.
    let mut name = String::new();
    for _ in 0..2 {
        let (connection, items) = panel();
        assert_eq!(told.recv_timeout(WAIT), Ok(true));
        assert!(tray::available());
        name = items.recv_timeout(WAIT).expect("the icon registers");
        connection.close().unwrap();
        assert_eq!(told.recv_timeout(WAIT), Ok(false));
    }

    // Dropped, the icon leaves the bus.
    let bus = zbus::blocking::Connection::session().unwrap();
    let bus = zbus::blocking::fdo::DBusProxy::new(&bus).unwrap();
    assert!(bus.name_has_owner(name.as_str().try_into().unwrap()).unwrap());
    drop(icon);
    assert!(!bus.name_has_owner(name.as_str().try_into().unwrap()).unwrap());
}

#[test]
fn a_panel_that_starts_with_the_icon_is_not_missed() {
    if !on_own_bus("a_panel_that_starts_with_the_icon_is_not_missed") {
        return;
    }
    // The panel starts at a different moment of the icon's own start each time.
    for step in 0..40 {
        let starting = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_micros(250 * step));
            panel()
        });
        let icon = icon();
        let (_connection, items) = starting.join().unwrap();
        assert!(items.recv_timeout(WAIT).is_ok(), "missed at step {step}");
        drop(icon);
    }
}
