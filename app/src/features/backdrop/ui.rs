//! The backdrop's part of the interface: the settings panel's Background, Watermark and Shadow
//! rows, and the ambient light's dock button with its slider and wheel.

use settings::Settings;
use slint::Global;

use super::logic::{Event, Look};
use crate::core::Proxy;
use crate::ui::{AppWindow, Prefs};

/// Shows the saved backdrop and binds its callbacks (F56, F57; preview extras FR-001, FR-001a).
/// The segments' order is the enums' order.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let preview = &settings.preview;
    let prefs = Prefs::get(app);
    prefs.set_background(match preview.background {
        settings::Background::Theme => 0,
        settings::Background::Black => 1,
    });
    prefs.set_watermark(preview.watermark);
    prefs.set_shadow(match preview.shadow {
        settings::Shadow::Always => 0,
        settings::Shadow::Ambient => 1,
        settings::Shadow::Off => 2,
    });
    show(app, &Look::from(preview));
    let on = proxy.clone();
    prefs.on_background_changed(move |index| {
        let background = if index == 1 {
            settings::Background::Black
        } else {
            settings::Background::Theme
        };
        let _ = on.send_event(Event::Background(background));
    });
    let on = proxy.clone();
    prefs.on_watermark_changed(move |v| {
        let _ = on.send_event(Event::Watermark(v));
    });
    let on = proxy.clone();
    prefs.on_shadow_changed(move |index| {
        let shadow = match index {
            0 => settings::Shadow::Always,
            2 => settings::Shadow::Off,
            _ => settings::Shadow::Ambient,
        };
        let _ = on.send_event(Event::Shadow(shadow));
    });
    let on = proxy.clone();
    app.on_ambient_changed(move |intensity, v| {
        let _ = on.send_event(Event::Ambient {
            intensity: intensity.clamp(0, 100) as u8,
            on: v,
        });
    });
    let on = proxy.clone();
    app.on_ambient_wheel(move |delta| {
        let _ = on.send_event(Event::Wheel(delta));
    });
}

/// The state messages' tones (light text on black in both themes) and the ambient light's button.
pub fn show(app: &AppWindow, look: &Look) {
    app.set_video_black(look.black);
    app.set_ambient(look.ambient);
    app.set_ambient_intensity(i32::from(look.ambient_intensity));
}
