//! Theme and language: the executor. Reads the system's theme and locale, selects the catalog and
//! sets Slint's theme, and times a switch (FR-024 stages, SC-005).

use std::time::Instant;

use super::logic::i18n;
use super::logic::theme::SystemTheme;
use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;
use crate::present_log::{self, Stage};

impl From<platform::theme::Theme> for SystemTheme {
    fn from(theme: platform::theme::Theme) -> Self {
        match theme {
            platform::theme::Theme::Dark => Self::Dark,
            platform::theme::Theme::Light => Self::Light,
        }
    }
}

/// The system's locale as a BCP 47 tag (`pt-BR`), if the system reports one.
pub fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

/// A language switch between its catalog and the end of its shown texts.
#[derive(Debug)]
struct Switch {
    language: &'static str,
    started: Instant,
    /// When the catalog was selected; `None` when the stages are not timed.
    catalog_end: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct Io {
    switch: Option<Switch>,
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::SetDark(dark) => {
                let started = Instant::now();
                ui::set_dark(&shared.ui.app, dark);
                // A change after the start is logged as `theme switch` when its first UI image goes
                // to the video thread (SC-005).
                if shared.window.is_some() {
                    let name = if dark { "dark" } else { "light" };
                    shared.ui.time_switch(format!("theme switch {name}"), started);
                }
                shared.request_redraw();
            }
            Command::SelectLanguage(choice) => {
                let started = Instant::now();
                let language = i18n::resolve(choice, system_locale().as_deref());
                crate::ui::select_language(language);
                let stages = shared.stats || present_log::enabled();
                if stages {
                    let ms = started.elapsed().as_secs_f64() * 1e3;
                    present_log::stage(Stage::Catalog, ms, shared.stats);
                }
                self.switch = Some(Switch {
                    language,
                    started,
                    catalog_end: stages.then(Instant::now),
                });
                if let Some(window) = shared.window {
                    window.set_title(&ui::app_name(&shared.ui.app));
                }
                ui::show_languages(&shared.ui.app);
            }
            Command::LanguageShown => {
                let Some(switch) = self.switch.take() else {
                    return Vec::new();
                };
                if let Some(catalog_end) = switch.catalog_end {
                    let ms = catalog_end.elapsed().as_secs_f64() * 1e3;
                    present_log::stage(Stage::Property, ms, shared.stats);
                    shared.ui.time_language_stages();
                }
                shared
                    .ui
                    .time_switch(format!("language switch {}", switch.language), switch.started);
                shared.request_redraw();
            }
        }
        Vec::new()
    }
}
