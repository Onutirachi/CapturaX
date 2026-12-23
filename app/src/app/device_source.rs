//! What `App` still reads of the recording's and the live's device holds (recording T026, direct
//! link T030) until "Starting…" and the `[record]` and `[live]` lines leave it (code structure
//! T038, commit 4): whether a start waits for its device, and the device tap's drops. The choice
//! of the device is the recording's and the live's (`crate::panels::source`); the holds, the wait
//! and the session's events are the `device_source` feature's (app/src/features/device_source/).

use super::App;
use crate::features::device_source::io as source_io;
use crate::features::device_source::logic::Hold;
use crate::services::screens::Consumer as Who;

impl App {
    /// The device `consumer` holds, as the device source publishes it.
    pub(super) fn device_hold(&self, consumer: Who) -> Option<&Hold> {
        self.router.facts().device_source.get(consumer)
    }

    /// Whether Go live waits for its source: a device to play, a screen, window or cast to give
    /// frames.
    pub(super) fn live_source_waiting(&self) -> bool {
        crate::panels::source::waiting(self.router.facts(), Who::Live)
    }

    /// The frames `consumer`'s device tap dropped since it began (`tapdrop` of `[record]` and
    /// `[live]`).
    pub(super) fn device_tap_dropped(&self, consumer: Who) -> Option<u64> {
        let held = self.device_hold(consumer)?;
        Some(source_io::tap_dropped(&self.sources, &held.id, consumer))
    }
}
