//! Theme and language: what the interface shows of them.

use slint::{ComponentHandle, Global};

use super::logic::i18n;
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
