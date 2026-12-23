//! `App`'s side of the recording (`crate::features::recording`) until **View in preview**'s
//! buttons, "Starting…" and the stats lines leave it (code structure T038, commit 4): Start and
//! the Record hotkey handed to the recording, which chooses and holds its source; the Record
//! panel's parts shown again with the Stream panel's; what follows a recording outside the Record
//! panel; "Starting…"; and the `[record]` and `[live]` lines (one printer, T037), from the
//! pipelines service.

use std::time::Instant;

use slint::Global;

use super::App;
use crate::features::recording::logic::{self as recording, Event};
use crate::panels::running::Due;
use crate::services::screens::Consumer;
use crate::ui::Record;

/// The Record panel's footer buttons that need `App` until the live moves (FR-003, FR-015).
#[derive(Debug, Clone, Copy)]
pub enum RecordUi {
    Start,
    /// **View in preview** / **Back to preview** (FR-015).
    View,
}

impl App {
    /// Where the recording is, as it publishes it.
    pub(super) fn recording(&self) -> &recording::Published {
        &self.router.facts().recording
    }

    /// The Record panel's Devices tab (and its Quality) shown again when it changed (recording
    /// FR-007), with the Stream panel's.
    pub(super) fn show_record_devices(&mut self) {
        self.live_event(crate::features::live::Event::Show(
            crate::features::live::logic::Part::Devices,
        ));
        self.recording_event(Event::Show(recording::Part::Devices));
    }

    /// The Record panel's Audio list (and its Quality) shown again when it changed (FR-016), with
    /// the Stream panel's.
    pub(super) fn show_record_audio(&mut self) {
        self.live_event(crate::features::live::Event::Show(
            crate::features::live::logic::Part::Audio,
        ));
        self.recording_event(Event::Show(recording::Part::Audio));
    }

    /// The Record panel's Quality shown again when it changed (FR-023).
    pub(super) fn show_record_quality(&mut self) {
        self.recording_event(Event::Show(recording::Part::Quality));
    }

    pub(super) fn record_ui(&mut self, ui: RecordUi) {
        match ui {
            RecordUi::Start => self.start_recording(),
            RecordUi::View => self.toggle_view(crate::services::screens::Consumer::Recording),
        }
    }

    /// **Start** or a notice's **Try again** (FR-035b): the recording chooses its source, holds
    /// it, then measures and plans.
    pub(super) fn start_recording(&mut self) {
        self.recording_event(Event::StartAsked);
    }

    /// Whether Start waits for its video source to open.
    fn source_waiting(&self) -> bool {
        crate::panels::source::waiting(self.router.facts(), Consumer::Recording)
    }

    /// **Start** reads "Starting…" while a start is under way: the source opening, or the
    /// pipeline waiting for its first frame (FR-003). Checked on every loop turn.
    pub(super) fn show_record_starting(&self) {
        let starting = self.source_waiting() || self.recording().is_starting();
        let record = Record::get(&self.ui.app);
        if record.get_starting() != starting {
            record.set_starting(starting);
            self.request_redraw();
        }
    }

    /// With `--stats`, the `[record]` line every 5 s while recording or finishing, the `[live]`
    /// line every 5 s while live (contracts/stats.md of both specs; one printer, T037); when the
    /// next one is due.
    pub(super) fn print_pipeline_stats(&mut self, consumer: Consumer, now: Instant) -> Option<Instant> {
        let elapsed = match consumer {
            Consumer::Recording => self.recording().status(now).map(|status| status.elapsed),
            Consumer::Live => self.live().machine.status(now).map(|status| status.elapsed),
        };
        let tracks = match self.pipelines.get_mut(consumer)?.stats_due(now, elapsed) {
            Due::Off => return None,
            Due::At(at) => return Some(at),
            Due::Now { tracks } => tracks,
        };
        let server = match consumer {
            Consumer::Recording => None,
            Consumer::Live => Some(self.features.live_ref().server_stats()?),
        };
        let tapdrop = self
            .device_tap_dropped(consumer)
            .or_else(|| self.screen_tap_dropped(consumer))
            .unwrap_or(0);
        let running = self.pipelines.get_mut(consumer)?;
        let ratios = running.ratios(tracks);
        running.print_stats(now, elapsed?, tapdrop, ratios, server)
    }

    /// Tray **Quit**, or the window closed to quit: the file is finished first (at most 5 s) and
    /// the live ended (at most 3 s, direct link FR-020); the app quits once both allow it.
    pub(super) fn quit(&mut self) {
        self.recording_event(Event::Quit);
        self.live_event(crate::features::live::Event::Quit);
    }

    /// Hands an event to the recording at once, where today's code needs its answer before it
    /// goes on.
    pub(super) fn recording_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }

    /// A recording began or ended (`RecordingChanged`): the end returns to the preview (FR-015),
    /// "Recording continues" under a hidden preview, the recorded device's check, the tray.
    pub(super) fn recording_changed(&mut self, recording: bool) {
        if !recording {
            self.end_view(crate::services::screens::Consumer::Recording);
        }
        self.show_view();
        self.show_preview_state();
        self.show_record_devices();
        self.show_activity();
    }
}
