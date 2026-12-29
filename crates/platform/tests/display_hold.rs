//! The ways the display hold is asked for on Linux, on a session bus of its own with stand-in
//! services, and against a real X server (compatibility FR-029).
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use capturax_platform::DisplayHold;
use x11rb::connection::Connection as _;
use x11rb::protocol::screensaver::{ConnectionExt as _, State};
use x11rb::protocol::xproto::{Blanking, ConnectionExt as _, Exposures, ScreenSaver as ForceScreenSaver};
use zbus::fdo;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// Set in the copy of this program that runs on the bus of its own.
const ON_OWN_BUS: &str = "CAPTURAX_TEST_OWN_BUS";
const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a call that should not come.
const QUIET: Duration = Duration::from_millis(300);
/// A bus that starts no service by itself: the PC's own portal would answer for the desktop.
const BUS: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>"#;
const REQUEST: &str = "/org/freedesktop/portal/desktop/request/1_1/t";

/// Whether the caller is on a bus of its own, with no X server; if not, runs the test `name` again
/// on one.
fn on_own_bus(name: &str) -> bool {
    if std::env::var_os(ON_OWN_BUS).is_some() {
        return true;
    }
    let config = std::env::temp_dir().join(format!("capturax-{}-{name}.conf", std::process::id()));
    std::fs::write(&config, BUS).unwrap();
    let status = Command::new("dbus-run-session")
        .arg("--config-file")
        .arg(&config)
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(ON_OWN_BUS, "1")
        .env("XDG_SESSION_TYPE", "wayland")
        .status();
    let _ = std::fs::remove_file(&config);
    let status = status.expect("dbus-run-session (package dbus or dbus-daemon)");
    assert!(status.success(), "{name} failed on its own bus");
    false
}

/// What a stand-in was asked, in words.
type Calls = Sender<String>;

fn answer(refuses: bool, cookie: u32) -> fdo::Result<u32> {
    if refuses {
        return Err(fdo::Error::Failed("invented refusal".into()));
    }
    Ok(cookie)
}

/// `org.freedesktop.ScreenSaver`, with the signatures of gnome-settings-daemon's
/// gsd-screensaver-proxy-manager.c.
struct ScreenSaver(Calls, bool);

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn inhibit(&self, app: String, reason: String) -> fdo::Result<u32> {
        let _ = self.0.send(format!("saver inhibit {app} {reason}"));
        answer(self.1, 11)
    }

    #[zbus(name = "UnInhibit")]
    fn un_inhibit(&self, cookie: u32) {
        let _ = self.0.send(format!("saver release {cookie}"));
    }
}

/// `org.gnome.SessionManager`, from gnome-session's org.gnome.SessionManager.xml.
struct SessionManager(Calls, bool);

#[zbus::interface(name = "org.gnome.SessionManager")]
impl SessionManager {
    fn inhibit(&self, app: String, xid: u32, reason: String, flags: u32) -> fdo::Result<u32> {
        let _ = self.0.send(format!("gnome inhibit {app} {xid} {reason} {flags}"));
        answer(self.1, 22)
    }

    fn uninhibit(&self, cookie: u32) {
        let _ = self.0.send(format!("gnome release {cookie}"));
    }
}

/// `org.freedesktop.PowerManagement.Inhibit`, as xfce4-power-manager's xfpm-inhibit.c has it.
struct PowerManagement(Calls, bool);

#[zbus::interface(name = "org.freedesktop.PowerManagement.Inhibit")]
impl PowerManagement {
    fn inhibit(&self, app: String, reason: String) -> fdo::Result<u32> {
        let _ = self.0.send(format!("power inhibit {app} {reason}"));
        answer(self.1, 33)
    }

    #[zbus(name = "UnInhibit")]
    fn un_inhibit(&self, cookie: u32) {
        let _ = self.0.send(format!("power release {cookie}"));
    }
}

/// `org.freedesktop.portal.Inhibit`, from xdg-desktop-portal's org.freedesktop.portal.Inhibit.xml.
struct Portal(Calls);

#[zbus::interface(name = "org.freedesktop.portal.Inhibit")]
impl Portal {
    fn inhibit(&self, window: String, flags: u32, options: HashMap<String, OwnedValue>) -> OwnedObjectPath {
        let reason = String::try_from(options["reason"].try_clone().unwrap()).unwrap();
        let _ = self.0.send(format!("portal inhibit [{window}] {flags} {reason}"));
        REQUEST.try_into().unwrap()
    }
}

struct Request(Calls);

#[zbus::interface(name = "org.freedesktop.portal.Request")]
impl Request {
    fn close(&self) {
        let _ = self.0.send("portal release".into());
    }
}

/// The services of a desktop: which it has, and which of those refuse.
fn desktop(has: &[&str], refuse: &[&str]) -> (zbus::blocking::Connection, Receiver<String>) {
    let (calls, asked) = channel();
    let refuses = |name| refuse.contains(&name);
    let mut builder = zbus::blocking::connection::Builder::session()
        .unwrap()
        .serve_at(
            "/org/freedesktop/ScreenSaver",
            ScreenSaver(calls.clone(), refuses("saver")),
        )
        .unwrap()
        .serve_at(
            "/org/gnome/SessionManager",
            SessionManager(calls.clone(), refuses("gnome")),
        )
        .unwrap()
        .serve_at(
            "/org/freedesktop/PowerManagement/Inhibit",
            PowerManagement(calls.clone(), refuses("power")),
        )
        .unwrap()
        .serve_at("/org/freedesktop/portal/desktop", Portal(calls.clone()))
        .unwrap()
        .serve_at(REQUEST, Request(calls))
        .unwrap();
    for name in has {
        builder = builder
            .name(match *name {
                "saver" => "org.freedesktop.ScreenSaver",
                "gnome" => "org.gnome.SessionManager",
                "power" => "org.freedesktop.PowerManagement",
                "portal" => "org.freedesktop.portal.Desktop",
                other => panic!("{other}"),
            })
            .unwrap();
    }
    (builder.build().unwrap(), asked)
}

