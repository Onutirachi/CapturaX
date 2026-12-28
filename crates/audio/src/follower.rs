//! The recording's rate follower (recording research R2, contracts/record.md "crates/audio
//! additions"): fits an audio source's real rate to the monotonic clock from the capture times
//! of its packets and resamples it to 48 kHz stereo, stamped continuously from the first packet.
//! AAC counts samples, so without this a device's clock drift would pull its track away from the
//! video (a card 20 ppm fast is 72 ms ahead after an hour).
//!
//! The clock part ([`Clock`]) keeps the read position of the next output frame on the input
//! frame captured at that output frame's time: a slow PI loop over the error between the two,
//! low-passed against the jitter of the capture times. The samples go through the bridge's
//! resampler (`resample.rs`) and channel matrix (`layout.rs`).

use crate::layout::Matrix;
use crate::resample::{Format, Resampler};

/// The output rate.
pub const OUTPUT_RATE: u32 = 48_000;
/// The output channels.
pub const OUTPUT_CHANNELS: u16 = 2;
/// The rate correction never goes beyond ±1000 ppm.
const MAX_CORRECTION: f64 = 0.001;
/// An error past this (a disconnected input, a stall, a clock jump) restarts the stamping, in s.
const GAP_SECONDS: f64 = 0.1;
/// The error's low-pass time constant, in s: averages out the capture times' jitter.
const FILTER_SECONDS: f64 = 10.0;
/// The loop's natural frequency in rad/s (critically damped): an error is corrected in about a
/// minute, and a 20 ppm drift never gets 1 ms away.
const LOOP_OMEGA: f64 = 0.015;
const KP: f64 = 2.0 * LOOP_OMEGA;
const KI: f64 = LOOP_OMEGA * LOOP_OMEGA;

const NS: f64 = 1e9;

/// What a packet gives: the output frames to make and where they are read.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Packet {
    /// The stamping restarted at this packet (first packet or a gap).
    restart: bool,
    /// Output frames to make.
    count: usize,
    /// Input frame (from the stamping's start) of the first output frame.
    first: f64,
    /// Input frames per output frame.
    step: f64,
    /// The first output frame's time, ns on the monotonic clock.
    pts: u64,
}

/// The follower's timing, without samples.
#[derive(Debug, Clone)]
struct Clock {
    /// Nominal input rate.
    rate: f64,
    /// Input frames the resampler reads after the position.
    after: usize,
    /// The first input frame's capture time since the last restart; none before the first packet.
    start: Option<u64>,
    /// Input frames received since the start.
    received: u64,
    /// Input frame (from the start) the next output frame reads.
    position: f64,
    /// Output frames made since the start.
    produced: u64,
    /// The low-passed error, in s.
    filtered: f64,
    /// Its integral, in s².
    integral: f64,
    /// Read rate around 1: the input's real rate over its nominal one.
    ratio: f64,
}

impl Clock {
    fn new(rate: u32, after: usize) -> Self {
        Self {
            rate: f64::from(rate.max(1)),
            after,
            start: None,
            received: 0,
            position: 0.0,
            produced: 0,
            filtered: 0.0,
            integral: 0.0,
            ratio: 1.0,
        }
    }

    /// The time of output frame `n` since the start, in s.
    fn output_time(n: u64) -> f64 {
        n as f64 / f64::from(OUTPUT_RATE)
    }

