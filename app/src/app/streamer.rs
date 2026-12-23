//! `App`'s side of the live (`crate::features::live`) until Access leaves it (code structure T039):
//! the Live key and a notice's **Try again** handed to the live, Access, what follows the live's
//! footer outside the Stream panel, and Escape over the panel's sheet.

use std::time::Instant;

use slint::Global;

use super::App;
use crate::features::live::logic::{self as live, Event, GoFrom};
use crate::ui::{Category, Prefs, RecordSheet, Stream};

/// A Streaming row the settings open lit (FR-013, FR-033): its `Prefs.streaming-flag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingRow {
    Port = 0,
    PublicAddress = 1,
}

/// The Stream panel's Access category, until it moves (T039).
#[derive(Debug, Clone)]
pub enum StreamUi {
    /// A change in the Access category (FR-012).
    Access(super::access::AccessUi),
}

impl App {
    /// Where the live is, as it publishes it.
    pub(super) fn live(&self) -> &live::Published {
        &self.router.facts().live
    }

    /// The settings on Streaming with `row` lit until the pointer passes over it or the panel
    /// closes (FR-013, FR-033); the panel takes the place of the Stream panel.
    pub(super) fn open_streaming_settings(&mut self, row: StreamingRow) {
        let prefs = Prefs::get(&self.ui.app);
        prefs.set_settings_category(Category::Streaming);
        prefs.set_streaming_flag(row as i32);
        self.ui.app.set_settings_open(true);
        self.request_redraw();
    }

    pub(super) fn stream_ui(&mut self, ui: StreamUi) {
        match ui {
            StreamUi::Access(ui) => self.access_ui(ui),
        }
        // A password saved: the pending changes follow (FR-006).
        self.router.queue(Event::ShowPending.into());
    }

    /// Hands an event to the live at once, where today's code needs its answer before it goes on.
    pub(super) fn live_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }

    /// **Go live**, the Live key or a notice's **Try again** (FR-019, FR-033): the live chooses its
    /// source and holds it.
    pub(super) fn go_live(&mut self, from: GoFrom) {
        self.live_event(Event::GoAsked(from));
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    pub(super) fn live_set_viewer_limit(&self, limit: u32) {
        self.features.live_ref().set_viewer_limit(limit);
    }

    /// The live's server holds the port.
    pub(super) fn live_server_bound(&self) -> bool {
        self.features.live_ref().bound()
    }

    /// The port was bound (`LiveBound`): Access gathers at Go live, the lookup waiting for the
    /// router (FR-013); or refused: Access shows the port closed.
    pub(super) fn live_bound(&mut self, bound: bool) {
        if bound {
            self.access_live_started(Instant::now());
        } else {
            self.gather_access(false);
        }
    }

    /// The live's footer was shown (`LiveShown`): the tray and the taskbar (FR-037) and **View in
    /// preview** (FR-004) follow; the live shows its pending changes itself.
    pub(super) fn live_shown(&mut self) {
        self.show_activity();
        self.show_view();
        self.request_redraw();
    }

    /// Escape over a sheet of the Audio category closes the sheet, not the panel. True when it
    /// did.
    pub(super) fn close_stream_sheet(&mut self) -> bool {
        let stream = Stream::get(&self.ui.app);
        if !self.ui.app.get_stream_open() || stream.get_sheet() == RecordSheet::None {
            return false;
        }
        stream.set_sheet(RecordSheet::None);
        self.request_redraw();
        true
    }

    /// At the app's start: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016).
    pub fn clean_router(&mut self) {
        self.live_event(Event::Clean);
    }
}
