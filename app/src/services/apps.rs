//! The apps both panels' Audio lists offer (recording FR-017, FR-020; direct link FR-009): the app
//! watcher while the Record or the Stream panel is open, what it last reported, a closed app's icon
//! looked up once per run, each known app's image, and the executable dialog (one at a time). Lent
//! to the executors through [`crate::features::Shared`]; `App` uses it for the Stream panel until the
//! live moves (code structure T038).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use platform::apps::{App as RunningApp, AppWatcher};
use platform::capture::Rgba;
use winit::window::Window;

use crate::panels::Panel;
use crate::panels::audio::{self, AppChoice, KnownApp};

/// An app's icon in its source row and in the sheets, in logical pixels (audio-sheets.slint
/// `SourceIcon`, record-panel.slint `AudioRow.icon`).
const ICON: f32 = 24.0;

/// The apps for the Audio lists.
#[derive(Default)]
pub struct Apps {
    watcher: Option<AppWatcher>,
    running: Vec<RunningApp>,
    /// A closed app's icon by key, looked up once per run (`platform::apps::app_icon`).
    closed_icons: HashMap<String, Option<Rgba>>,
    /// Each known app's icon: the pixels it was made from and its image.
    icons: HashMap<String, (Rgba, slint::Image)>,
    /// The window's scale factor the icons were made for.
    scale: f32,
    /// The known apps each panel last listed (Record, Stream): an icon is kept while either knows
    /// its app.
    known: [Vec<KnownApp>; 2],
    /// An icon changed since the panel last showed its rows (Record, Stream): its rows show again.
    stale: [bool; 2],
    /// The executable dialog is open (one at a time).
    browsing: bool,
}

impl std::fmt::Debug for Apps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Apps")
            .field("watching", &self.watcher.is_some())
            .field("running", &self.running.len())
            .field("icons", &self.icons.len())
            .field("browsing", &self.browsing)
            .finish()
    }
}

fn slot(panel: Panel) -> usize {
    match panel {
        Panel::Record => 0,
        Panel::Stream => 1,
    }
}

impl Apps {
    /// Whether the watcher runs.
    pub fn watching(&self) -> bool {
        self.watcher.is_some()
    }

    /// Starts the watcher; `on_list` gets each list it reports.
    pub fn watch(&mut self, on_list: impl Fn(Vec<RunningApp>) + Send + Sync + 'static) {
        if self.watcher.is_none() {
            self.watcher = Some(AppWatcher::start(on_list));
        }
    }

    /// Stops the watcher and forgets what it reported.
    pub fn stop(&mut self) {
        self.watcher = None;
        self.running.clear();
    }

    /// The watcher's list, kept while it runs.
    pub fn seen(&mut self, running: Vec<RunningApp>) {
        self.running = running;
    }

    /// The name the watcher gives a running app, none when it does not list it.
    pub fn running_name(&self, key: &str) -> Option<String> {
        self.running
            .iter()
            .find(|app| app.key == key)
            .map(|app| app.name.clone())
    }

    /// The known apps (running, saved, excluded, with their own source) of list `r`, a closed one's
    /// icon looked up once; kept as `panel`'s, with the icons of both panels' apps made at the
    /// window's `scale`. When an icon changed, both panels' rows show again ([`Self::take_stale`]).
    pub fn known(&mut self, panel: Panel, r: &settings::Recording, scale: f32) -> Vec<KnownApp> {
        let closed_icons = &mut self.closed_icons;
        let known = audio::known_apps(&self.running, r, |key| {
            closed_icons
                .entry(key.to_string())
                .or_insert_with(|| platform::apps::app_icon(key))
                .clone()
        });
        self.known[slot(panel)] = known.clone();
        if self.keep_icons(scale) {
            self.stale = [true, true];
        }
        known
    }

    /// Whether an icon changed since `panel` last showed its rows; reading it clears it.
    pub fn take_stale(&mut self, panel: Panel) -> bool {
        std::mem::take(&mut self.stale[slot(panel)])
    }

    /// Makes the icons of apps new or changed, drops those neither panel knows; true when any
    /// changed.
    fn keep_icons(&mut self, scale: f32) -> bool {
        let Apps {
            icons,
            scale: made_for,
            known,
            ..
        } = self;
        let mut changed = false;
        if *made_for != scale {
            changed = !icons.is_empty();
            icons.clear();
            *made_for = scale;
        }
        let before = icons.len();
        let both = || known.iter().flatten();
        icons.retain(|key, (rgba, _)| both().any(|app| &app.key == key && app.icon.as_ref() == Some(&*rgba)));
        changed |= icons.len() != before;
        let pixels = (ICON * scale).round() as u32;
        for app in both() {
            let Some(icon) = &app.icon else { continue };
            if icons.contains_key(&app.key) {
                continue;
            }
            let image = crate::features::source_tabs::ui::image(&crate::panels::cards::shrink_icon(icon, pixels));
            icons.insert(app.key.clone(), (icon.clone(), image));
            changed = true;
        }
        changed
    }

    /// An app's image, none when it has no icon (its letter tile shows).
    pub fn image(&self, key: &str) -> slint::Image {
        self.icons.get(key).map(|(_, image)| image.clone()).unwrap_or_default()
    }

    /// Opens the system's dialog for an executable (FR-017); `answer` gets the file picked, None
    /// when cancelled. One at a time: nothing opens while one is open.
    pub fn browse(&mut self, window: Option<&Arc<Window>>, answer: impl FnOnce(Option<PathBuf>) + Send + 'static) {
        if self.browsing {
            return;
        }
        let Some(window) = window else {
            return;
        };
        self.browsing = platform::pick_executable(window, answer);
    }

    /// The executable dialog answered.
    pub fn dialog_closed(&mut self) {
        self.browsing = false;
    }
}

/// The app a typed or picked executable names: [`audio::typed_app`], named by the executable's
/// description when the text is the path of a file that has one (Windows).
pub fn typed_app(text: &str) -> Option<AppChoice> {
    let mut app = audio::typed_app(text)?;
    let path = std::path::Path::new(text.trim().trim_matches('"').trim());
    if path.is_file()
        && let Some(name) = platform::executable_name(path)
    {
        app.name = name;
    }
    Some(app)
}
