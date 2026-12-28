//! Rate and channel conversion for the bridge, the recording's follower and the event sounds: a
//! windowed sinc read at a fractional position (compatibility research R9), which serves both a
//! device rate change (48 ↔ 44.1 kHz) and the rate followers' ±1000 ppm, and the map from the
//! input's channels to the output's.

use std::f32::consts::FRAC_1_SQRT_2;
use std::f64::consts::TAU;

use crate::layout::Layout;

/// −3 dB, for the channels mixed into both sides or into their side.
const MINUS_3_DB: f32 = FRAC_1_SQRT_2;

/// The rate and the channels of a device stream (samples are interleaved `f32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub channels: u16,
    /// Where each channel is heard.
    pub layout: Layout,
}

impl Format {
    /// A format whose channels are in the standard layout of their count.
    pub const fn standard(rate: u32, channels: u16) -> Self {
        Self {
            rate,
            channels,
            layout: Layout::standard(channels),
        }
    }

    /// The format with a rate and a channel to work with, when a device names none.
    pub(crate) fn or_least(self) -> Self {
        if self.channels == 0 {
            return Self::standard(self.rate.max(1), 1);
        }
        Self {
            rate: self.rate.max(1),
            ..self
        }
    }
}

/// Zero crossings of the filter on both sides together, when the output is not slower; a slower
/// output makes it longer by the ratio.
const TAPS: f64 = 24.0;
/// Rows of the filter's table per input frame; the values between two rows are linear.
const PHASES: usize = 256;
/// The Kaiser window's shape: what the filter stops stays under −64 dB.
const BETA: f64 = 6.2;
/// From the last frequency kept to the first one stopped, over the slower of the two rates.
const TRANSITION: f64 = 0.17;

/// The modified Bessel function of order 0, for the Kaiser window.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

/// Reads interleaved frames at fractional positions, from one rate to another: a sinc in a Kaiser
/// window that stops everything above half of the slower rate (compatibility research R9). At the
/// same rate, for the rate followers' ±1000 ppm, it only delays: a whole position gives the
/// frame there.
#[derive(Debug, Clone)]
pub struct Resampler {
    /// Input frames read for one output frame, even.
    taps: usize,
    /// `PHASES` + 1 rows of `taps` factors, each row adding up to 1.
    table: Vec<f32>,
}

impl Resampler {
    /// Makes the filter's table: not for an audio thread.
    pub fn new(input_rate: u32, output_rate: u32) -> Self {
        let (input, output) = (f64::from(input_rate.max(1)), f64::from(output_rate.max(1)));
        let slower = (output / input).min(1.0);
        let taps = 2 * (TAPS / 2.0 / slower).ceil() as usize;
        let half = (taps / 2) as f64;
        // In cycles per input frame.
        let cutoff = if input_rate == output_rate {
            0.5
        } else {
            slower * (0.5 - TRANSITION / 2.0)
        };
        let factor = |x: f64| {
            let window = bessel_i0(BETA * (1.0 - (x / half).powi(2)).max(0.0).sqrt());
            let angle = TAU * cutoff * x;
            let sinc = if x == 0.0 { 1.0 } else { angle.sin() / angle };
            sinc * window
        };
        let mut table = Vec::with_capacity((PHASES + 1) * taps);
        let mut row = vec![0.0f64; taps];
        for phase in 0..=PHASES {
            let t = phase as f64 / PHASES as f64;
            for (tap, value) in row.iter_mut().enumerate() {
                *value = factor(tap as f64 - (half - 1.0) - t);
            }
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|value| (value / sum) as f32));
        }
        Self { taps, table }
    }

    /// Frames read before the one at the position.
    pub fn before(&self) -> usize {
        self.taps / 2 - 1
    }

    /// Frames read after the one at the position: the delay the filter adds.
    pub fn after(&self) -> usize {
        self.taps / 2
    }

    /// Writes into `out` (one frame of `channels` samples) the frame at the fractional frame
    /// `position` of the interleaved `samples`. The frames around it must be present:
    /// `before ≤ position` and `position + after < frames`. Takes no memory.
    pub fn read(&self, samples: &[f32], channels: usize, position: f64, out: &mut [f32]) {
        let index = position.floor() as usize;
        let phase = (position - index as f64) * PHASES as f64;
        let row = (phase as usize).min(PHASES - 1);
        let t = (phase - row as f64) as f32;
        let (low, high) = self.table[row * self.taps..(row + 2) * self.taps].split_at(self.taps);
        let start = (index - self.before()) * channels;
        let frames = samples[start..start + self.taps * channels].chunks_exact(channels);
        let out = &mut out[..channels];
        out.fill(0.0);
        for ((frame, &a), &b) in frames.zip(low).zip(high) {
            let factor = a + (b - a) * t;
            for (sum, &sample) in out.iter_mut().zip(frame) {
                *sum += sample * factor;
            }
        }
    }
}

