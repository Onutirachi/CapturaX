//! The PC's sleeps, from the system's notices of one coming and of its end (reliability research
//! R11): Windows' power notices, logind's `PrepareForSleep`.

use std::time::Duration;

/// This long after the notice of a sleep, the app running means that the PC woke: Windows sleeps
/// at most 2 s after it, logind 5 s. The notice of the wake may come after what the sleep broke.
const WOKEN: Duration = Duration::from_secs(10);

/// The sleeps so far. Every time is of a clock that counts the sleep.
pub(crate) struct Notices {
    total: Duration,
    /// When the sleep under way began.
    since: Option<Duration>,
}

impl Notices {
    pub(crate) const fn new() -> Notices {
        Notices {
            total: Duration::ZERO,
            since: None,
        }
    }

    /// The PC is about to sleep.
    pub(crate) fn begin(&mut self, now: Duration) {
        self.since = Some(now);
    }

    /// The PC woke. A second notice of the same wake counts nothing.
    pub(crate) fn end(&mut self, now: Duration) {
        if let Some(since) = self.since.take() {
            self.total += now.saturating_sub(since);
        }
    }

    /// The sleep under way was counted another way.
    #[cfg_attr(windows, expect(dead_code, reason = "only Linux has a second count"))]
    pub(crate) fn forget(&mut self) {
        self.since = None;
    }

    pub(crate) fn total(&mut self, now: Duration) -> Duration {
        if self.since.is_some_and(|since| now.saturating_sub(since) >= WOKEN) {
            self.end(now);
        }
        self.total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }

    #[test]
    fn a_sleep_counts_once_and_sleeps_add_up() {
        let mut notices = Notices::new();
        notices.end(secs(50));
        assert_eq!(notices.total(secs(50)), secs(0));
        notices.begin(secs(100));
        notices.end(secs(160));
        notices.end(secs(175));
        assert_eq!(notices.total(secs(900)), secs(60));
        notices.begin(secs(1000));
        notices.end(secs(1007));
        assert_eq!(notices.total(secs(1008)), secs(67));
    }

    #[test]
    fn a_wake_shows_before_its_notice_and_counts_once() {
        let mut notices = Notices::new();
        notices.begin(secs(100));
        // Still awake, about to sleep.
        assert_eq!(notices.total(secs(105)), secs(0));
        assert_eq!(notices.total(secs(160)), secs(60));
        notices.end(secs(161));
        assert_eq!(notices.total(secs(162)), secs(60));
    }
}
