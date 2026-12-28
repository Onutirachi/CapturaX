//! The settings panel: the executor. The system's autostart entry, the folder dialog, the file
//! manager.

use std::path::PathBuf;

use platform::autostart;
use slint::ComponentHandle;

use super::logic::{Command, Event, Folder};
use super::ui;
use crate::core::Proxy;
use crate::features::Shared;
use crate::ui::{Category, Prefs};

/// The folder a setting names: the path, or the system's default for it.
pub fn path(folder: Folder, setting: &str) -> PathBuf {
    match folder {
        Folder::Screenshots => crate::features::screenshot::io::folder(setting),
        Folder::Recordings => crate::features::recording::io::folder(setting),
    }
}

#[derive(Debug, Default)]
pub struct Io;

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let prefs = shared.ui.app.global::<Prefs>();
        match command {
            Command::ReadStartWithSystem => prefs.set_start_with_system(autostart::state()),
            Command::SetStartWithSystem(on) => {
                let set = autostart::executable().and_then(|exe| autostart::set(on, &exe));
                if let Err(err) = set {
                    log::warn!("start with the system: {err}");
                }
                prefs.set_start_with_system(autostart::state());
            }
            Command::ShowNotificationPosition(position) => ui::show_notification_position(&shared.ui.app, position),
            Command::Present(presentation) => shared.inbox.set_presentation(presentation),
            Command::PickFolder { folder, current } => {
                prefs.set_folder_picker_missing(false);
                let Some(window) = shared.window else {
                    return vec![Event::FolderPicked(folder, platform::FolderAnswer::Cancelled)];
                };
                let proxy: Proxy = shared.proxy.clone();
                platform::pick_folder(window, &path(folder, &current), move |picked| {
                    let _ = proxy.send_event(Event::FolderPicked(folder, picked));
                });
            }
            Command::ShowPickerMissing(folder) => {
                prefs.set_folder_picker_row(folder.row());
                prefs.set_folder_picker_missing(true);
                shared.request_redraw();
            }
            Command::OpenFolder { folder, current } => {
                let current = path(folder, &current);
                let made = match folder {
                    Folder::Screenshots => {
                        crate::features::screenshot::io::make_folder(&current).map_err(|e| format!("{e:?}"))
                    }
                    Folder::Recordings => std::fs::create_dir_all(&current).map_err(|e| e.to_string()),
                };
                if let Err(err) = made {
                    log::warn!("{} folder {}: {err}", folder.name(), current.display());
                }
                platform::open_folder(&current);
            }
            Command::OpenFolders(folder) => {
                prefs.set_settings_category(Category::Folders);
                prefs.set_folder_flag(folder.row());
                shared.ui.app.set_settings_open(true);
                shared.request_redraw();
            }
            Command::ShowFolders(folders) => {
                ui::show_folders(&shared.ui.app, &folders);
                shared.request_redraw();
            }
        }
        Vec::new()
    }
}
