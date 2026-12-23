//! `App`'s side of the live (`crate::features::live`) until it leaves (code structure T042): the
//! Live key and a notice's **Try again** handed to the live, what follows the live's footer outside
//! the Stream panel, and Escape over the panel's sheet.

use slint::Global;

use super::App;
use crate::features::live::logic::{self as live, Event, GoFrom};
use crate::ui::{RecordSheet, Stream};

impl App {
    /// Where the live is, as it publishes it.
    pub(super) fn live(&self) -> &live::Published {
        &self.router.facts().live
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