    /// `frames` input frames, the first captured at `captured` (ns).
    fn packet(&mut self, frames: usize, captured: u64) -> Packet {
        let restart = match self.start {
            None => true,
            Some(start) => {
                // Where this packet's first frame should be, by the stamping's own time.
                let expected = start as f64 + self.received as f64 / (self.rate * self.ratio) * NS;
                ((captured as f64 - expected) / NS).abs() > GAP_SECONDS
            }
        };
        if restart {
            self.start = Some(captured);
            self.received = 0;
            self.position = 0.0;
            self.produced = 0;
            self.filtered = 0.0;
        }
        let start = self.start.unwrap_or(captured);
        let first_frame = self.received;
        self.received += frames as u64;

        // Output frames the resampler has the frames for: position < received − after.
        let step = self.rate / f64::from(OUTPUT_RATE) * self.ratio;
        let limit = self.received as f64 - self.after as f64;
        let mut count = if limit > self.position {
            ((limit - self.position) / step).ceil() as usize
        } else {
            0
        };
        // Rounded, the last one may land on the limit itself.
        while count > 0 && self.position + (count - 1) as f64 * step >= limit {
            count -= 1;
        }
        let packet = Packet {
            restart,
            count,
            first: self.position,
            step,
            pts: start + (Self::output_time(self.produced) * NS).round() as u64,
        };
        self.position += count as f64 * step;
        self.produced += count as u64;

        // The error: the frame read next against the frame captured at the next output's time
        // (extrapolated from this packet at the nominal rate). Positive reads ahead.
        let output_at = start as f64 / NS + Self::output_time(self.produced);
        let due = first_frame as f64 + (output_at - captured as f64 / NS) * self.rate;
        let error = (self.position - due) / self.rate;
        let dt = frames as f64 / self.rate;
        self.filtered += (dt / FILTER_SECONDS).min(1.0) * (error - self.filtered);
        self.integral = (self.integral + self.filtered * dt).clamp(-MAX_CORRECTION / KI, MAX_CORRECTION / KI);
        let correction = -(KP * self.filtered + KI * self.integral);
        self.ratio = 1.0 + correction.clamp(-MAX_CORRECTION, MAX_CORRECTION);
        packet
    }
}

/// Fits a source's real rate to the monotonic clock and resamples it to 48 kHz stereo `f32`
/// (research R2). Pure: tested with synthetic drift and jitter.
pub struct Follower {
    input: Format,
    matrix: Matrix,
    resampler: Resampler,
    clock: Clock,
    /// Stereo input frames, interleaved; frame 0 is input frame `base` from the start.
    history: Vec<f32>,
    base: i64,
    stereo: [f32; 2],
}

impl Follower {
    pub fn new(input: Format) -> Follower {
        let input = input.or_least();
        let resampler = Resampler::new(input.rate, OUTPUT_RATE);
        Follower {
            input,
            matrix: Matrix::new(input, Format::standard(OUTPUT_RATE, OUTPUT_CHANNELS)),
            clock: Clock::new(input.rate, resampler.after()),
            resampler,
            history: Vec::new(),
            base: 0,
            stereo: [0.0; 2],
        }
    }

    /// The input format.
    pub fn input(&self) -> Format {
        self.input
    }

    /// Takes interleaved input samples whose first frame was captured at `captured_ns` (ns on
    /// the monotonic clock) and appends the output frames they complete to `out` (48 kHz stereo,
    /// interleaved). Returns the first appended frame's time (ns on the monotonic clock), none
    /// when nothing was appended. The times are continuous from the first packet; after a gap
    /// they start again at the packet that ends it.
    pub fn push(&mut self, samples: &[f32], captured_ns: u64, out: &mut Vec<f32>) -> Option<u64> {
        let channels = usize::from(self.input.channels);
        let frames = samples.len() / channels;
        if frames == 0 {
            return None;
        }
        let packet = self.clock.packet(frames, captured_ns);
        let before = self.resampler.before();
        if packet.restart {
            // The frames before the first are the first again, for the resampler.
            self.history.clear();
            self.matrix.apply(&samples[..channels], &mut self.stereo);
            for _ in 0..before {
                self.history.extend_from_slice(&self.stereo);
            }
            self.base = -(before as i64);
        }
        for frame in samples.chunks_exact(channels) {
            self.matrix.apply(frame, &mut self.stereo);
            self.history.extend_from_slice(&self.stereo);
        }
        out.reserve(packet.count * 2);
        let mut frame = [0.0f32; 2];
        for n in 0..packet.count {
            let position = packet.first + n as f64 * packet.step - self.base as f64;
            self.resampler.read(&self.history, 2, position, &mut frame);
            out.extend_from_slice(&frame);
        }
        // Keep from the first frame the next position reads.
        let keep_from = (self.clock.position.floor() as i64 - before as i64 - self.base).max(0) as usize;
        let keep_from = keep_from.min(self.history.len() / 2);
        self.history.drain(..keep_from * 2);
        self.base += keep_from as i64;
        (packet.count > 0).then_some(packet.pts)
    }

