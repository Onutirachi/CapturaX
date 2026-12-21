//! A captured packet's time (hardening FR-013, research R10): the device's own time, unless
//! Windows marks it wrong (`AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR`), gives none, or gives one in the
//! future; then its arrival, the packet's length before now. Gaps Windows reports
//! (`AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`) and wrong times are counted and logged at most every
//! [`LOG_EVERY`].

use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR};

/// The longest a stream's flag counts wait for their log line.
const LOG_EVERY: Duration = Duration::from_secs(10);

/// One capture stream's packet times and flag counts.
pub(crate) struct Packets {
    what: String,
    wrong: u64,
    gaps: u64,
    logged: Option<Instant>,
}

impl Packets {
    /// `what` names the stream in the log.
    pub(crate) fn new(what: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            wrong: 0,
            gaps: 0,
            logged: None,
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
        packet_time(device, now, frames, rate)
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
