//! The apps on Linux: PipeWire's stream nodes (recording research R11, R13). Until T047 the list
//! is empty.

use crate::apps::OnApps;
use crate::capture::Rgba;

pub struct Watcher;

impl Watcher {
    pub fn start(on_apps: OnApps) -> Self {
        on_apps(Vec::new());
        Watcher
    }
}

pub fn app_icon(_key: &str) -> Option<Rgba> {
    None
}

/// Linux executables carry no display name: the caller names the app by its key.
pub fn executable_name(_path: &std::path::Path) -> Option<String> {
    None
}
