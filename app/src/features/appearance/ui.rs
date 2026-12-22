//! Theme and language: what the interface shows of them.

use settings::Settings;
use slint::{ComponentHandle, Global};

use super::logic::{Event, i18n, theme};
use crate::core::Proxy;
use crate::ui::{AppWindow, MenuItem, Prefs, Texts, Theme};

/// Whether the dark theme shows now.
pub fn dark(app: &AppWindow) -> bool {
    app.global::<Theme>().get_dark()
}

/// Shows the dark or the light theme; the logo, shadows and backdrop follow `Theme.dark`.
pub fn set_dark(app: &AppWindow, dark: bool) {
    app.global::<Theme>().set_dark(dark);
}

/// The app's name in the language shown, for the window title.
pub fn app_name(app: &AppWindow) -> slint::SharedString {
    Texts::get(app).get_app_name()
}

/// The settings panel's Language list: Automatic in the language shown, then every language in
/// its own name.
pub fn show_languages(app: &AppWindow) {
    let automatic = Texts::get(app).get_automatic();
    let items: Vec<MenuItem> = std::iter::once(automatic)
        .chain(i18n::LANGUAGES.iter().map(|l| l.native_name.into()))
        .map(|text| MenuItem {
            text,
            ..Default::default()
        })
        .collect();
    app.global::<Prefs>()
        .set_languages(slint::ModelRc::new(slint::VecModel::from(items)));
}

/// Shows the saved theme and language in the settings panel and binds their selects.
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let prefs = app.global::<Prefs>();
    show_languages(app);
    prefs.set_language(i18n::choice_index(&settings.general.language));
    prefs.set_theme(theme::choice_index(settings.general.theme));
    let on = proxy.clone();
    prefs.on_language_changed(move |index| {
        if let Some(choice) = i18n::choice(index) {
            let _ = on.send_event(Event::LanguagePicked(choice));
        }
    });
    let on = proxy.clone();
    prefs.on_theme_changed(move |index| {
        if let Some(setting) = theme::choice(index) {
            let _ = on.send_event(Event::ThemePicked(setting));
        }
    });
}
