//! What `App` still does with the recording's and the live's screen, window and cast holds
//! (recording T040, direct link T046): the screen and portal sessions' events handed to the screen
//! source. The choice of the source is the recording's and the live's
//! (`crate::panels::source`); the holds, the waits and the session's events are the
//! `screen_source` feature's (app/src/features/screen_source/).

use super::App;
use crate::features::screen_source::logic::Event as ScreenEvent;

impl App {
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
