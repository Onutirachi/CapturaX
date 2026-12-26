//! Theme and language (spec FR-016, FR-017, FR-022 to FR-024; code structure data-model.md
//! "Feature"): which theme to show from the setting and the system's theme, and the language
//! pick. The executor selects the catalog and sets Slint's theme; the other features hear the new
//! language through [`Note::LanguageChanged`].

pub mod i18n;
pub mod theme;

use settings::{Settings, ThemeSetting};

use crate::core::{Apply, Ctx, Logic, Note, Out};
use theme::SystemTheme;

/// Theme and language.
#[derive(Debug)]
pub struct Appearance {
    /// The system's theme, once read.
    system: Option<SystemTheme>,
    /// Whether the dark theme shows (Slint's `Theme.dark`).
    dark: bool,
}

impl Appearance {
    /// `dark` is the theme Slint shows when the app starts.
    pub fn new(dark: bool) -> Self {
        Self { system: None, dark }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The settings panel's Theme pick.
    ThemePicked(ThemeSetting),
    /// The system's theme: read when the window opens, then each change it reports.
    SystemTheme(Option<SystemTheme>),
    /// The settings panel's Language pick: `auto` or a code of [`i18n::LANGUAGES`].
    LanguagePicked(&'static str),
    /// Every feature showed the new language (the routing table sends it after the others).
    LanguageShown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Shows the dark or the light theme; a change after the window opened is timed to its first
    /// UI image (SC-005).
    SetDark(bool),
    /// Selects the catalog the pick gives with the system's locale, within this main loop turn
    /// (FR-022), and shows the texts the executor owns (window title, Language list).
    SelectLanguage(&'static str),
    /// The switch is shown everywhere: ends its stage timing and times it to its first UI image
    /// (FR-024).
    LanguageShown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Theme(ThemeSetting),
    /// `auto` or a code.
    Language(&'static str),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::Theme(theme) => settings.general.theme = *theme,
            Self::Language(choice) => settings.general.language = i18n::to_setting(choice),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

impl Appearance {
    /// Shows the theme `setting` gives with the system's theme, when it is not already shown.
    fn show_theme(&mut self, setting: ThemeSetting) -> Outs {
        let dark = theme::resolve(setting, self.system);
        if dark == self.dark {
            return Vec::new();
        }
        self.dark = dark;
        vec![Out::Do(Command::SetDark(dark))]
    }
}

impl Logic for Appearance {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::ThemePicked(setting) => {
                let mut outs = vec![Out::Save(Edit::Theme(setting))];
                outs.extend(self.show_theme(setting));
                outs
            }
            Event::SystemTheme(system) => {
                log::info!("system theme {system:?}");
                self.system = system;
                self.show_theme(ctx.settings.general.theme)
            }
            Event::LanguagePicked(choice) => vec![
                Out::Save(Edit::Language(choice)),
                Out::Do(Command::SelectLanguage(choice)),
                Out::Tell(Note::LanguageChanged),
            ],
            Event::LanguageShown => vec![Out::Do(Command::LanguageShown)],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Instant, SystemTime};

    use settings::LanguageSetting;

    use super::*;
    use crate::core::{Facts, Os};

    fn handle(appearance: &mut Appearance, event: Event, settings: &Settings) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings,
            facts: &facts,
            os: Os::Windows,
        };
        appearance.handle(event, &ctx)
    }

    #[test]
    fn a_theme_pick_is_saved_and_shown_when_it_changes_the_theme() {
        let settings = Settings::default();
        let mut appearance = Appearance::new(true);
        assert_eq!(
            handle(&mut appearance, Event::ThemePicked(ThemeSetting::Light), &settings),
            [
                Out::Save(Edit::Theme(ThemeSetting::Light)),
                Out::Do(Command::SetDark(false))
            ]
        );
        // Dark again: shown; the same theme again: only saved.
        assert_eq!(
            handle(&mut appearance, Event::ThemePicked(ThemeSetting::Dark), &settings),
            [
                Out::Save(Edit::Theme(ThemeSetting::Dark)),
                Out::Do(Command::SetDark(true))
            ]
        );
        assert_eq!(
            handle(&mut appearance, Event::ThemePicked(ThemeSetting::Auto), &settings),
            [Out::Save(Edit::Theme(ThemeSetting::Auto))]
        );
    }

    #[test]
    fn automatic_follows_the_system_theme() {
        let mut settings = Settings::default();
        settings.general.theme = ThemeSetting::Auto;
        let mut appearance = Appearance::new(true);
        // The window opens on a dark system: Slint already shows dark.
        assert!(handle(&mut appearance, Event::SystemTheme(Some(SystemTheme::Dark)), &settings).is_empty());
        assert_eq!(
            handle(&mut appearance, Event::SystemTheme(Some(SystemTheme::Light)), &settings),
            [Out::Do(Command::SetDark(false))]
        );
        // An unknown system theme gives dark.
        assert_eq!(
            handle(&mut appearance, Event::SystemTheme(None), &settings),
            [Out::Do(Command::SetDark(true))]
        );
        // A set theme wins over the system's.
        settings.general.theme = ThemeSetting::Dark;
        assert!(handle(&mut appearance, Event::SystemTheme(Some(SystemTheme::Light)), &settings).is_empty());
        // The system's theme is kept for a later pick of Automatic.
        assert_eq!(
            handle(&mut appearance, Event::ThemePicked(ThemeSetting::Auto), &settings),
            [
                Out::Save(Edit::Theme(ThemeSetting::Auto)),
                Out::Do(Command::SetDark(false))
            ]
        );
    }

    #[test]
    fn a_language_pick_is_saved_selected_then_told() {
        let settings = Settings::default();
        let mut appearance = Appearance::new(true);
        assert_eq!(
            handle(&mut appearance, Event::LanguagePicked("pt-BR"), &settings),
            [
                Out::Save(Edit::Language("pt-BR")),
                Out::Do(Command::SelectLanguage("pt-BR")),
                Out::Tell(Note::LanguageChanged)
            ]
        );
        assert_eq!(
            handle(&mut appearance, Event::LanguageShown, &settings),
            [Out::Do(Command::LanguageShown)]
        );
    }

    #[test]
    fn the_edits_write_the_settings() {
        let mut settings = Settings::default();
        Edit::Theme(ThemeSetting::Light).apply(&mut settings);
        assert_eq!(settings.general.theme, ThemeSetting::Light);
        Edit::Language("pt-BR").apply(&mut settings);
        assert_eq!(settings.general.language, LanguageSetting::Code("pt-BR".into()));
        Edit::Language("auto").apply(&mut settings);
        assert_eq!(settings.general.language, LanguageSetting::Auto);
    }
}
