//! The backdrop's executor: shows what the logic decided.

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;

#[derive(Debug, Default)]
pub struct Io;

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            // The next scene carries it; the video thread fades the glow (preview extras FR-001,
            // FR-002).
            Command::Show(look) => {
                ui::show(&shared.ui.app, &look);
                shared.request_redraw();
            }
        }
        Vec::new()
    }
}
