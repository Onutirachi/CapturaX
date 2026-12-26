//! When a lost source is tried again (reliability FR-001, FR-002, research R1), the same steps for
//! video and audio. Pure: the owner keeps the timer and opens.

use std::time::{Duration, Instant};

/// The first try, this long after the failure.
const FIRST: Duration = Duration::from_secs(1);
/// The second try, this long after the first.
const SECOND: Duration = Duration::from_secs(2);
/// Every later try, this long after the one before.
const LATER: Duration = Duration::from_secs(5);

/// How long the preview keeps trying after the failure; a recording or a live has no limit.
pub const PREVIEW_LIMIT: Duration = Duration::from_secs(60);

/// The tries of one failure. The steps count from the start of the try before, and no try starts
/// before that one ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backoff {
    failed_at: Instant,
    /// Tries started so far.
    tries: u32,
    /// How long after the failure the tries stop; `None`: never.
    limit: Option<Duration>,
    /// When the next try is due.
    due: Instant,
    /// A try is on its way.
    trying: bool,
}

impl Backoff {
    /// `failed_at`: the moment of the failure, not of its report.
    pub fn new(failed_at: Instant, limit: Option<Duration>) -> Self {
        Self {
            failed_at,
            tries: 0,
            limit,
            due: failed_at + FIRST,
            trying: false,
        }
    }

    pub fn failed_at(&self) -> Instant {
        self.failed_at
    }

    pub fn tries(&self) -> u32 {
        self.tries
    }

    /// When the next try starts; it may be past, when the one before took longer than its step.
    /// `None` while a try is on its way, and when the limit comes first.
    pub fn next_try(&self) -> Option<Instant> {
        (!self.trying && self.gives_up_at().is_none_or(|end| self.due < end)).then_some(self.due)
    }

    /// When the tries stop; `None`: never. **Try again** does not move it.
    pub fn gives_up_at(&self) -> Option<Instant> {
        self.limit.map(|limit| self.failed_at + limit)
    }

    pub fn gave_up(&self, now: Instant) -> bool {
        self.gives_up_at().is_some_and(|end| now >= end)
    }

    /// Starts the try that is due at `now`. False, with nothing changed, when none is.
    pub fn start_due(&mut self, now: Instant) -> bool {
        let due = !self.gave_up(now) && self.next_try().is_some_and(|at| now >= at);
        due && self.start(now)
    }

    /// **Try again**: starts a try at `now`, whenever the next one is due. False, with nothing
    /// changed, while a try is on its way or once the tries stopped.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used first by the preview's Try again (T022)")
    )]
    pub fn try_again(&mut self, now: Instant) -> bool {
        !self.trying && !self.gave_up(now) && self.start(now)
    }

    /// The try on its way ended without the source.
    pub fn try_failed(&mut self) {
        self.trying = false;
    }

    fn start(&mut self, now: Instant) -> bool {
        self.tries += 1;
        self.due = now + if self.tries == 1 { SECOND } else { LATER };
        self.trying = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    /// The starts of the due tries up to `until`, in seconds after the failure, each failing
    /// `lasts` later.
    fn starts(backoff: &mut Backoff, until: f64, lasts: f64) -> Vec<f64> {
        let failed_at = backoff.failed_at();
        let mut now = failed_at;
        let mut starts = Vec::new();
        while let Some(at) = backoff.next_try() {
            now = now.max(at);
            if now > failed_at + secs(until) || !backoff.start_due(now) {
                break;
            }
            assert_eq!(backoff.next_try(), None, "none while one is on its way");
            starts.push((now - failed_at).as_secs_f64());
            now += secs(lasts);
            backoff.try_failed();
        }
        starts
    }

    // Reconnection rule 2.
    #[test]
    fn tries_follow_the_steps() {
        let mut backoff = Backoff::new(Instant::now(), None);
        assert_eq!(starts(&mut backoff, 20.0, 0.0), [1.0, 3.0, 8.0, 13.0, 18.0]);
        assert_eq!(backoff.tries(), 5);
        // A try shorter than its step does not move the next one.
        let mut backoff = Backoff::new(Instant::now(), None);
        assert_eq!(starts(&mut backoff, 20.0, 1.5), [1.0, 3.0, 8.0, 13.0, 18.0]);
    }

    #[test]
    fn no_try_starts_before_the_last_one_ended() {
        let mut backoff = Backoff::new(Instant::now(), None);
        assert_eq!(starts(&mut backoff, 20.0, 6.0), [1.0, 7.0, 13.0, 19.0]);
    }

    #[test]
    fn nothing_starts_before_it_is_due() {
        let at = Instant::now();
        let mut backoff = Backoff::new(at, None);
        assert!(!backoff.start_due(at + secs(0.999)));
        assert_eq!(backoff.tries(), 0);
        assert!(backoff.start_due(at + secs(1.0)));
        assert!(!backoff.start_due(at + secs(30.0)), "one is on its way");
        assert_eq!(backoff.tries(), 1);
    }

    #[test]
    fn the_preview_stops_at_its_limit_and_a_recording_goes_on() {
        let at = Instant::now();
        let mut preview = Backoff::new(at, Some(PREVIEW_LIMIT));
        let tries = starts(&mut preview, 600.0, 0.0);
        assert_eq!(tries.last(), Some(&58.0));
        assert_eq!(preview.next_try(), None);
        assert_eq!(preview.gives_up_at(), Some(at + secs(60.0)));
        assert!(!preview.gave_up(at + secs(59.999)));
        assert!(preview.gave_up(at + secs(60.0)));
        assert!(!preview.try_again(at + secs(60.0)));

        let mut recording = Backoff::new(at, None);
        assert_eq!(starts(&mut recording, 600.0, 0.0).last(), Some(&598.0));
        assert_eq!(recording.gives_up_at(), None);
        assert!(!recording.gave_up(at + secs(600.0)));
    }

    #[test]
    fn a_due_try_found_late_does_not_pass_the_limit() {
        let at = Instant::now();
        let mut backoff = Backoff::new(at, Some(PREVIEW_LIMIT));
        // The computer slept, for example.
        assert!(!backoff.start_due(at + secs(90.0)));
        assert_eq!(backoff.tries(), 0);
    }

    #[test]
    fn try_again_starts_now_and_keeps_the_limit() {
        let at = Instant::now();
        let mut backoff = Backoff::new(at, Some(PREVIEW_LIMIT));
        assert!(backoff.try_again(at + secs(0.2)));
        assert!(!backoff.try_again(at + secs(0.3)), "one is on its way");
        backoff.try_failed();
        // It took the first try's place: the steps go on from it.
        assert_eq!(backoff.next_try(), Some(at + secs(2.2)));
        assert_eq!(backoff.gives_up_at(), Some(at + secs(60.0)));
        assert_eq!(backoff.tries(), 1);
    }

    // Reconnection rule 8: each failure after a frame is a new record, from the first step.
    #[test]
    fn a_device_that_fails_after_each_frame_is_tried_once_a_second_at_most() {
        let mut failed_at = Instant::now();
        let mut last: Option<Instant> = None;
        for _ in 0..20 {
            let mut backoff = Backoff::new(failed_at, None);
            let at = backoff.next_try().unwrap();
            assert!(backoff.start_due(at));
            assert!(last.is_none_or(|last| at - last >= secs(1.0)));
            last = Some(at);
            // One frame, then the failure, at once.
            failed_at = at + secs(0.001);
        }
    }
}
