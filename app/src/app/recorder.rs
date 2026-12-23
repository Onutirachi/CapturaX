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

    /// Hands an event to the recording at once, where today's code needs its answer before it
    /// goes on.
    pub(super) fn recording_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }
}
