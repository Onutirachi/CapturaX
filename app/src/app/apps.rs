//! `App`'s side of the apps both panels' Audio lists offer (`crate::services::apps`) until the live
//! moves (code structure T038): the app watcher runs while the Record or the Stream panel is open
//! (both list the apps, recording FR-017, direct link FR-009), the apps seen playing are remembered
//! (FR-020's Closed apps), and the Stream panel's known apps and executable dialog. The Record
//! panel's own sheet closes with the panel or on Escape.

use platform::apps::App as RunningApp;
use slint::{ComponentHandle, Global};

use super::{App, UserEvent};
use crate::panels::Panel;
use crate::panels::audio::{self, AudioUi, KnownApp};
use crate::ui::{Record, RecordSheet};

impl App {
    /// A panel opened or closed: the app watcher runs while the Record or the Stream panel is open;
    /// a closed Record panel drops its sheet (the Stream panel's drops its own in Slint).
    pub(super) fn apps_view_changed(&mut self) {
        self.show_record_quality();
        let record_open = self.ui.app.get_record_open();
        let open = record_open || self.ui.app.get_stream_open();
        if !record_open && Record::get(&self.ui.app).get_sheet() != RecordSheet::None {
            Record::get(&self.ui.app).set_sheet(RecordSheet::None);
        }
        if open && !self.apps.watching() {
            let proxy = self.proxy.clone();
            self.apps.watch(move |running| {
                let _ = proxy.send_event(UserEvent::RecordApps(running));
            });
        } else if !open && self.apps.watching() {
            self.apps.stop();
            crate::ui::Grips::get(&self.ui.app).set_cursor(0);
            self.show_record_audio();
        }
    }

    /// Escape over an open sheet closes the sheet, not the panel. True when it did.
    pub(super) fn close_record_sheet(&mut self) -> bool {
        let record = Record::get(&self.ui.app);
        if !self.ui.app.get_record_open() || record.get_sheet() == RecordSheet::None {
            return false;
        }
        record.set_sheet(RecordSheet::None);
        self.request_redraw();
        true
    }

    /// The watcher's list: the apps playing are remembered (saved), the rows follow.
    pub(super) fn record_apps(&mut self, running: Vec<RunningApp>) {
        if !self.apps.watching() {
            return;
        }
        // Saved only when it changed (`Store::update`).
        self.store.update(|s| {
            audio::remember_playing(&mut s.recording, &running);
        });
        self.apps.seen(running);
        self.show_record_audio();
    }

    /// The known apps of the live's list (direct link FR-009); the Stream panel's rows show again
    /// when an icon changed.
    pub(super) fn live_known_apps(&mut self) -> Vec<KnownApp> {
        let view = crate::stream_panel::audio_view(&self.store.get(), self.lives.window_audio.as_ref());
        let scale = self.ui.app.window().scale_factor();
        let known = self.apps.known(Panel::Stream, &view, scale);
        if self.apps.take_stale(Panel::Stream) {
            self.stream_rows.forget_audio();
        }
        known
    }

    /// Opens the system's dialog for an executable (FR-017) for the Stream panel's sheet, which
    /// gets the answer; one at a time.
    pub(super) fn browse_live_app(&mut self) {
        let proxy = self.proxy.clone();
        self.apps.browse(self.window.as_ref(), move |picked| {
            let event = UserEvent::StreamUi(super::streamer::StreamUi::Audio(AudioUi::Picked(picked)));
            let _ = proxy.send_event(event);
        });
    }
}