    /// The read rate: the input's real rate over its nominal one (stats).
    pub fn ratio(&self) -> f64 {
        self.clock.ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::layout::Speaker::{BackLeft, BackRight, FrontLeft, FrontRight};

    const RATE: u32 = 48_000;
    /// 10 ms packets, as WASAPI's shared mode gives.
    const PACKET: usize = 480;
    /// Input frames the resampler reads after the position at the same rate.
    const AFTER: usize = 12;

    /// A uniform number in [−1, 1) from a fixed sequence.
    struct Noise(u64);

    impl Noise {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        }
    }

    /// Runs `seconds` of packets from a source whose real rate is `ppm` off its nominal 48 kHz,
    /// captured from 5 s on the clock with `jitter_ms` of uniform jitter. Calls `each` with the
    /// clock and the sync error (s): the capture time of the frame read next minus the next
    /// output frame's time.
    fn simulate(seconds: f64, ppm: f64, jitter_ms: f64, mut each: impl FnMut(&Clock, f64)) {
        let real = f64::from(RATE) * (1.0 + ppm * 1e-6);
        let mut clock = Clock::new(RATE, AFTER);
        let mut noise = Noise(7);
        let packets = (seconds * f64::from(RATE) / PACKET as f64) as u64;
        for k in 0..packets {
            let first = k * PACKET as u64;
            let true_time = 5.0 + first as f64 / real;
            let captured = ((true_time + noise.next() * jitter_ms / 1000.0) * NS) as u64;
            clock.packet(PACKET, captured);
            let start = clock.start.unwrap() as f64 / NS;
            let read_at = 5.0 + clock.position / real;
            let output_at = start + Clock::output_time(clock.produced);
            each(&clock, read_at - output_at);
        }
    }

    #[test]
    fn twenty_ppm_fast_for_an_hour_stays_within_a_millisecond() {
        let mut worst: f64 = 0.0;
        let mut last_ratio = 0.0;
        simulate(3600.0, 20.0, 0.0, |clock, error| {
            worst = worst.max(error.abs());
            last_ratio = clock.ratio;
        });
        assert!(worst < 0.001, "{:.3} ms", worst * 1000.0);
        assert!(((last_ratio - 1.0) * 1e6 - 20.0).abs() < 0.5, "{last_ratio}");
    }

    #[test]
    fn slow_sources_are_followed_too() {
        // 300 ppm slow is far beyond real devices; it still settles.
        let mut last = 0.0;
        simulate(1800.0, -300.0, 2.0, |_, error| last = error.abs());
        assert!(last < 0.001, "{:.3} ms", last * 1000.0);
    }

    #[test]
    fn jitter_barely_moves_the_ratio() {
        let mut worst: f64 = 0.0;
        let mut sync: f64 = 0.0;
        simulate(1800.0, 0.0, 2.0, |clock, error| {
            worst = worst.max((clock.ratio - 1.0).abs());
            sync = sync.max(error.abs());
        });
        assert!(worst * 1e6 <= 5.0, "{:.2} ppm", worst * 1e6);
        assert!(sync < 0.001, "{:.3} ms", sync * 1000.0);
        // With drift as well, after it settles.
        let mut worst: f64 = 0.0;
        let mut seconds = 0.0;
        simulate(1800.0, 20.0, 2.0, |clock, _| {
            seconds += PACKET as f64 / f64::from(RATE);
            if seconds > 600.0 {
                worst = worst.max(((clock.ratio - 1.0) * 1e6 - 20.0).abs());
            }
        });
        assert!(worst <= 5.0, "{worst:.2} ppm");
    }

    /// A rounding once put the last output frame of a packet on the first input frame the resampler has
    /// not the frames for, about once in 30 hours: reading it went past the history's end.
    #[test]
    fn no_output_frame_reads_past_the_input_received() {
        // 3 ms packets: the first such rounding comes at the 1 676 567th (83 minutes).
        let packet = 144;
        let mut noise = Noise(7);
        let mut clock = Clock::new(RATE, AFTER);
        let real = f64::from(RATE) * (1.0 + 20e-6);
        for k in 0..1_700_000 {
            let captured = 5.0 + (k * packet) as f64 / real + noise.next() * 0.0005;
            let made = clock.packet(packet as usize, (captured * NS) as u64);
            let last = made.first + made.count.saturating_sub(1) as f64 * made.step;
            let limit = clock.received as f64 - AFTER as f64;
            assert!(made.count == 0 || last < limit, "packet {k}: {last} of {limit}");
        }
    }

