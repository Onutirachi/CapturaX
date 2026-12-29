//! Keeping the screens on (device preview FR-035, research R19; hardening FR-011, research R9;
//! code structure research R9): while the app shows a device, records or streams, the system does
//! not turn the screens off or sleep for inactivity. Windows: a power request (display and system
//! required); Linux: the first service of the session bus that takes the hold and, on X11, the X
//! server too, kept on a thread of its own (each hold ends with its connection), and on Wayland also
//! an idle inhibitor on the window's surface while the preview plays in sight, which some compositors
//! heed when they do not offer the bus inhibit (compatibility FR-029).

use std::sync::Arc;

use winit::window::Window;

use crate::os;

/// Held while the screens must stay on; dropping it gives the system its idle rules back, as does
/// the process ending, however it ends.
pub struct DisplayHold(os::power::Hold);

impl DisplayHold {
    /// Asks the system to keep the screens on, `reason` shown where the system lists such
    /// requests (`powercfg /requests` on Windows). A refusal is logged; the hold then does nothing.
    pub fn new(reason: &str) -> DisplayHold {
        DisplayHold(os::power::Hold::new(reason))
    }

    /// Also keeps the screens on through `window`'s own surface while it is in sight (Wayland's
    /// idle inhibitor; nothing elsewhere), or stops that with `None`. The hold keeps the window
    /// alive until the inhibitor is gone, so the inhibitor never outlives its surface.
    pub fn keep_surface(&mut self, window: Option<&Arc<Window>>) {
        self.0.keep_surface(window);
    }
}
