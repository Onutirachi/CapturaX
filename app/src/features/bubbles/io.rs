//! The info bubbles' executor: shows what the logic decided.

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;

#[derive(Debug, Default)]
pub struct Io;

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Show(info) => {
                ui::show(&shared.ui.app, &info);
                shared.request_redraw();
            }
            Command::ShowArrangement(arrangement) => ui::show_arrangement(&shared.ui.app, &arrangement),
        }
        Vec::new()
    }
}