    /// A packet of `frames` stereo frames whose left channel counts frames from `from`.
    fn counting(from: usize, frames: usize) -> Vec<f32> {
        (from..from + frames).flat_map(|n| [n as f32, 0.5]).collect()
    }

    #[test]
    fn the_output_is_continuous_and_stamped_from_the_first_packet() {
        let format = Format::standard(RATE, 2);
        let mut follower = Follower::new(format);
        let mut out = Vec::new();
        let start = 1_000_000_000u64;
        let mut stamps = Vec::new();
        for k in 0..100 {
            let captured = start + k * 10_000_000;
            let before = out.len();
            if let Some(pts) = follower.push(&counting(k as usize * PACKET, PACKET), captured, &mut out) {
                stamps.push((pts, before / 2));
            }
        }
        assert_eq!(stamps[0], (start, 0));
        // Each packet's stamp is the first one plus its frames at 48 kHz.
        for &(pts, frame) in &stamps {
            let expected = start + (frame as f64 * NS / 48_000.0).round() as u64;
            assert_eq!(pts, expected);
        }
        // Same rate, no drift: the samples come out as they went in.
        let left: Vec<f32> = out.as_chunks::<2>().0.iter().map(|f| f[0]).collect();
        assert!(left.iter().enumerate().all(|(n, &v)| (v - n as f32).abs() < 1e-3));
        assert!(out.as_chunks::<2>().0.iter().all(|f| f[1] == 0.5));
        assert_eq!(left.len(), 100 * PACKET - AFTER);
    }

    #[test]
    fn a_gap_restarts_the_stamping() {
        let format = Format::standard(RATE, 1);
        let mut follower = Follower::new(format);
        let mut out = Vec::new();
        let mono = vec![0.25f32; PACKET];
        for k in 0..50u64 {
            follower.push(&mono, k * 10_000_000, &mut out);
        }
        // Half a second without packets.
        let resumed = 1_000_000_000u64;
        let pts = follower.push(&mono, resumed, &mut out);
        assert_eq!(pts, Some(resumed));
        let next = follower.push(&mono, resumed + 10_000_000, &mut out);
        let made = (PACKET - AFTER) as f64;
        assert_eq!(next, Some(resumed + (made * NS / 48_000.0).round() as u64));
        // Mono goes to both sides.
        assert!(out.iter().all(|&s| (s - 0.25).abs() < 1e-6));
    }

    #[test]
    fn another_rate_comes_out_at_48_khz() {
        let format = Format::standard(44_100, 2);
        let mut follower = Follower::new(format);
        let mut out = Vec::new();
        let packet = vec![0.0f32; 441 * 2];
        for k in 0..100u64 {
            follower.push(&packet, k * 10_000_000, &mut out);
        }
        // One second in, one second out, less the resampler's frames.
        let frames = out.len() / 2;
        assert!((47_985..=48_000).contains(&frames), "{frames}");
    }

    #[test]
    fn surround_is_recorded_on_its_side() {
        // Four channels with sound only in the third: the back left one, or the front right by its position.
        let standard = Format::standard(RATE, 4);
        let layout = Layout::new(4, [BackLeft, BackRight, FrontRight, FrontLeft]);
        for (input, heard, silent) in [(standard, 0, 1), (Format { layout, ..standard }, 1, 0)] {
            let mut follower = Follower::new(input);
            let mut out = Vec::new();
            follower.push(&[0.0, 0.0, 1.0, 0.0].repeat(PACKET), 0, &mut out);
            let (frames, _) = out.as_chunks::<2>();
            assert!(!frames.is_empty());
            assert!(frames.iter().all(|f| f[heard] > 0.4 && f[silent] == 0.0), "{input:?}");
        }
    }
}
