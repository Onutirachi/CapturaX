//! Whether the encoder keeps up (compatibility FR-008): the frames lost before it, over the last
//! 10 s.

use std::collections::VecDeque;
use std::time::Duration;

/// How far back the losses count; nothing is told before the recording or the live is this old.
const WINDOW: Duration = Duration::from_secs(10);
/// Told when more than one frame in this many is lost: 5 %.
const ONE_IN: u64 = 20;

/// The video input's counts since the start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Frames {
    /// Given to the encoder's queue, the lost ones included.
    pub pushed: u64,
    /// Dropped from that queue: the encoder was too slow.
    pub lost: u64,
}

/// The window over [`Frames`], one per recording or live pipeline.
#[derive(Debug)]
pub struct Overload {
    /// The counts at each sampling, oldest first: the first is the window's start.
    samples: VecDeque<(Duration, Frames)>,
    told: bool,
}

impl Default for Overload {
    fn default() -> Self {
        Self {
            samples: VecDeque::from([(Duration::ZERO, Frames::default())]),
            told: false,
        }
    }
}

impl Overload {
    /// The counts `at` this time since the start; true once, when over 5 % of a full window's
    /// frames are lost.
    pub fn sample(&mut self, at: Duration, frames: Frames) -> bool {
        if self.told {
            return false;
        }
        self.samples.push_back((at, frames));
        // The window starts at the newest sampling that is old enough.
        while self
            .samples
            .get(1)
            .is_some_and(|(second, _)| at.saturating_sub(*second) >= WINDOW)
        {
            self.samples.pop_front();
        }
        let (start, before) = self.samples[0];
        let pushed = frames.pushed.saturating_sub(before.pushed);
        let lost = frames.lost.saturating_sub(before.lost);
        self.told = at.saturating_sub(start) >= WINDOW && lost * ONE_IN > pushed;
        self.told
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seconds at which it is told, sampled each second at 60 fps with `lost(second)` frames
    /// lost in that second.
    fn told(seconds: u64, lost: impl Fn(u64) -> u64) -> Vec<u64> {
        let (mut overload, mut frames) = (Overload::default(), Frames::default());
        (1..=seconds)
            .filter(|&second| {
                frames.pushed += 60;
                frames.lost += lost(second);
                overload.sample(Duration::from_secs(second), frames)
            })
            .collect()
    }

    #[test]
    fn a_lasting_overload_is_told_once() {
        // 6 of 60 a second: over 30 of the window's 600 in the 6th second.
        assert_eq!(told(120, |second| if second > 20 { 6 } else { 0 }), [26]);
        // It ends and comes again: still once.
        assert_eq!(told(120, |second| if second % 40 < 20 { 60 } else { 0 }), [10]);
    }

    #[test]
    fn a_short_burst_says_nothing() {
        assert!(told(60, |second| if second == 30 { 30 } else { 0 }).is_empty());
        // Exactly 5 %, for as long as it lasts.
        assert!(told(60, |_| 3).is_empty());
        // Bursts more than a window apart do not add up.
        assert!(told(60, |second| if second % 11 == 0 { 30 } else { 0 }).is_empty());
    }

    #[test]
    fn the_first_ten_seconds_say_nothing() {
        assert!(told(9, |_| 60).is_empty());
        assert_eq!(told(20, |_| 60), [10]);
    }

    #[test]
    fn no_frames_say_nothing() {
        let mut overload = Overload::default();
        assert!(!(1..60).any(|second| overload.sample(Duration::from_secs(second), Frames::default())));
    }
}
