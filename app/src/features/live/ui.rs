//! The live's interface: the live bubble's display menu (direct link FR-038). Each callback only
//! turns the action into an event (code structure FR-009). The Stream panel still goes to `App`
//! until it moves.

use settings::Settings;

use super::logic::{Event, bubble_display, bubble_index};
use crate::core::{Msg, Proxy};
use crate::ui::AppWindow;

/// Shows the saved display and binds the bubble's menu.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    app.set_live_display(bubble_index(settings.overlay.live));
    let on = proxy.clone();
    app.on_live_display_changed(move |index| {
        let _ = on.send_event(Msg::Live(Event::Display(bubble_display(index))));
    });
}
