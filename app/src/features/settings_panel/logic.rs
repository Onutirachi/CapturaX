//! The settings panel's own settings (app shell FR-012a, FR-014b, FR-032; screenshot FR-020;
//! recording FR-033; device preview FR-022): Start in fullscreen, Start with the system, the
//! notices' corner, Presentation, and the Folders category. The other rows are bound by the features they belong to.

use platform::FolderAnswer;
use settings::{NotificationPosition, Presentation, Settings};

use crate::core::{Apply, Ctx, Logic, Out};

/// A folder of the Folders category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// `[screenshot] folder` (screenshot FR-020).
    Screenshots,
    /// `[recording] folder` (recording FR-033).
    Recordings,
}

impl Folder {
    /// The setting's value.
    pub fn setting(self, s: &Settings) -> &str {
        match self {
            Folder::Screenshots => &s.screenshot.folder,
            Folder::Recordings => &s.recording.folder,
        }
    }

    /// The setting itself, to change it.
    fn setting_mut(self, s: &mut Settings) -> &mut String {
        match self {
            Folder::Screenshots => &mut s.screenshot.folder,
            Folder::Recordings => &mut s.recording.folder,
        }
    }

    /// Its row in the settings panel (`Prefs.folder-picker-row`).
    pub fn row(self) -> i32 {
        match self {
            Folder::Screenshots => 0,
            Folder::Recordings => 1,
        }
    }

    /// Its name in the log.
    pub fn name(self) -> &'static str {
        match self {
            Folder::Screenshots => "screenshot",
            Folder::Recordings => "recording",
        }
    }
}

/// The two folder settings as the Folders category shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    pub screenshots: String,
    pub recordings: String,
}

impl Folders {
    fn of(settings: &Settings) -> Self {
        Self {
            screenshots: settings.screenshot.folder.clone(),
            recordings: settings.recording.folder.clone(),
        }
    }

    /// With `folder` set to `setting`.
    fn with(mut self, folder: Folder, setting: &str) -> Self {
        match folder {
            Folder::Screenshots => self.screenshots = setting.to_string(),
            Folder::Recordings => self.recordings = setting.to_string(),
        }
        self
    }
}

