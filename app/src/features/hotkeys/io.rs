//! The hotkeys' executor: the platform's `hotkeys` thread, whose events reach the main loop as
//! [`Event::System`].

use super::logic::{Bindings, Command, Event};
use super::ui;
use crate::features::Shared;

#[derive(Default)]
pub struct Io {
    hotkeys: Option<platform::Hotkeys>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io").field("hotkeys", &self.hotkeys.is_some()).finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Start(bindings) => {
                let proxy = shared.proxy.clone();
                let hotkeys = platform::Hotkeys::start(move |event| {
                    let _ = proxy.send_event(Event::System(event));
                });
                set(&hotkeys, bindings, shared);
                self.hotkeys = Some(hotkeys);
            }
            Command::Register(bindings) => {
                if let Some(hotkeys) = &self.hotkeys {
                    set(hotkeys, bindings, shared);
                }
            }
            Command::Suspend(suspended) => {
                if let Some(hotkeys) = &self.hotkeys {
                    hotkeys.suspend(suspended);
                }
            }
            Command::Configure => {
                let opened = self.hotkeys.as_ref().is_some_and(platform::Hotkeys::configure);
                ui::show_dialog_missing(&shared.ui.app, !opened);
            }
            Command::Show(view) => {
                ui::show(&shared.ui.app, &view);
                shared.request_redraw();
            }
        }
        Vec::new()
    }
}

/// Gives the platform `bindings` with the actions' names in the language shown (the desktop's
/// shortcut list shows them).
fn set(hotkeys: &platform::Hotkeys, bindings: Bindings, shared: &Shared) {
    let description = ui::descriptions(&shared.ui.app);
    hotkeys.set(
        bindings
            .into_iter()
            .map(|(action, key)| (action.name().to_string(), key, description(action)))
            .collect(),
    );
}
