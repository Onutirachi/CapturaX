//! Tests on a session bus of their own, with stand-in services.

use std::process::Command;

/// Set in the copy of this program that runs on the bus of its own.
const ON_OWN_BUS: &str = "CAPTURAX_TEST_OWN_BUS";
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

/// Whether the caller is on a bus of its own; if not, runs the test `name` of
/// `module` (its `module_path!()`) again on one.
pub(super) fn on_own_bus(module: &str, name: &str) -> bool {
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
        .args(["--exact", &format!("{}::{name}", module.split_once("::").unwrap().1)])
        .arg("--nocapture")
        .env(ON_OWN_BUS, "1")
        .output();
    let _ = std::fs::remove_file(&config);
    let output = status.expect("dbus-run-session (package dbus or dbus-daemon)");
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{name} on its own bus: {said}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}
