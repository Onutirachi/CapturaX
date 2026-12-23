//! `App`'s side of the Record and Stream panels' source tabs (`crate::features::source_tabs`) until
//! the live moves (plan step 10): the Record panel's lock while recording (FR-004), the Stream
//! panel's picks and Title bar switch, a Record panel's pick handed to the recording with its
//! window's app name, both panels' windows picked in this run told to the cards, the panel's
//! portal stream taken by Start or Go live and handed back, and the panels shown on their Screen
//! or window tab.

use platform::screencast::CastEvent;
use slint::Global;

use super::App;
use crate::features::recording::logic::ShownName;
use crate::features::source_tabs::logic::{Pick, Picked};
use crate::features::source_tabs::ui::TabsUi;
use crate::features::source_tabs::{self, Event};
use crate::panels::Panel;
use crate::panels::cards;
use crate::services::cast::OpenCast;
use crate::ui::{Record, RecordCategory, Stream, StreamCategory};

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
            // Never locked; a live that runs keeps its session until Apply (FR-006).
            TabsUi::TitleBar(Panel::Stream, on) => {
                self.store.update(|s| s.live.title_bar = on);
                Stream::get(&self.ui.app).set_title_bar(self.store.get().live.title_bar);
                self.show_pending();
            }
        }
    }

    /// The panels' view changed: the source tabs read what shows.
    fn source_view_changed(&mut self) {
        let view = source_tabs::ui::view(&self.ui.app);
        self.handle_now(Event::Viewed(view).into());
    }

    /// Shows both panels' cards again (a choice changed).
    pub(super) fn show_source_cards(&mut self) {
        self.handle_now(Event::Show.into());
    }

    /// The windows picked in this run changed: the cards mark them.
    pub(super) fn windows_picked(&mut self) {
        let picked = Picked {
            record: self.recording().window,
            live: self.lives.window,
        };
        self.handle_now(Event::WindowsPicked(picked).into());
    }

    /// A pick in a panel's source tab becomes its source: the Record panel's is the recording's,
    /// with the name the app watcher gives a picked window's app (FR-018a).
    pub(super) fn source_picked(&mut self, panel: Panel, pick: Pick) {
        match (panel, pick) {
            (Panel::Record, pick) => {
                let name = match &pick {
                    Pick::Window { app, .. } => self.apps.running_name(app),
                    Pick::Screen(_) | Pick::Cast => None,
                };
                self.handle_now(crate::features::recording::Event::Picked { pick, name }.into());
                return;
            }
            // The live's: saved, the picked window forgotten; a window is its source until another
            // choice or the app's end, never saved (direct link FR-007).
            (Panel::Stream, Pick::Screen(path)) => self.pick_live_screen(&path),
            (Panel::Stream, Pick::Window { handle, app }) => self.pick_live_window(handle, &app),
            // The panel's portal source: saved as `source = "screen"`, a window picked in this run
            // forgotten.
            (Panel::Stream, Pick::Cast) => {
                self.drop_live_window();
                self.store.update(|s| s.live.source = settings::RecordSource::Screen);
            }
        }
        self.show_source_cards();
        self.show_devices(panel);
    }

    /// The panel's Devices tab (and its Quality's source) shown again.
    pub(super) fn show_devices(&mut self, panel: Panel) {
        match panel {
            Panel::Record => self.show_record_devices(),
            Panel::Stream => self.show_stream_devices(),
        }
    }

    /// An event of portal session `serial`: a panel's tab's, else the recording's or the live's.
    pub(super) fn cast_news(&mut self, serial: u64, event: CastEvent) {
        match self.features.source_tabs_io().cast(serial, event) {
            Ok(Some(event)) => self.handle_now(event.into()),
            Ok(None) => {}
            Err(event) => self.cast_event(serial, event),
        }
    }

    /// Start or Go live takes the panel's stream: no second portal session, no picker.
    pub(super) fn take_panel_cast(&mut self, panel: Panel) -> Option<OpenCast> {
        let open = self.features.source_tabs_io().take(panel);
        self.handle_now(Event::Taken(panel).into());
        open
    }

    /// A recording or live ended with its portal session alive: the panel's tab keeps it while it
    /// shows (with a card for it), else it closes.
    pub(super) fn give_back_cast(&mut self, panel: Panel, open: OpenCast) {
        let stream = self.features.source_tabs_io().hand_back(panel, open);
        self.handle_now(Event::HandedBack(panel, stream).into());
    }

    /// Whether the panel's tab holds an open stream to take.
    pub(super) fn panel_cast_open(&self, panel: Panel) -> bool {
        self.router.facts().source_tabs.get(panel).open
    }

    /// The portal source the panel's card shows: its shown name and its own size (0 × 0 when not
    /// known), for the Quality category (recording FR-023, direct link FR-010).
    pub(super) fn portal_source(&self, panel: Panel) -> Option<(ShownName, (u32, u32))> {
        self.router.facts().source_tabs.get(panel).source.clone()
    }

    /// Linux, Start with the portal's source and nothing to restore: the Record panel on the tab,
    /// where Choose asks (FR-035: the Record hotkey shows the panel instead of starting).
    pub(super) fn show_cast_tab(&mut self) {
        let record = Record::get(&self.ui.app);
        record.set_category(RecordCategory::Source);
        record.set_source_tab(cards::CAST_TAB);
        self.store
            .update(|s| s.recording.category = settings::RecordCategory::Source);
        if !self.ui.app.get_record_open() {
            self.ui.app.set_record_open(true);
            self.router.queue(super::UserEvent::ShowWindow.into());
        }
        self.source_view_changed();
        self.request_redraw();
    }

    /// The same for the live's key and popover (direct link FR-032): the Stream panel on the tab.
    pub(super) fn show_live_cast_tab(&mut self) {
        let stream = Stream::get(&self.ui.app);
        stream.set_category(StreamCategory::Source);
        stream.set_source_tab(cards::CAST_TAB);
        self.store.update(|s| s.live.category = settings::LiveCategory::Source);
        self.ui.app.set_stream_open(true);
        self.router.queue(super::UserEvent::ShowWindow.into());
        self.source_view_changed();
        self.request_redraw();
    }
}
