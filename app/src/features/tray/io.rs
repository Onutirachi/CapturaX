//! The tray icon: the executor. Holds the system's icon; its clicks reach the main loop as the
//! actions they ask for.

use platform::tray::{self, Activity};

use super::logic::{Command, Event};
use super::ui;
use crate::app::UserEvent;
use crate::features::Shared;
use crate::icon;

#[derive(Default)]
pub struct Io {
    tray: Option<tray::Tray>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io").field("tray", &self.tray.is_some()).finish()
    }
}

impl Io {
    /// Runs on the main thread once the event loop runs: the Windows tray needs its message pump.
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Create(activity) => {
                let icons = Activity::ALL.map(icon::tray_icons);
                let proxy = shared.proxy.clone();
                match tray::create(&icons, &ui::labels(&shared.ui.app), move |event| {
                    let _ = proxy.send_event(UserEvent::Tray(event));
                }) {
                    Ok(tray) => {
                        tray.set_activity(activity);
                        self.tray = Some(tray);
                    }
                    Err(err) => {
                        log::warn!("tray: {err}");
                        return vec![Event::CreateFailed];
                    }
                }
            }
            Command::Remove => self.tray = None,
            Command::Relabel => {
                if let Some(tray) = &self.tray {
                    tray.set_labels(&ui::labels(&shared.ui.app));
                }
            }
            Command::ShowActivity(activity) => {
                if let Some(tray) = &self.tray {
                    tray.set_activity(activity);
                }
                if let (Some(window), Some(icon)) = (shared.window, icon::taskbar_icon(activity)) {
                    platform::taskbar::set_taskbar_icon(window, icon);
                }
            }
        }
        Vec::new()
    }
}