/// The folder dialog's state.
#[derive(Debug, Default)]
pub struct SettingsPanel {
    /// The system's folder dialog is open: another **Change** waits for it.
    picking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The panel opened: Start with the system is read again, the user may change it in the
    /// system's own tools (FR-014b).
    Opened,
    StartFullscreenPicked(bool),
    StartWithSystemPicked(bool),
    NotificationPositionPicked(NotificationPosition),
    /// The Preview category's Presentation (F58).
    PresentationPicked(Presentation),
    /// A folder row's **Change**: the system's folder dialog.
    FolderChange(Folder),
    /// The folder dialog's answer.
    FolderPicked(Folder, FolderAnswer),
    /// **Open**: the file manager on the folder.
    FolderOpen(Folder),
    /// **Reset**: the default folder again.
    FolderReset(Folder),
    /// An event notice's **Settings**: the panel on Folders with the folder's row lit until the
    /// pointer passes over it (screenshot FR-008, recording FR-035b), also when already open.
    FoldersAsked(Folder),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Reads the system's autostart entry into the switch.
    ReadStartWithSystem,
    /// Adds or removes the system's autostart entry, which holds it, not the settings file
    /// (FR-014b), then reads it back.
    SetStartWithSystem(bool),
    /// Places the in-app notices in their corner, at once for one on screen (FR-032).
    ShowNotificationPosition(NotificationPosition),
    /// The video thread presents this way from its next frame, without reopening the device
    /// (FR-022).
    Present(Presentation),
    /// The system's folder dialog on the folder `current` names.
    PickFolder {
        folder: Folder,
        current: String,
    },
    /// The folder's row says that the desktop has no folder dialog.
    ShowPickerMissing(Folder),
    /// The file manager on the folder `current` names, made first as the first screenshot or
    /// recording would (screenshot FR-021).
    OpenFolder {
        folder: Folder,
        current: String,
    },
    ShowFolders(Folders),
    /// The panel open on Folders with the folder's row lit.
    OpenFolders(Folder),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    StartFullscreen(bool),
    NotificationPosition(NotificationPosition),
    Presentation(Presentation),
    Folder(Folder, String),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::StartFullscreen(on) => settings.general.start_fullscreen = *on,
            Self::NotificationPosition(position) => settings.general.notification_position = *position,
            Self::Presentation(presentation) => settings.preview.presentation = *presentation,
            Self::Folder(folder, setting) => *folder.setting_mut(settings) = setting.clone(),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

/// Saves `setting` for `folder` and shows the rows with it.
fn save_folder(folder: Folder, setting: &str, ctx: &Ctx) -> Outs {
    vec![
        Out::Save(Edit::Folder(folder, setting.to_string())),
        Out::Do(Command::ShowFolders(Folders::of(ctx.settings).with(folder, setting))),
    ]
}

impl Logic for SettingsPanel {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        match event {
            Event::Opened => vec![Out::Do(Command::ReadStartWithSystem)],
            Event::StartFullscreenPicked(on) => vec![Out::Save(Edit::StartFullscreen(on))],
            Event::StartWithSystemPicked(on) => vec![Out::Do(Command::SetStartWithSystem(on))],
            Event::NotificationPositionPicked(position) => vec![
                Out::Save(Edit::NotificationPosition(position)),
                Out::Do(Command::ShowNotificationPosition(position)),
            ],
            // Applies at once, without reopening the device (FR-022).
            Event::PresentationPicked(presentation) => vec![
                Out::Save(Edit::Presentation(presentation)),
                Out::Do(Command::Present(presentation)),
            ],
            Event::FolderChange(folder) => {
                if self.picking {
                    return Vec::new();
                }
                self.picking = true;
                vec![
                    Out::Do(Command::PickFolder {
                        folder,
                        current: folder.setting(ctx.settings).to_string(),
                    }),
                    Out::Do(Command::ShowFolders(Folders::of(ctx.settings))),
                ]
            }
            Event::FolderPicked(folder, picked) => {
                self.picking = false;
                let path = match picked {
                    FolderAnswer::Folder(path) => path,
                    FolderAnswer::Cancelled => return Vec::new(),
                    FolderAnswer::NoPicker => return vec![Out::Do(Command::ShowPickerMissing(folder))],
                };
                let name = folder.name();
                let Some(text) = path.is_absolute().then(|| path.to_str()).flatten() else {
                    log::warn!(
                        "{name} folder {} cannot be kept (not absolute or not UTF-8)",
                        path.display()
                    );
                    return Vec::new();
                };
                let text = crate::features::screenshot::logic::picked_folder(text);
                log::info!("{name} folder: {text}");
                save_folder(folder, text, ctx)
            }
            Event::FolderOpen(folder) => vec![
                Out::Do(Command::OpenFolder {
                    folder,
                    current: folder.setting(ctx.settings).to_string(),
                }),
                Out::Do(Command::ShowFolders(Folders::of(ctx.settings))),
            ],
            Event::FoldersAsked(folder) => vec![Out::Do(Command::OpenFolders(folder))],
            Event::FolderReset(folder) => {
                log::info!("{} folder: default", folder.name());
                save_folder(folder, settings::DEFAULT_FOLDER, ctx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Instant, SystemTime};

    use super::*;
    use crate::core::{Facts, Os};

    fn handle(panel: &mut SettingsPanel, event: Event, settings: &Settings) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: SystemTime::now(),
            settings,
            facts: &facts,
            os: Os::Windows,
        };
        panel.handle(event, &ctx)
    }

    fn settings() -> Settings {
        let mut settings = Settings::default();
        settings.screenshot.folder = "D:/Shots".into();
        settings.recording.folder = settings::DEFAULT_FOLDER.into();
        settings
    }

    fn folders(screenshots: &str, recordings: &str) -> Folders {
        Folders {
            screenshots: screenshots.into(),
            recordings: recordings.into(),
        }
    }

    #[test]
    fn the_general_switches_are_saved_or_set_in_the_system() {
        let settings = settings();
        let mut panel = SettingsPanel::default();
        assert_eq!(
            handle(&mut panel, Event::StartFullscreenPicked(true), &settings),
            [Out::Save(Edit::StartFullscreen(true))]
        );
        assert_eq!(
            handle(&mut panel, Event::StartWithSystemPicked(false), &settings),
            [Out::Do(Command::SetStartWithSystem(false))]
        );
        assert_eq!(
            handle(&mut panel, Event::Opened, &settings),
            [Out::Do(Command::ReadStartWithSystem)]
        );
        assert_eq!(
            handle(
                &mut panel,
                Event::NotificationPositionPicked(NotificationPosition::TopRight),
                &settings
            ),
            [
                Out::Save(Edit::NotificationPosition(NotificationPosition::TopRight)),
                Out::Do(Command::ShowNotificationPosition(NotificationPosition::TopRight))
            ]
        );
        // Presentation applies at once, without reopening the device.
        assert_eq!(
            handle(
                &mut panel,
                Event::PresentationPicked(Presentation::FollowMonitor),
                &settings
            ),
            [
                Out::Save(Edit::Presentation(Presentation::FollowMonitor)),
                Out::Do(Command::Present(Presentation::FollowMonitor))
            ]
        );
    }

