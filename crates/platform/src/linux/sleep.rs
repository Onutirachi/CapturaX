//! How long the PC slept (reliability research R11), from two sources. The system's clocks:
//! `CLOCK_BOOTTIME` counts the sleep, `CLOCK_MONOTONIC` does not, so their difference grows only in
//! one, at once. And logind's notices, for a suspend-to-idle, in which some PCs keep both clocks
//! running.

use std::sync::{Mutex, Once, PoisonError};
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};

use crate::sleep::Notices;

/// The longest reading of the clocks that is used: the difference is wrong by at most this.
const READING: Duration = Duration::from_millis(10);

/// A growth of the difference under this is the reading's error, not a sleep.
const NOISE: Duration = Duration::from_millis(100);

static SLEEPS: Mutex<Option<Sleeps>> = Mutex::new(None);

pub(crate) fn suspended() -> Duration {
    static FOLLOW: Once = Once::new();
    let total = with_sleeps(Sleeps::read);
    FOLLOW.call_once(|| {
        let spawned = std::thread::Builder::new().name("sleep-notices".into()).spawn(|| {
            if let Err(error) = follow() {
                log::warn!("power: logind does not tell when the PC sleeps, only the clocks do: {error}");
            }
        });
        if let Err(error) = spawned {
            log::warn!("power: no thread for logind's sleep notices: {error}");
        }
    });
    total
}

/// `act` on the sleeps so far, with the time asleep by the clocks and the time.
fn with_sleeps<T>(act: impl FnOnce(&mut Sleeps, Duration, Duration) -> T) -> T {
    let mut sleeps = SLEEPS.lock().unwrap_or_else(PoisonError::into_inner);
    let asleep = asleep(monotonic, super::uptime);
    let sleeps = sleeps.get_or_insert_with(|| Sleeps::new(asleep));
    act(sleeps, asleep, super::uptime())
}

/// logind's notices, until the process ends.
fn follow() -> zbus::Result<()> {
    let connection = Connection::system()?;
    let logind = Proxy::new(
        &connection,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?;
    for message in logind.receive_signal("PrepareForSleep")? {
        let sleeping: bool = message.body().deserialize()?;
        with_sleeps(|sleeps, asleep, now| sleeps.notice(sleeping, asleep, now));
    }
    Ok(())
}

fn monotonic() -> Duration {
    Duration::from_nanos(u64::try_from(super::qpc()).unwrap_or(0))
}

/// The time asleep since the system started. The clocks are read one after the other: a reading
/// that this thread was paused in is taken again.
fn asleep(mut awake: impl FnMut() -> Duration, mut all: impl FnMut() -> Duration) -> Duration {
    loop {
        let (before, all, after) = (awake(), all(), awake());
        if after.saturating_sub(before) < READING {
            return all.saturating_sub(after);
        }
    }
}

struct Sleeps {
    /// The time asleep before the first reading.
    first: Duration,
    /// The time asleep at the last sleep noticed.
    last: Duration,
    /// The sleeps the clocks did not count.
    notices: Notices,
}

impl Sleeps {
    fn new(asleep: Duration) -> Sleeps {
        Sleeps {
            first: asleep,
            last: asleep,
            notices: Notices::new(),
        }
    }

    fn read(&mut self, asleep: Duration, now: Duration) -> Duration {
        if asleep.saturating_sub(self.last) >= NOISE {
            self.last = asleep;
            self.notices.forget();
        }
        self.last - self.first + self.notices.total(now)
    }

    /// logind's word that the PC is about to sleep, or that it woke.
    fn notice(&mut self, sleeping: bool, asleep: Duration, now: Duration) {
        self.read(asleep, now);
        if sleeping {
            self.notices.begin(now);
        } else {
            self.notices.end(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn only_sleeps_after_the_first_reading_count_and_they_add_up() {
        let mut sleeps = Sleeps::new(ms(3_600_000));
        assert_eq!(sleeps.read(ms(3_600_000), ms(0)), Duration::ZERO);
        assert_eq!(sleeps.read(ms(3_660_000), ms(0)), ms(60_000));
        assert_eq!(sleeps.read(ms(3_660_000), ms(0)), ms(60_000));
        assert_eq!(sleeps.read(ms(3_667_000), ms(0)), ms(67_000));
    }

    #[test]
    fn the_reading_error_never_shows() {
        let mut sleeps = Sleeps::new(ms(1000));
        for asleep in [1009, 995, 1010, 991] {
            assert_eq!(sleeps.read(ms(asleep), ms(0)), Duration::ZERO);
        }
        assert_eq!(sleeps.read(ms(3000), ms(0)), ms(2000));
        assert_eq!(sleeps.read(ms(2991), ms(0)), ms(2000));
        assert_eq!(sleeps.read(ms(3009), ms(0)), ms(2000));
    }

    #[test]
    fn a_reading_the_thread_was_paused_in_is_taken_again() {
        // Asleep for 500 ms in all; paused for 2 s in the first reading.
        let mut awake = [ms(100), ms(2100), ms(2100), ms(2101)].into_iter();
        let mut all = [ms(600), ms(2601)].into_iter();
        assert_eq!(asleep(|| awake.next().unwrap(), || all.next().unwrap()), ms(500));
    }

    #[test]
    fn a_suspend_to_idle_the_clocks_miss_counts_from_the_notices() {
        // As measured: frozen for 12 s, the notice of the wake 0.7 s after it.
        let mut sleeps = Sleeps::new(ms(0));
        sleeps.notice(true, ms(0), ms(2_000));
        assert_eq!(sleeps.read(ms(0), ms(3_000)), Duration::ZERO);
        assert_eq!(sleeps.read(ms(0), ms(15_400)), ms(13_400));
        sleeps.notice(false, ms(0), ms(16_100));
        assert_eq!(sleeps.read(ms(0), ms(17_000)), ms(13_400));
    }

    #[test]
    fn a_sleep_both_tell_of_counts_once() {
        let mut sleeps = Sleeps::new(ms(0));
        sleeps.notice(true, ms(0), ms(2_000));
        assert_eq!(sleeps.read(ms(13_600), ms(17_300)), ms(13_600));
        sleeps.notice(false, ms(13_600), ms(18_000));
        assert_eq!(sleeps.read(ms(13_600), ms(40_000)), ms(13_600));
        // Nothing read between the wake and its notice.
        sleeps.notice(true, ms(13_600), ms(50_000));
        sleeps.notice(false, ms(18_600), ms(56_000));
        assert_eq!(sleeps.read(ms(18_600), ms(90_000)), ms(18_600));
    }
}
