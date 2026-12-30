//! A captured packet's time (hardening FR-013, research R10): the device's own time, unless
//! Windows marks it wrong (`AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR`), gives none, or gives one in the
//! future; then its arrival, the packet's length before now. A stream whose first time is over [`OLDEST`] old
//! takes the arrival for its life, as Chromium's does: its device's clock is wrong though not marked. Gaps Windows reports
//! (`AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`) and wrong times are counted and logged at most every
//! [`LOG_EVERY`].

use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR};

/// The longest a stream's flag counts wait for their log line.
const LOG_EVERY: Duration = Duration::from_secs(10);

/// The oldest a stream's first time may be. A track is silent up to 200 ms behind now (the app's
/// `SILENCE_LAG`), so older sound would be cut whole; Chromium, which cuts nothing, allows 500 ms.
const OLDEST: Duration = Duration::from_millis(200);

/// One capture stream's packet times and flag counts.
pub(crate) struct Packets {
    what: String,
    wrong: u64,
    gaps: u64,
    logged: Option<Instant>,
    /// Whether every packet takes its arrival; None before the first time from the device.
    arrival: Option<bool>,
}

impl Packets {
    /// `what` names the stream in the log.
    pub(crate) fn new(what: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            wrong: 0,
            gaps: 0,
            logged: None,
            arrival: None,
        }
    }

    /// When the first frame of a packet of `frames` frames at `rate` was captured, from its
    /// `flags` and its device position `qpc` (100 ns units).
    pub(crate) fn time(&mut self, flags: u32, qpc: u64, frames: u32, rate: u32) -> Instant {
        let now = Instant::now();
        let wrong = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0;
        let gap = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
        if wrong || gap {
            self.wrong += u64::from(wrong);
            self.gaps += u64::from(gap);
            if self.logged.is_none_or(|at| now.duration_since(at) >= LOG_EVERY) {
                log::info!(
                    "audio {}: {} wrong packet times, {} gaps reported",
                    self.what,
                    self.wrong,
                    self.gaps
                );
                (self.wrong, self.gaps, self.logged) = (0, 0, Some(now));
            }
        }
        let device = (qpc != 0 && !wrong).then(|| crate::os::instant_at_qpc_100ns(qpc));
        packet_time(self.judged(device, now), now, frames, rate)
    }

    /// The device's time, unless the stream's first one showed its clock wrong. Judged once: near the limit,
    /// each packet on its own would jump between two clocks.
    fn judged(&mut self, device: Option<Instant>, now: Instant) -> Option<Instant> {
        let at = device?;
        let arrival = *self.arrival.get_or_insert_with(|| {
            let age = now.saturating_duration_since(at);
            if age > OLDEST {
                log::warn!(
                    "audio {}: the first packet's time is {age:?} old: arrivals used",
                    self.what
                );
            }
            age > OLDEST
        });
        (!arrival).then_some(at)
    }
}

/// The device's time when it is one, else the arrival: `frames` at `rate` before `now`.
fn packet_time(device: Option<Instant>, now: Instant, frames: u32, rate: u32) -> Instant {
    match device {
        Some(at) if at <= now => at,
        _ => {
            let length = Duration::from_secs_f64(f64::from(frames) / f64::from(rate.max(1)));
            now.checked_sub(length).unwrap_or(now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_is_timed_by_the_device_unless_that_time_is_wrong() {
        let now = Instant::now() + Duration::from_secs(10);
        let device = now - Duration::from_millis(30);
        assert_eq!(packet_time(Some(device), now, 480, 48_000), device);
        // None (marked wrong, or 0): its arrival, 10 ms before now.
        assert_eq!(packet_time(None, now, 480, 48_000), now - Duration::from_millis(10));
        // In the future: its arrival too.
        let later = now + Duration::from_millis(5);
        assert_eq!(
            packet_time(Some(later), now, 480, 48_000),
            now - Duration::from_millis(10)
        );
    }

    /// The times are invented: no device with such a clock was at hand.
    #[test]
    fn a_stream_that_starts_with_an_old_time_uses_the_arrival() {
        let now = Instant::now() + Duration::from_secs(10);
        let ago = |ms| Some(now - Duration::from_millis(ms));
        let judged = |times: &[Option<Instant>]| {
            let mut packets = Packets::new("test");
            times.iter().map(|at| packets.judged(*at, now)).collect::<Vec<_>>()
        };
        assert_eq!(judged(&[ago(2_000), ago(30)]), [None, None]);
        assert_eq!(judged(&[ago(201), ago(30)]), [None, None]);
        // Right at the start: an old one later is one read late.
        assert_eq!(judged(&[ago(200), ago(2_000)]), [ago(200), ago(2_000)]);
        // One without a time decides nothing.
        assert_eq!(judged(&[None, ago(30), ago(2_000)]), [None, ago(30), ago(2_000)]);
        assert_eq!(judged(&[None, ago(2_000), ago(30)]), [None, None, None]);
    }

    #[test]
    fn a_wrong_time_flag_takes_the_arrival() {
        let mut packets = Packets::new("test");
        let before = Instant::now();
        // A position that would be long ago, marked wrong: ignored.
        let at = packets.time(AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32, 1, 480, 48_000);
        assert!(
            at + Duration::from_millis(11) >= before,
            "the arrival, not the device's time"
        );
        assert_eq!(packets.wrong, 0, "logged and counted again from zero");
        assert!(packets.logged.is_some());
    }
}
