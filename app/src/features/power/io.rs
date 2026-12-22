//! The screens kept on: the executor. Holds the system's request.

use platform::DisplayHold;

use super::logic::{Command, Event};
use crate::features::Shared;

#[derive(Default)]
pub struct Io {
    hold: Option<DisplayHold>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io").field("hold", &self.hold.is_some()).finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Hold(why) => {
                log::info!("display: kept on ({why})");
                // The old hold goes first: one request at a time.
                self.hold = None;
                self.hold = Some(DisplayHold::new(&format!("CapturaX: {why}")));
            }
            Command::Surface(on) => {
                if let Some(hold) = &mut self.hold {
                    hold.keep_surface(shared.window.filter(|_| on));
                }
            }
            Command::Release => {
                log::info!("display: idle rules back");
                self.hold = None;
            }
        }
        Vec::new()
    }
}
