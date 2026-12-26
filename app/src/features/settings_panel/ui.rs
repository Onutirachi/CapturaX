//! The settings panel's own rows: shown from the settings, their callbacks sent as events.

use settings::{NotificationPosition, Presentation, Settings};
use slint::ComponentHandle;

use super::io::path;
use super::logic::{Event, Folder, Folders};
use crate::core::Proxy;
use crate::features::screenshot::logic::short_folder;
use crate::ui::{AppWindow, Prefs};

/// Shows the saved values in the panel's own rows and binds their callbacks (FR-025, FR-029).
pub fn bind(app: &AppWindow, proxy: &Proxy, settings: &Settings) {
    let prefs = app.global::<Prefs>();
    let general = &settings.general;
    prefs.set_start_fullscreen(general.start_fullscreen);
    prefs.set_notification_position(position_index(general.notification_position));
    show_notification_position(app, general.notification_position);
    // Preview (F58): the segments' order is the enums' order.
    prefs.set_presentation(match settings.preview.presentation {
        Presentation::LowestLatency => 0,
        Presentation::FollowMonitor => 1,
    });
    prefs.set_version(env!("CARGO_PKG_VERSION").into());
    show_folders(
        app,
        &Folders {
            screenshots: settings.screenshot.folder.clone(),
            recordings: settings.recording.folder.clone(),
        },
    );
    let send = |event: Event| {
        let proxy = proxy.clone();
        move || {
            let _ = proxy.send_event(event.clone());
        }
    };
    prefs.on_opened(send(Event::Opened));
    prefs.on_screenshot_folder_change(send(Event::FolderChange(Folder::Screenshots)));
    prefs.on_screenshot_folder_open(send(Event::FolderOpen(Folder::Screenshots)));
    prefs.on_screenshot_folder_reset(send(Event::FolderReset(Folder::Screenshots)));
    prefs.on_recording_folder_change(send(Event::FolderChange(Folder::Recordings)));
    prefs.on_recording_folder_open(send(Event::FolderOpen(Folder::Recordings)));
    prefs.on_recording_folder_reset(send(Event::FolderReset(Folder::Recordings)));
    let on = proxy.clone();
    prefs.on_start_fullscreen_changed(move |v| {
        let _ = on.send_event(Event::StartFullscreenPicked(v));
    });
    let on = proxy.clone();
    prefs.on_start_with_system_changed(move |v| {
        let _ = on.send_event(Event::StartWithSystemPicked(v));
    });
    let on = proxy.clone();
    prefs.on_notification_position_changed(move |index| {
        let _ = on.send_event(Event::NotificationPositionPicked(position_choice(index)));
    });
    let on = proxy.clone();
    prefs.on_presentation_changed(move |index| {
        let presentation = if index == 1 {
            Presentation::FollowMonitor
        } else {
            Presentation::LowestLatency
        };
        let _ = on.send_event(Event::PresentationPicked(presentation));
    });
}

/// The Folders category's rows: `[screenshot] folder` (screenshot FR-020) and `[recording]
/// folder` (recording FR-033).
pub fn show_folders(app: &AppWindow, folders: &Folders) {
    let prefs = app.global::<Prefs>();
    let folder = path(Folder::Screenshots, &folders.screenshots);
    prefs.set_screenshot_folder(short_folder(&folder).into());
    prefs.set_screenshot_folder_path(folder.display().to_string().into());
    prefs.set_screenshot_default_folder(short_folder(&path(Folder::Screenshots, settings::DEFAULT_FOLDER)).into());
    prefs.set_screenshot_folder_is_default(folders.screenshots == settings::DEFAULT_FOLDER);
    let folder = path(Folder::Recordings, &folders.recordings);
    prefs.set_recording_folder(short_folder(&folder).into());
    prefs.set_recording_folder_path(folder.display().to_string().into());
    prefs.set_recording_default_folder(short_folder(&path(Folder::Recordings, settings::DEFAULT_FOLDER)).into());
    prefs.set_recording_folder_is_default(folders.recordings == settings::DEFAULT_FOLDER);
}

/// Places the in-app notices in their corner, at once for one on screen (FR-032).
pub fn show_notification_position(app: &AppWindow, position: NotificationPosition) {
    app.set_notification_position(position.as_str().into());
}

/// The notification position's cell in the settings panel's grid (FR-032): top left, top right,
/// bottom left, bottom right.
fn position_index(position: NotificationPosition) -> i32 {
    use NotificationPosition as P;
    match position {
        P::TopLeft => 0,
        P::TopRight => 1,
        P::BottomLeft => 2,
        P::BottomRight => 3,
    }
}

fn position_choice(index: i32) -> NotificationPosition {
    use NotificationPosition as P;
    match index {
        0 => P::TopLeft,
        1 => P::TopRight,
        3 => P::BottomRight,
        _ => P::BottomLeft,
    }
}