    #[test]
    fn one_folder_dialog_at_a_time() {
        let settings = settings();
        let mut panel = SettingsPanel::default();
        let pick = [
            Out::Do(Command::PickFolder {
                folder: Folder::Screenshots,
                current: "D:/Shots".into(),
            }),
            Out::Do(Command::ShowFolders(folders("D:/Shots", settings::DEFAULT_FOLDER))),
        ];
        assert_eq!(
            handle(&mut panel, Event::FolderChange(Folder::Screenshots), &settings),
            pick
        );
        assert!(handle(&mut panel, Event::FolderChange(Folder::Recordings), &settings).is_empty());
        // Cancelled: another Change opens it again.
        let cancelled = Event::FolderPicked(Folder::Screenshots, FolderAnswer::Cancelled);
        assert!(handle(&mut panel, cancelled, &settings).is_empty());
        assert_eq!(
            handle(&mut panel, Event::FolderChange(Folder::Screenshots), &settings),
            pick
        );
        // The desktop has none: its row says so, and another Change tries again.
        assert_eq!(
            handle(
                &mut panel,
                Event::FolderPicked(Folder::Screenshots, FolderAnswer::NoPicker),
                &settings
            ),
            [Out::Do(Command::ShowPickerMissing(Folder::Screenshots))]
        );
        assert_eq!(
            handle(&mut panel, Event::FolderChange(Folder::Screenshots), &settings),
            pick
        );
    }

    #[test]
    fn a_picked_folder_is_kept_when_absolute() {
        let settings = settings();
        let mut panel = SettingsPanel::default();
        // An absolute folder on this system, with its trailing separator as dialogs may give it.
        let folder = std::env::temp_dir().join("Videos");
        let kept = folder.display().to_string();
        let picked = format!("{kept}{}", std::path::MAIN_SEPARATOR);
        assert_eq!(
            handle(
                &mut panel,
                Event::FolderPicked(Folder::Recordings, FolderAnswer::Folder(PathBuf::from(&picked))),
                &settings
            ),
            [
                Out::Save(Edit::Folder(Folder::Recordings, kept.clone())),
                Out::Do(Command::ShowFolders(folders("D:/Shots", &kept)))
            ]
        );
        assert!(
            handle(
                &mut panel,
                Event::FolderPicked(Folder::Recordings, FolderAnswer::Folder(PathBuf::from("Videos"))),
                &settings
            )
            .is_empty()
        );
    }

    #[test]
    fn open_and_reset_act_on_their_folder() {
        let settings = settings();
        let mut panel = SettingsPanel::default();
        assert_eq!(
            handle(&mut panel, Event::FolderOpen(Folder::Screenshots), &settings),
            [
                Out::Do(Command::OpenFolder {
                    folder: Folder::Screenshots,
                    current: "D:/Shots".into()
                }),
                Out::Do(Command::ShowFolders(folders("D:/Shots", settings::DEFAULT_FOLDER)))
            ]
        );
        assert_eq!(
            handle(&mut panel, Event::FolderReset(Folder::Screenshots), &settings),
            [
                Out::Save(Edit::Folder(Folder::Screenshots, settings::DEFAULT_FOLDER.into())),
                Out::Do(Command::ShowFolders(folders(
                    settings::DEFAULT_FOLDER,
                    settings::DEFAULT_FOLDER
                )))
            ]
        );
    }

    #[test]
    fn a_notice_opens_the_folders_on_its_row() {
        let mut panel = SettingsPanel::default();
        assert_eq!(
            handle(&mut panel, Event::FoldersAsked(Folder::Recordings), &settings()),
            [Out::Do(Command::OpenFolders(Folder::Recordings))]
        );
    }

    #[test]
    fn the_edits_write_the_settings() {
        let mut settings = settings();
        Edit::StartFullscreen(true).apply(&mut settings);
        assert!(settings.general.start_fullscreen);
        Edit::NotificationPosition(NotificationPosition::TopLeft).apply(&mut settings);
        assert_eq!(settings.general.notification_position, NotificationPosition::TopLeft);
        Edit::Presentation(Presentation::FollowMonitor).apply(&mut settings);
        assert_eq!(settings.preview.presentation, Presentation::FollowMonitor);
        Edit::Folder(Folder::Recordings, "E:/Rec".into()).apply(&mut settings);
        assert_eq!(Folder::Recordings.setting(&settings), "E:/Rec");
        assert_eq!(Folder::Screenshots.setting(&settings), "D:/Shots");
    }
}