/// Holds and lets go on such a desktop: every call it got, in order.
fn calls(has: &[&str], refuse: &[&str]) -> Vec<String> {
    let (connection, asked) = desktop(has, refuse);
    let hold = DisplayHold::new("test");
    let mut calls = Vec::new();
    for _ in 0..=refuse.len() {
        calls.push(asked.recv_timeout(WAIT).expect("a service is asked"));
    }
    // Nothing more is asked, and nothing is released, while the hold lasts.
    assert_eq!(asked.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout));
    drop(hold);
    calls.push(asked.recv_timeout(WAIT).expect("the hold is released"));
    assert_eq!(asked.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout));
    connection.close().unwrap();
    calls
}

#[test]
fn the_first_service_the_desktop_has_takes_the_hold() {
    if !on_own_bus("the_first_service_the_desktop_has_takes_the_hold") {
        return;
    }
    let saver = ["saver inhibit CapturaX test", "saver release 11"];
    let gnome = ["gnome inhibit CapturaX 0 test 8", "gnome release 22"];
    let power = ["power inhibit CapturaX test", "power release 33"];
    let portal = ["portal inhibit [] 8 test", "portal release"];
    assert_eq!(calls(&["saver", "gnome", "power", "portal"], &[]), saver);
    assert_eq!(calls(&["gnome", "power", "portal"], &[]), gnome);
    assert_eq!(calls(&["power", "portal"], &[]), power);
    assert_eq!(calls(&["portal"], &[]), portal);
}

#[test]
fn a_service_that_refuses_leaves_the_hold_to_the_next() {
    if !on_own_bus("a_service_that_refuses_leaves_the_hold_to_the_next") {
        return;
    }
    assert_eq!(
        calls(&["saver", "gnome", "power", "portal"], &["saver", "gnome", "power"]),
        [
            "saver inhibit CapturaX test",
            "gnome inhibit CapturaX 0 test 8",
            "power inhibit CapturaX test",
            "portal inhibit [] 8 test",
            "portal release",
        ]
    );
}

#[test]
fn a_desktop_with_no_service_is_given_up() {
    if !on_own_bus("a_desktop_with_no_service_is_given_up") {
        return;
    }
    let bus = zbus::blocking::Connection::session().unwrap();
    let changes = zbus::blocking::fdo::DBusProxy::new(&bus)
        .unwrap()
        .receive_name_owner_changed()
        .unwrap();
    let (sender, told) = channel();
    std::thread::spawn(move || {
        for change in changes {
            let _ = sender.send(change.args().unwrap().new_owner().is_some());
        }
    });
    let hold = DisplayHold::new("test");
    // Its connection comes, and goes once no service took the hold, which is still there.
    assert_eq!(told.recv_timeout(WAIT), Ok(true));
    assert_eq!(told.recv_timeout(WAIT), Ok(false));
    drop(hold);
}

/// Whether the caller is on an X server of its own (Xvfb), with no session bus; if not, runs the test
/// `name` again on one. Without Xvfb the test is left out, but not in CI.
fn on_own_x_server(name: &str) -> bool {
    if std::env::var_os(ON_OWN_BUS).is_some() {
        return true;
    }
    let server = Command::new("Xvfb")
        .args(["-displayfd", "1", "-nolisten", "tcp"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut server = match server {
        Ok(server) => server,
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("left out: Xvfb does not start: {error}");
            return false;
        }
        Err(error) => panic!("Xvfb (package xvfb): {error}"),
    };
    // It says its number once it takes connections.
    let mut display = String::new();
    let read = BufReader::new(server.stdout.take().unwrap()).read_line(&mut display);
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(ON_OWN_BUS, "1")
        .env("XDG_SESSION_TYPE", "x11")
        .env("DISPLAY", format!(":{}", display.trim()))
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("XAUTHORITY")
        .status();
    let _ = server.kill();
    let _ = server.wait();
    read.unwrap();
    assert!(status.unwrap().success(), "{name} failed on X server :{display}");
    false
}

#[test]
fn the_x_server_starts_no_screen_saver_during_a_hold() {
    if !on_own_x_server("the_x_server_starts_no_screen_saver_during_a_hold") {
        return;
    }
    let (x, screen) = x11rb::connect(None).unwrap();
    let root = x.setup().roots[screen].root;
    let state = || {
        let info = x.screensaver_query_info(root).unwrap().reply().unwrap();
        State::from(info.state)
    };
    let wake = || {
        x.force_screen_saver(ForceScreenSaver::RESET).unwrap().check().unwrap();
        assert_eq!(state(), State::OFF);
    };
    // The saver starts after one second without input.
    let idle = Duration::from_millis(2500);
    x.set_screen_saver(1, 0, Blanking::PREFERRED, Exposures::DEFAULT)
        .unwrap()
        .check()
        .unwrap();
    wake();
    std::thread::sleep(idle);
    assert_eq!(state(), State::ON, "the server's own saver works");

    wake();
    let hold = DisplayHold::new("test");
    std::thread::sleep(idle);
    assert_eq!(state(), State::OFF, "held");
    drop(hold);
    std::thread::sleep(idle);
    assert_eq!(state(), State::ON, "released");
}
