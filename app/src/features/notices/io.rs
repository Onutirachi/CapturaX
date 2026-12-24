//! The notices: the executor. Shows the balloons, or a system notification.

use slint::Global;

use super::logic::{Command, Event, EventNotice, NoticeAction};
use super::ui;
use crate::features::Shared;
use crate::ui::Texts;

#[derive(Debug, Default)]
pub struct Io;

/// The notice in a few words, for the log.
fn summary(notice: &EventNotice) -> String {
    match notice {
        EventNotice::Device {
            kind,
            device,
            name,
            open,
        } => format!("{name} ({device}) {kind:?}, open {open}"),
        other => format!("{other:?}"),
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let app = &shared.ui.app;
        match command {
            Command::ShowSettings(notice) => ui::show_settings(app, notice.as_ref()),
            Command::ShowInApp(notice, serial) => {
                log::info!("notice: {} -> app", summary(&notice));
                ui::show_in_app(app, &notice, serial);
            }
            Command::ShowSystem(notice) => {
                let texts = Texts::get(app);
                let action = notice.action();
                let shown = platform::notify(&platform::Notice {
                    title: ui::event_text(&notice, &texts).into(),
                    action: action.as_ref().map(|a| ui::action_label(a, &texts).into()),
                    tag: action.as_ref().map(NoticeAction::tag).unwrap_or_default(),
                });
                let to = if shown {
                    "system"
                } else {
                    "nowhere (system notifications unavailable)"
                };
                log::info!("notice: {} -> {to}", summary(&notice));
                return Vec::new();
            }
            Command::Retext(notice) => ui::retext(app, &notice),
            Command::ShowFile(path) => {
                platform::show_file(&path);
                return Vec::new();
            }
        }
        shared.request_redraw();
        Vec::new()
    }
}
