//! The tray icon: its texts, read from the interface's catalog.

use platform::tray::Labels;
use slint::Global;

use crate::ui::{AppWindow, Texts};

/// The tray's texts in the language shown.
pub fn labels(app: &AppWindow) -> Labels {
    let texts = Texts::get(app);
    Labels {
        title: texts.get_app_name().into(),
        open: texts.get_tray_open().into(),
        quit: texts.get_tray_quit().into(),
        record: texts.get_tray_record().into(),
        stop_recording: texts.get_tray_stop_recording().into(),
        live: texts.get_tray_live().into(),
        stop_live: texts.get_tray_stop_live().into(),
    }
}
