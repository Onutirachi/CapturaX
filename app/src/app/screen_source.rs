//! What `App` still does with the recording's and the live's screen, window and cast holds
//! (recording T040, direct link T046) until the `[record]` and `[live]` lines leave it (code
//! structure T038, commit 4): the tap's drops, and the screen and portal sessions' events handed to
//! the screen source. The choice of the source is the recording's and the live's
//! (`crate::panels::source`); the holds, the waits and the session's events are the
//! `screen_source` feature's (app/src/features/screen_source/).

use super::App;
use crate::features::screen_source::logic::{Event as ScreenEvent, Hold};
use crate::services::screens::Consumer;

impl App {
    /// The screen, window or cast `consumer` holds, as the screen source publishes it.
    fn screen_hold(&self, consumer: Consumer) -> Option<&Hold> {
        self.router.facts().screen_source.get(consumer)
    }

    /// The stats line's tap drops of the session `consumer` holds (a screen's across its
    /// reopens).
    pub(super) fn screen_tap_dropped(&self, consumer: Consumer) -> Option<u64> {
        let key = self.screen_hold(consumer)?.target.key();
        Some(
            self.features
                .screen_source_ref()
                .tap_dropped(&self.screens, consumer, key.as_ref()),
        )
    }

    /// An event of screen session `number` (a screen's, a window's or a portal's).
    pub(super) fn screen_event(&mut self, number: u64, event: capture::ScreenEvent) {
        self.handle_now(ScreenEvent::Screen { number, event }.into());
    }

    /// An event of the portal session `serial` (Linux), the recording's or the live's: the
    /// executor keeps its stream, the screen source decides.
    pub(super) fn cast_event(&mut self, serial: u64, event: platform::screencast::CastEvent) {
        let Some(consumer) = self.router.facts().screen_source.by_serial(serial) else {
            log::debug!("screens: {event:?} of an old portal session left out");
            return;
        };
        let news = self.features.screen_source_io().cast(consumer, event);
        self.handle_now(ScreenEvent::Cast { serial, news }.into());
    }
}
