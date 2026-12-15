//! Keeping the screens on (hardening FR-011, research R9): while the app shows a device, records
//! or streams, the system does not turn the screens off or sleep for inactivity. Windows: a power
//! request (display and system required); Linux: the freedesktop screen saver's inhibit on the
//! session bus, kept on a thread of its own (the inhibit ends with its connection).

use crate::os;

/// Held while the screens must stay on; dropping it gives the system its idle rules back.
pub struct DisplayHold(#[allow(dead_code, reason = "held: dropping it releases the hold")] os::power::Hold);

impl DisplayHold {
    /// Asks the system to keep the screens on, `reason` shown where the system lists such
    /// requests (`powercfg /requests` on Windows). A refusal is logged; the hold then does nothing.
    pub fn new(reason: &str) -> DisplayHold {
        DisplayHold(os::power::Hold::new(reason))
    }
}
