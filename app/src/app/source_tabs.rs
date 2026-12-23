//! `App`'s side of the Record and Stream panels' source tabs (`crate::features::source_tabs`) until
//! the source glue leaves `App` (plan step 10): the Record panel's lock while recording (FR-004),
//! a pick handed to the recording or the live with its window's app name, the Title bar switches,
//! both panels' windows picked in this run told to the cards.

use super::App;
use crate::features::source_tabs::ui::TabsUi;
use crate::features::source_tabs::{self, Event};
use crate::panels::Panel;

impl App {
    /// What a panel's source tab asked. The Record panel locks while recording (FR-004); the
    /// Stream panel never locks: a live that runs keeps its source until Apply (direct link FR-006).
    pub(super) fn source_tabs_ui(&mut self, ui: TabsUi) {
        let free = |app: &Self, panel: Panel| match panel {
            Panel::Record => app.recording().is_idle(),
            Panel::Stream => true,
        };
        match ui {
            TabsUi::ViewChanged => {
                self.source_view_changed();
                self.apps_view_changed();
            }
            TabsUi::Screen(panel, index) if free(self, panel) => {
                self.handle_now(Event::PickScreen(panel, index).into())
            }
            TabsUi::Window(panel, index) if free(self, panel) => {
                self.handle_now(Event::PickWindow(panel, index).into())
            }
            TabsUi::Choose(panel) if free(self, panel) => self.handle_now(Event::Choose(panel).into()),
            TabsUi::CastPicked(panel) if free(self, panel) => self.handle_now(Event::CastPicked(panel).into()),
            TabsUi::Screen(..) | TabsUi::Window(..) | TabsUi::Choose(_) | TabsUi::CastPicked(_) => {}
            TabsUi::TitleBar(Panel::Record, on) => {
                self.handle_now(crate::features::recording::Event::TitleBar(on).into());
            }
            TabsUi::TitleBar(Panel::Stream, on) => {
                self.handle_now(crate::features::live::Event::TitleBar(on).into());
            }
        }
    }

    /// The panels' view changed: the source tabs read what shows.
    fn source_view_changed(&mut self) {
        let view = source_tabs::ui::view(&self.ui.app);
        self.handle_now(Event::Viewed(view).into());
    }
}
