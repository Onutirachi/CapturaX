//! The recording's part of the interface outside the Record panel: the recording bubble's display
//! menu (FR-034). The Record panel's callbacks stay bound by `App` until the panel moves.

use settings::Settings;

use super::logic::{Event, bubble_display, bubble_index};
use crate::core::Proxy;
use crate::ui::AppWindow;

/// Shows the saved display and binds its menu.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    app.set_recording_display(bubble_index(settings.overlay.recording));
    let on = proxy.clone();
    app.on_recording_display_changed(move |index| {
        let _ = on.send_event(Event::Display(bubble_display(index)));
    });
}
