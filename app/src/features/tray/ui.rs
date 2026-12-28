//! The tray icon: its texts, read from the interface's catalog.

use platform::tray::Labels;
use settings::Settings;
use slint::{ComponentHandle, Global};

use super::logic::Event;
use crate::core::Proxy;
use crate::ui::{AppWindow, Prefs, Texts};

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

/// Offers Keep in tray in the settings panel while the system has a tray.
pub fn offer(app: &AppWindow, available: bool) {
    app.global::<Prefs>().set_tray_available(available);
}

/// Shows Keep in tray in the settings panel, offered where the system has a tray, and binds it.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings, available: bool) {
    let prefs = app.global::<Prefs>();
    offer(app, available);
    prefs.set_keep_in_tray(settings.general.keep_in_tray);
    let on = proxy.clone();
    prefs.on_keep_in_tray_changed(move |v| {
        let _ = on.send_event(Event::KeepInTrayPicked(v));
    });
}
