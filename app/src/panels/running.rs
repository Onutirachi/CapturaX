//! The pipeline the recording and the live run, one shape for both (code structure T037,
//! research R2): the `Recorder` with the number its events carry, and with `--stats`
//! the `[record]` or `[live]` line's plan and clock (contracts/stats.md of both specs).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use record::pipeline::{Plan, RecordError, RecordEvent, Recorder};

use crate::stats::{PipelineClock, PipelinePlan, PipelineSample};

/// The `Recorder` that runs: events of one already gone are left out by their number.
pub struct Running {
    serial: u64,
    recorder: Recorder,
    /// With `--stats`: the line's plan, and its clock once the recording or the live runs.
    stats: Option<(PipelinePlan, Option<PipelineClock>)>,
    /// The audio taps' follower ratios (`f64` bits), with their source's number in the plan: put
    /// in by the audio inputs' executor as it starts them (services/pipelines.rs).
    ratios: Vec<(usize, Arc<AtomicU64>)>,
}

/// Whether a stats line is due (`Running::stats_due`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// No line: no `--stats`, or the recording or live does not run (its clock starts again).
    Off,
    /// The next line is due then.
    At(Instant),
    /// A line is due now, with this many sources' ratios.
    Now { tracks: usize },
}

impl Running {
    /// Builds the pipeline of `plan` (`src`: `device`, `screen`, `window` or `portal`); its
    /// events go to `on_event`.
    pub fn start(
        serial: u64,
        plan: Plan,
        src: &'static str,
        stats: bool,
        on_event: impl Fn(RecordEvent) + Send + Sync + 'static,
    ) -> Result<Self, RecordError> {
        let stats = stats.then(|| (PipelinePlan::new(src, &plan), None));
        Ok(Self {
            serial,
            recorder: Recorder::start(plan, on_event)?,
            stats,
            ratios: Vec::new(),
        })
    }

    pub fn serial(&self) -> u64 {
        self.serial
    }

    pub fn recorder(&self) -> &Recorder {
        &self.recorder
    }

    /// The audio tap of source `index` reads its follower ratio into `ratio`.
    pub fn add_ratio(&mut self, index: usize, ratio: Arc<AtomicU64>) {
        self.ratios.push((index, ratio));
    }

    /// The audio taps were let go: no ratio until new ones start.
    pub fn clear_ratios(&mut self) {
        self.ratios.clear();
    }

    /// Each of `tracks` sources' ratio; None for one with no tap.
    pub fn ratios(&self, tracks: usize) -> Vec<Option<f64>> {
        let mut ratios = vec![None; tracks];
        for (index, ratio) in &self.ratios {
            if let Some(slot) = ratios.get_mut(*index) {
                *slot = Some(f64::from_bits(ratio.load(Ordering::Relaxed)));
            }
        }
        ratios
    }

    /// Whether the line is due at `now`; `elapsed` is the recording's or the live's time, None
    /// while it does not run. The clock starts at the first call that runs.
    pub fn stats_due(&mut self, now: Instant, elapsed: Option<Duration>) -> Due {
        due(&mut self.stats, now, elapsed)
    }

    /// The line, printed, of what was measured at `now`: the recording's or the live's time, the
    /// video tap's drops, each source's ratio and the live's server (None: a recording);
    /// when the next one is due.
    pub fn print_stats(
        &mut self,
        now: Instant,
        elapsed: Duration,
        tapdrop: u64,
        ratios: Vec<Option<f64>>,
        server: Option<::live::server::ServerStats>,
    ) -> Option<Instant> {
        let sample = PipelineSample {
            elapsed,
            recorder: self.recorder.stats(),
            tapdrop,
            ratios,
            server,
        };
        let (plan, clock) = self.stats.as_mut()?;
        let clock = clock.as_mut()?;
        crate::render::print_stats(&clock.line(now, plan, &sample));
        Some(clock.next())
    }
}

/// [`Running::stats_due`] on the line's plan and clock.
fn due(stats: &mut Option<(PipelinePlan, Option<PipelineClock>)>, now: Instant, elapsed: Option<Duration>) -> Due {
    let Some((plan, clock)) = stats.as_mut() else {
        return Due::Off;
    };
    if elapsed.is_none() {
        *clock = None;
        return Due::Off;
    }
    let clock = clock.get_or_insert_with(|| PipelineClock::new(now));
    if clock.due(now) {
        Due::Now {
            tracks: plan.tracks.len(),
        }
    } else {
        Due::At(clock.next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::RECORD_PERIOD;

    fn plan(tracks: usize) -> PipelinePlan {
        PipelinePlan {
            src: "device",
            enc: "nvh264enc",
            width: 1920,
            height: 1080,
            fps: 60,
            kbps: 12000,
            tracks: (0..tracks).map(|i| format!("track {i}")).collect(),
        }
    }

    #[test]
    fn without_stats_no_line_is_due() {
        let now = Instant::now();
        assert_eq!(due(&mut None, now, Some(Duration::ZERO)), Due::Off);
    }

    #[test]
    fn the_clock_starts_when_it_runs_and_again_after_a_stop() {
        let start = Instant::now();
        let mut stats = Some((plan(2), None));
        // Not running yet: no clock.
        assert_eq!(due(&mut stats, start, None), Due::Off);
        assert!(stats.as_ref().unwrap().1.is_none());
        // Runs: the first line one period later.
        assert_eq!(
            due(&mut stats, start, Some(Duration::ZERO)),
            Due::At(start + RECORD_PERIOD)
        );
        assert_eq!(
            due(&mut stats, start + RECORD_PERIOD, Some(RECORD_PERIOD)),
            Due::Now { tracks: 2 }
        );
        // Stopped, then runs again: its clock starts over.
        let later = start + RECORD_PERIOD * 3;
        assert_eq!(due(&mut stats, later, None), Due::Off);
        assert_eq!(
            due(&mut stats, later, Some(Duration::ZERO)),
            Due::At(later + RECORD_PERIOD)
        );
    }
}