/// How one input frame becomes one output frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelMap {
    input: usize,
    output: usize,
}

impl ChannelMap {
    pub fn new(input: u16, output: u16) -> Self {
        Self {
            input: usize::from(input.max(1)),
            output: usize::from(output.max(1)),
        }
    }

    /// Maps one `input` frame to one `output` frame: mono to every output channel; up to the
    /// output's count, each input channel to the same output channel (stereo to 0 and 1) and the
    /// others silent; more input channels than the output's mixed down to stereo (channels 0
    /// and 1 kept, center and LFE (2, 3) added at −3 dB to both sides, the rest added at −3 dB
    /// to their side by even/odd index) and clamped to ±1, averaged for a mono output.
    pub fn apply(&self, input: &[f32], output: &mut [f32]) {
        let input = &input[..self.input];
        let output = &mut output[..self.output];
        if self.input == 1 {
            output.fill(input[0]);
        } else if self.input <= self.output {
            output[..self.input].copy_from_slice(input);
            output[self.input..].fill(0.0);
        } else {
            let (left, right) = mix_down(input);
            if self.output == 1 {
                output[0] = (left + right) * 0.5;
            } else {
                output[0] = left;
                output[1] = right;
                output[2..].fill(0.0);
            }
        }
    }
}

/// Stereo from more than two channels in the WAVEFORMATEXTENSIBLE/PipeWire order
/// (FL FR FC LFE …), clamped to ±1.
fn mix_down(input: &[f32]) -> (f32, f32) {
    let (mut left, mut right) = (input[0], input[1]);
    for (index, &sample) in input.iter().enumerate().skip(2) {
        let sample = sample * MINUS_3_DB;
        match index {
            2 | 3 => {
                left += sample;
                right += sample;
            }
            _ if index % 2 == 0 => left += sample,
            _ => right += sample,
        }
    }
    (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMPLITUDE: f64 = 0.5;

    /// The rates of FR-024.
    const RATES: [u32; 4] = [44_100, 48_000, 96_000, 192_000];

    /// Every change from one rate of [`RATES`] to another.
    fn changes() -> impl Iterator<Item = (u32, u32)> {
        let all = RATES.into_iter().flat_map(|from| RATES.map(|to| (from, to)));
        all.filter(|(from, to)| from != to)
    }

    /// A tenth of a second of a sine at `from` Hz, read at `to` Hz.
    fn resampled(tone: f64, from: u32, to: u32) -> Vec<f64> {
        let rate = f64::from(from);
        let input: Vec<f32> = (0..from / 10)
            .map(|n| (AMPLITUDE * (TAU * tone * f64::from(n) / rate).sin()) as f32)
            .collect();
        let resampler = Resampler::new(from, to);
        let step = rate / f64::from(to);
        let mut out = Vec::new();
        let mut position = resampler.before() as f64;
        let mut frame = [0.0f32];
        while position + resampler.after() as f64 + 1.0 < input.len() as f64 {
            resampler.read(&input, 1, position, &mut frame);
            out.push(f64::from(frame[0]));
            position += step;
        }
        out
    }

    /// Frequency from the first to the last rising zero crossing (linearly placed).
    fn frequency(samples: &[f64], rate: f64) -> f64 {
        let crossings: Vec<f64> = samples
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
            .map(|(n, pair)| n as f64 + pair[0] / (pair[0] - pair[1]))
            .collect();
        let periods = (crossings.len() - 1) as f64;
        periods * rate / (crossings[crossings.len() - 1] - crossings[0])
    }

    /// Least-squares fit of `a·sin + b·cos + c` at a known frequency: (level, residual) RMS.
    fn fit(samples: &[f64], frequency: f64, rate: f64) -> (f64, f64) {
        let basis = |n: usize| {
            let phase = TAU * frequency * n as f64 / rate;
            [phase.sin(), phase.cos(), 1.0]
        };
        let mut matrix = [[0.0f64; 3]; 3];
        let mut vector = [0.0f64; 3];
        for (n, &y) in samples.iter().enumerate() {
            let row = basis(n);
            for ((line, total), a) in matrix.iter_mut().zip(&mut vector).zip(row) {
                *total += a * y;
                for (cell, b) in line.iter_mut().zip(row) {
                    *cell += a * b;
                }
            }
        }
        let coefficients = solve(matrix, vector);
        let mut residual = 0.0;
        for (n, &y) in samples.iter().enumerate() {
            let row = basis(n);
            let model: f64 = (0..3).map(|i| coefficients[i] * row[i]).sum();
            residual += (y - model).powi(2);
        }
        let amplitude = coefficients[0].hypot(coefficients[1]);
        let rms = amplitude / 2f64.sqrt();
        (rms, (residual / samples.len() as f64).sqrt())
    }

    /// A 3×3 system by Cramer's rule.
    fn solve(m: [[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
        let det = |m: [[f64; 3]; 3]| {
            m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
        };
        let whole = det(m);
        std::array::from_fn(|column| {
            let mut replaced = m;
            for (row, value) in replaced.iter_mut().zip(v) {
                row[column] = value;
            }
            det(replaced) / whole
        })
    }

    fn db(ratio: f64) -> f64 {
        20.0 * ratio.log10()
    }

    #[test]
    fn a_rate_change_keeps_the_frequency() {
        let out = resampled(1000.0, 48_000, 44_100);
        let measured = frequency(&out, 44_100.0);
        assert!((measured - 1000.0).abs() < 0.01, "{measured} Hz");
    }

    #[test]
    fn a_rate_change_keeps_the_level_up_to_15_khz() {
        for (from, to) in changes() {
            for tone in [100.0, 1000.0, 10_000.0, 15_000.0] {
                let (level, _) = fit(&resampled(tone, from, to), tone, f64::from(to));
                let change = db(level / (AMPLITUDE / 2f64.sqrt()));
                assert!(change.abs() < 0.1, "{tone} Hz, {from} to {to}: {change} dB");
            }
        }
    }

    #[test]
    fn a_rate_change_adds_nothing_louder_than_60_db_below() {
        for (from, to) in changes() {
            // Tones up to half of the input's rate; what the output cannot hold must go away.
            for tone in (1..).map(|n| f64::from(n) * 733.0) {
                if tone >= f64::from(from) / 2.0 {
                    break;
                }
                let out = resampled(tone, from, to);
                let left = if tone < f64::from(to) / 2.0 {
                    fit(&out, tone, f64::from(to)).1
                } else {
                    (out.iter().map(|v| v * v).sum::<f64>() / out.len() as f64).sqrt()
                };
                let left = db(left / (AMPLITUDE / 2f64.sqrt()));
                assert!(left < -60.0, "{tone} Hz, {from} to {to}: {left} dB");
            }
        }
    }

    #[test]
    fn the_delay_is_at_most_0_3_ms() {
        for (from, to) in RATES.into_iter().flat_map(|from| RATES.map(|to| (from, to))) {
            let delay = Resampler::new(from, to).after() as f64 * 1000.0 / f64::from(from);
            assert!(delay <= 0.3, "{from} to {to}: {delay} ms");
        }
    }

    #[test]
    fn whole_positions_at_the_same_rate_return_the_samples() {
        let resampler = Resampler::new(48_000, 48_000);
        let samples: Vec<f32> = (0..64u8)
            .flat_map(|n| [f32::from(n % 7) / 7.0, -f32::from(n % 5) / 5.0])
            .collect();
        let mut frame = [0.0f32; 2];
        for index in resampler.before()..64 - resampler.after() {
            resampler.read(&samples, 2, index as f64, &mut frame);
            for (got, want) in frame.iter().zip(&samples[index * 2..]) {
                assert!((got - want).abs() < 1e-6, "{index}: {got} for {want}");
            }
        }
    }

    #[test]
    fn a_level_stays_the_same_at_every_position() {
        for (from, to) in [(48_000, 48_000), (44_100, 48_000), (192_000, 44_100)] {
            let resampler = Resampler::new(from, to);
            let samples = vec![0.5f32; resampler.before() + resampler.after() + 2];
            let mut frame = [0.0f32];
            for n in 0..1000 {
                let position = resampler.before() as f64 + f64::from(n) / 1000.0;
                resampler.read(&samples, 1, position, &mut frame);
                assert!((frame[0] - 0.5).abs() < 1e-6, "{from} to {to}: {}", frame[0]);
            }
        }
    }

    #[test]
    fn mono_goes_to_every_output_channel() {
        let mut out = [9.0f32; 2];
        ChannelMap::new(1, 2).apply(&[0.25], &mut out);
        assert_eq!(out, [0.25, 0.25]);
        let mut out = [9.0f32; 6];
        ChannelMap::new(1, 6).apply(&[-0.5], &mut out);
        assert_eq!(out, [-0.5; 6]);
    }

    #[test]
    fn stereo_goes_to_the_front_pair() {
        let mut out = [9.0f32; 2];
        ChannelMap::new(2, 2).apply(&[0.1, 0.2], &mut out);
        assert_eq!(out, [0.1, 0.2]);
        let mut out = [9.0f32; 6];
        ChannelMap::new(2, 6).apply(&[0.1, 0.2], &mut out);
        assert_eq!(out, [0.1, 0.2, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn surround_center_reaches_both_sides_at_minus_3_db() {
        let mut out = [9.0f32; 2];
        ChannelMap::new(6, 2).apply(&[0.0, 0.0, 0.5, 0.0, 0.0, 0.0], &mut out);
        assert_eq!(out[0], out[1]);
        let change = db(f64::from(out[0]) / 0.5);
        assert!((change + 3.0).abs() < 0.02, "{change} dB");
    }

    #[test]
    fn surround_rears_go_to_their_side() {
        let mut out = [9.0f32; 2];
        ChannelMap::new(6, 2).apply(&[0.0, 0.0, 0.0, 0.0, 0.5, 0.0], &mut out);
        assert!(out[0] > 0.35 && out[1] == 0.0);
        ChannelMap::new(6, 2).apply(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.5], &mut out);
        assert!(out[0] == 0.0 && out[1] > 0.35);
    }

    #[test]
    fn mix_down_is_clamped() {
        let mut out = [9.0f32; 2];
        ChannelMap::new(6, 2).apply(&[1.0, -1.0, 0.0, 0.0, 1.0, -1.0], &mut out);
        assert_eq!(out, [1.0, -1.0]);
    }

    #[test]
    fn surround_to_mono_averages_the_sides() {
        let mut out = [9.0f32; 1];
        ChannelMap::new(6, 1).apply(&[0.4, 0.2, 0.0, 0.0, 0.0, 0.0], &mut out);
        assert!((out[0] - 0.3).abs() < 1e-6);
    }
}
