//! What every XDG desktop portal call shares: the names, the app id's registration and the
//! `Request` paths (portal spec, `org.freedesktop.portal.Request`).

use std::collections::HashMap;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

pub(super) const DESTINATION: &str = "org.freedesktop.portal.Desktop";
pub(super) const PATH: &str = "/org/freedesktop/portal/desktop";
pub(super) const REQUEST: &str = "org.freedesktop.portal.Request";
pub(super) const SESSION: &str = "org.freedesktop.portal.Session";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";

/// Registers the app id (an unsandboxed app has none otherwise); must come before any other
/// portal call on this connection. Older portals have no registry: the call then decides.
/// `who` names the caller in the log.
pub(super) fn register(connection: &Connection, who: &str) {
    let result = Proxy::new(connection, DESTINATION, PATH, REGISTRY).and_then(|registry| {
        let options: HashMap<&str, Value> = HashMap::new();
        registry.call_method("Register", &(super::APP_ID, options)).map(|_| ())
    });
    if let Err(err) = result {
        log::info!("{who}: app id not registered: {err}");
    }
}

/// The connection's unique name as a request path element (`1_42`).
pub(super) fn sender(connection: &Connection) -> String {
    connection
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default()
}

/// The `Request` path a call with `handle_token = token` answers on.
pub(super) fn request_path(sender: &str, token: &str) -> String {
    format!("{PATH}/request/{sender}/{token}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_answer_under_the_sender() {
        assert_eq!(
            request_path("1_42", "capturax_cast_1"),
            "/org/freedesktop/portal/desktop/request/1_42/capturax_cast_1"
        );
    }
}
