//! The apps that play sound or are open, for System's exclusions and an app's own track
//! (recording research R10, R11, R13, contracts/platform.md "Apps"). CapturaX itself is never
//! listed.

use crate::capture::Rgba;
use crate::os;

/// What an app is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AppState {
    /// It has an audio session that is playing.
    Playing,
    /// It has a silent audio session or, on Windows, a window.
    Open,
}

/// An app running now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The executable's name, lowercase, without `.exe` (`chrome`, `discord`; research R13).
    pub key: String,
    /// The name shown ("Google Chrome").
    pub name: String,
    /// The executable's icon at 64 × 64, when it has one.
    pub icon: Option<Rgba>,
    pub state: AppState,
}

/// The running watcher; its thread stops when this is dropped, without being waited for.
pub struct AppWatcher {
    _os: os::apps::Watcher,
}

impl AppWatcher {
    /// Reports the full list on start and on every change (at most every 500 ms), ordered by key.
    /// A watcher that cannot start reports nothing (the reason goes to the log).
    pub fn start(on_apps: impl Fn(Vec<App>) + Send + Sync + 'static) -> AppWatcher {
        AppWatcher {
            _os: os::apps::Watcher::start(Box::new(on_apps)),
        }
    }
}

/// The icon of an app known by key only (a Closed app), when it can be found.
pub fn app_icon(key: &str) -> Option<Rgba> {
    os::apps::app_icon(key)
}

/// The callback the platform's watcher calls.
pub(crate) type OnApps = Box<dyn Fn(Vec<App>) + Send + Sync>;
