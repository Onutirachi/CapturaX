//! `App`'s side of the recording (`crate::features::recording`): a notice's **Try again** handed to
//! the recording, the Record panel's parts shown again with the Stream panel's, and what follows a
//! recording outside the Record panel.

use super::App;
use crate::features::recording::logic::{self as recording, Event};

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

    /// **Start** or a notice's **Try again** (FR-035b): the recording chooses its source, holds
    /// it, then measures and plans.
    pub(super) fn start_recording(&mut self) {
        self.recording_event(Event::StartAsked);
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
