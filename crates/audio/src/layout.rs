//! Where each channel of a stream is heard (compatibility research R9): the speaker positions
//! beside a [`Format`], in the stream's own order, and the [`Matrix`] from one layout to another.

use std::f32::consts::FRAC_1_SQRT_2;

use crate::resample::Format;

/// The place of one channel, in the terms both systems share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Speaker {
    /// The system names no place for the channel.
    Unknown,
    /// The only channel of a stream.
    Mono,
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    BackLeft,
    BackRight,
    FrontLeftOfCenter,
    FrontRightOfCenter,
    BackCenter,
    SideLeft,
    SideRight,
    TopCenter,
    TopFrontLeft,
    TopFrontCenter,
    TopFrontRight,
    TopBackLeft,
    TopBackCenter,
    TopBackRight,
}

use Speaker::*;

/// The speakers of a Windows channel mask (`SPEAKER_*`), from its lowest bit; the channels of
/// such a stream follow this order.
const MASK: [Speaker; 18] = [
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    BackLeft,
    BackRight,
    FrontLeftOfCenter,
    FrontRightOfCenter,
    BackCenter,
    SideLeft,
    SideRight,
    TopCenter,
    TopFrontLeft,
    TopFrontCenter,
    TopFrontRight,
    TopBackLeft,
    TopBackCenter,
    TopBackRight,
];

/// Channels whose place is kept; those after them are [`Speaker::Unknown`].
const PLACES: usize = 16;

/// The speaker of each channel of a stream, in the stream's order. A plain value: it travels
/// with every packet on the audio threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Layout([Speaker; PLACES]);

impl Layout {
    /// The usual layout of a channel count, for a stream without positions, in the Windows
    /// order: 3 and 5 channels are taken as having no low-frequency one, since that one would be
    /// left out of stereo. Above 7.1 the further channels have no place.
    pub const fn standard(channels: u16) -> Self {
        let speakers: &[Speaker] = match channels {
            0 => &[],
            1 => &[Mono],
            2 => &[FrontLeft, FrontRight],
            3 => &[FrontLeft, FrontRight, FrontCenter],
            4 => &[FrontLeft, FrontRight, BackLeft, BackRight],
            5 => &[FrontLeft, FrontRight, FrontCenter, BackLeft, BackRight],
            6 => &[FrontLeft, FrontRight, FrontCenter, LowFrequency, BackLeft, BackRight],
            7 => &[
                FrontLeft,
                FrontRight,
                FrontCenter,
                LowFrequency,
                BackCenter,
                SideLeft,
                SideRight,
            ],
            _ => &[
                FrontLeft,
                FrontRight,
                FrontCenter,
                LowFrequency,
                BackLeft,
                BackRight,
                SideLeft,
                SideRight,
            ],
        };
        let mut places = [Unknown; PLACES];
        let mut channel = 0;
        while channel < speakers.len() {
            places[channel] = speakers[channel];
            channel += 1;
        }
        Self(places)
    }

    /// The layout of a stream of `channels` channels whose speakers the system names, in order.
    /// One channel is always [`Speaker::Mono`], whatever its name; when no channel has a place,
    /// the layout is the standard one.
    pub fn new(channels: u16, speakers: impl IntoIterator<Item = Speaker>) -> Self {
        let mut places = [Unknown; PLACES];
        for (place, speaker) in places.iter_mut().zip(speakers.into_iter().take(channels.into())) {
            *place = speaker;
        }
        if channels == 1 || places == [Unknown; PLACES] {
            return Self::standard(channels);
        }
        Self(places)
    }

    /// The layout of a Windows channel mask: its bits from the lowest, one per channel. Channels
    /// without a bit have no place, bits without a channel are left out.
    pub fn from_mask(channels: u16, mask: u32) -> Self {
        let named = MASK.iter().enumerate().filter(|(bit, _)| mask & (1 << bit) != 0);
        Self::new(channels, named.map(|(_, &speaker)| speaker))
    }

    /// Where the channel of this index is heard.
    pub fn speaker(&self, channel: usize) -> Speaker {
        self.0.get(channel).copied().unwrap_or(Unknown)
    }

    /// The first channel heard at `speaker`.
    fn place(&self, speaker: Speaker) -> Option<usize> {
        self.0.iter().position(|&place| place == speaker)
    }

    fn has(&self, speaker: Speaker) -> bool {
        self.place(speaker).is_some()
    }
}

/// −3 dB, for the channels heard in another speaker than their own (ITU-R BS.775).
const MINUS_3_DB: f32 = FRAC_1_SQRT_2;

impl Speaker {
    /// Where the channel is heard when the output lacks its speaker: the first of these groups the
    /// output has whole. The last one is always the front, which every output has.
    fn stand_ins(self) -> &'static [&'static [Speaker]] {
        match self {
            // No known place, and low frequencies small speakers would only distort.
            Unknown | LowFrequency => &[],
            Mono | FrontCenter | TopCenter => &[&[FrontLeft, FrontRight]],
            FrontLeft | FrontLeftOfCenter | TopFrontLeft => &[&[FrontLeft]],
            FrontRight | FrontRightOfCenter | TopFrontRight => &[&[FrontRight]],
            TopFrontCenter => &[&[FrontCenter], &[FrontLeft, FrontRight]],
            BackLeft => &[&[SideLeft], &[BackCenter], &[FrontLeft]],
            BackRight => &[&[SideRight], &[BackCenter], &[FrontRight]],
            SideLeft => &[&[BackLeft], &[BackCenter], &[FrontLeft]],
            SideRight => &[&[BackRight], &[BackCenter], &[FrontRight]],
            BackCenter => &[&[BackLeft, BackRight], &[SideLeft, SideRight], &[FrontLeft, FrontRight]],
            TopBackLeft => &[&[BackLeft], &[SideLeft], &[FrontLeft]],
            TopBackRight => &[&[BackRight], &[SideRight], &[FrontRight]],
            TopBackCenter => &[
                &[BackCenter],
                &[BackLeft, BackRight],
                &[SideLeft, SideRight],
                &[FrontLeft, FrontRight],
            ],
        }
    }

    /// Whether the two are the back and the side of the same side: a 5.1 names either one.
    fn is_back_or_side_of(self, other: Speaker) -> bool {
        matches!(
            (self, other),
            (BackLeft, SideLeft) | (SideLeft, BackLeft) | (BackRight, SideRight) | (SideRight, BackRight)
        )
    }
}

/// How one input frame becomes one output frame: each channel in its own speaker, or in the ones
/// that stand in for it at −3 dB, all divided by the largest sum so that full level never passes
/// full level. A channel with no place is left out, and so is the low-frequency one when the output
/// has none. The same layout on both sides passes unchanged.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    input: usize,
    output: usize,
    /// The gain of each input channel, one row per output channel; empty when all pass unchanged.
    gains: Vec<f32>,
}

impl Matrix {
    pub fn new(input: Format, output: Format) -> Self {
        let (input, output) = (input.or_least(), output.or_least());
        let (inputs, outputs) = (usize::from(input.channels), usize::from(output.channels));
        let mut matrix = Self {
            input: inputs,
            output: outputs,
            gains: Vec::new(),
        };
        if inputs == outputs && input.layout == output.layout {
            return matrix;
        }
        // An output whose names leave out the front would lose sound: its order is trusted instead.
        let mut to = output.layout;
        if !to.has(Mono) && !(to.has(FrontLeft) && to.has(FrontRight)) {
            to = Layout::standard(output.channels);
        }
        // Both sides of a mono output are its one channel.
        let place = |speaker| {
            to.place(speaker)
                .or_else(|| to.place(Mono).filter(|_| matches!(speaker, FrontLeft | FrontRight)))
        };
        matrix.gains = vec![0.0; inputs * outputs];
        for channel in 0..inputs {
            let speaker = input.layout.speaker(channel);
            if speaker == Unknown {
                continue;
            }
            if let Some(row) = place(speaker) {
                matrix.gains[row * inputs + channel] = 1.0;
                continue;
            }
            let groups = speaker.stand_ins().iter();
            let Some(group) = groups.copied().find(|group| group.iter().all(|&s| place(s).is_some())) else {
                continue;
            };
            for &stand_in in group {
                let alone = speaker.is_back_or_side_of(stand_in) && !input.layout.has(stand_in);
                let gain = if speaker == Mono || alone { 1.0 } else { MINUS_3_DB };
                if let Some(row) = place(stand_in) {
                    matrix.gains[row * inputs + channel] += gain;
                }
            }
        }
        let rows = matrix.gains.chunks_exact(inputs);
        let largest = rows.map(|row| row.iter().sum()).fold(1.0f32, f32::max);
        matrix.gains.iter_mut().for_each(|gain| *gain /= largest);
        matrix
    }

    /// Maps one `input` frame to one `output` frame. Allocates nothing.
    pub fn apply(&self, input: &[f32], output: &mut [f32]) {
        let input = &input[..self.input];
        let output = &mut output[..self.output];
        if self.gains.is_empty() {
            output.copy_from_slice(input);
            return;
        }
        for (sample, row) in output.iter_mut().zip(self.gains.chunks_exact(self.input)) {
            *sample = row.iter().zip(input).map(|(gain, sample)| gain * sample).sum();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_standard_layouts_are_the_windows_masks() {
        for (channels, mask) in [
            (2, 0x3),
            (3, 0x7),
            (4, 0x33),
            (5, 0x37),
            (6, 0x3f),
            (7, 0x70f),
            (8, 0x63f),
        ] {
            assert_eq!(
                Layout::from_mask(channels, mask),
                Layout::standard(channels),
                "{channels}"
            );
        }
    }

    #[test]
    fn a_mask_places_the_channels_from_its_lowest_bit() {
        // 5.1 with side speakers, as many receivers and headsets say it.
        let layout = Layout::from_mask(6, 0x60f);
        let want = [
            FrontLeft,
            FrontRight,
            FrontCenter,
            LowFrequency,
            SideLeft,
            SideRight,
            Unknown,
        ];
        assert_eq!(std::array::from_fn(|channel| layout.speaker(channel)), want);
        assert_ne!(layout, Layout::standard(6));
    }

    #[test]
    fn channels_and_bits_need_not_match() {
        let few_bits = Layout::from_mask(4, 0x3);
        assert_eq!(few_bits.speaker(1), FrontRight);
        assert_eq!(few_bits.speaker(2), Unknown);
        let many_bits = Layout::from_mask(2, 0x3f);
        assert_eq!(many_bits, Layout::standard(2));
    }

    #[test]
    fn without_places_the_layout_is_the_standard_one() {
        assert_eq!(Layout::from_mask(6, 0), Layout::standard(6));
        // A bit past the speakers (`SPEAKER_ALL`).
        assert_eq!(Layout::from_mask(2, 0x8000_0000), Layout::standard(2));
        assert_eq!(Layout::new(2, [Unknown, Unknown]), Layout::standard(2));
    }

    #[test]
    fn one_channel_is_mono_whatever_its_name() {
        // Windows calls it front center.
        assert_eq!(Layout::from_mask(1, 0x4).speaker(0), Mono);
        assert_eq!(Layout::new(1, [FrontLeft]).speaker(0), Mono);
    }

    #[test]
    fn many_channels_keep_their_first_places() {
        let layout = Layout::new(64, (0..64).map(|n| if n < 20 { SideLeft } else { FrontLeft }));
        assert_eq!(layout.speaker(15), SideLeft);
        assert_eq!(layout.speaker(16), Unknown);
        assert_eq!(layout.speaker(1000), Unknown);
        assert_eq!(Layout::standard(12).speaker(7), SideRight);
        assert_eq!(Layout::standard(12).speaker(8), Unknown);
    }

    fn standard(channels: u16) -> Format {
        Format::standard(48_000, channels)
    }

    fn masked(channels: u16, mask: u32) -> Format {
        Format {
            layout: Layout::from_mask(channels, mask),
            ..standard(channels)
        }
    }

    /// The input's channels one at a time at full level: what each one gives on every output.
    fn each_alone(input: Format, output: Format) -> Vec<Vec<f32>> {
        let matrix = Matrix::new(input, output);
        (0..usize::from(input.channels))
            .map(|channel| {
                let mut frame = vec![0.0; input.channels.into()];
                frame[channel] = 1.0;
                let mut out = vec![9.0; output.channels.into()];
                matrix.apply(&frame, &mut out);
                out
            })
            .collect()
    }

    fn assert_gains(input: Format, output: Format, want: &[&[f32]]) {
        let got = each_alone(input, output);
        assert_eq!(got.len(), want.len());
        for (channel, (got, want)) in got.iter().zip(want).enumerate() {
            assert_eq!(got.len(), want.len());
            let same = got.iter().zip(*want).all(|(g, w)| (g - w).abs() < 1e-6);
            assert!(same, "channel {channel}: {got:?}, not {want:?}");
        }
    }

    const M: f32 = MINUS_3_DB;

    #[test]
    fn surround_is_heard_on_its_side_in_stereo() {
        // 5.1 with back and with side speakers: 7.7 dB quieter.
        let k = 1.0 / (1.0 + 2.0 * M);
        let (left, right, both, none) = ([k * M, 0.0], [0.0, k * M], [k * M, k * M], [0.0, 0.0]);
        for mask in [0x3f, 0x60f] {
            let want: [&[f32]; 6] = [&[k, 0.0], &[0.0, k], &both, &none, &left, &right];
            assert_gains(masked(6, mask), standard(2), &want);
        }
        // 7.1: 9.9 dB.
        let k = 1.0 / (1.0 + 3.0 * M);
        let (left, right, both) = ([k * M, 0.0], [0.0, k * M], [k * M, k * M]);
        let want: [&[f32]; 8] = [&[k, 0.0], &[0.0, k], &both, &none, &left, &right, &left, &right];
        assert_gains(standard(8), standard(2), &want);
        // Four channels: the last two are the back ones, not a center and a low one.
        let k = 1.0 / (1.0 + M);
        assert_gains(
            standard(4),
            standard(2),
            &[&[k, 0.0], &[0.0, k], &[k * M, 0.0], &[0.0, k * M]],
        );
    }

    #[test]
    fn the_position_decides_and_not_the_channels_number() {
        let layout = Layout::new(4, [LowFrequency, SideRight, FrontRight, FrontLeft]);
        let input = Format { layout, ..standard(4) };
        let k = 1.0 / (1.0 + M);
        assert_gains(input, standard(2), &[&[0.0, 0.0], &[0.0, k * M], &[0.0, k], &[k, 0.0]]);
    }

    #[test]
    fn full_level_never_passes_full_level() {
        // Every mask of the usual speakers, and each output a device may have.
        for mask in 1u32..1 << MASK.len() {
            let channels = mask.count_ones() as u16;
            if channels > 12 || (mask >> 11 != 0 && mask % 7 != 0) {
                continue;
            }
            for output in [standard(1), standard(2), standard(4), standard(6), standard(8)] {
                let matrix = Matrix::new(masked(channels, mask), output);
                let mut out = vec![9.0; output.channels.into()];
                matrix.apply(&vec![1.0; channels.into()], &mut out);
                assert!(out.iter().all(|s| s.abs() <= 1.0 + 1e-6), "{mask:x}: {out:?}");
            }
        }
    }

    #[test]
    fn no_channel_but_the_low_one_is_lost() {
        for (bit, speaker) in MASK.into_iter().enumerate() {
            let input = masked(3, 0x3 | 1 << bit | if bit < 2 { 0x4 } else { 0 });
            let channel = input.layout.place(speaker).unwrap();
            for output in [1, 2, 3, 4, 5, 7] {
                let heard = each_alone(input, standard(output))[channel].iter().any(|&s| s > 0.0);
                let low = speaker == LowFrequency;
                assert_eq!(heard, !low || output == 7, "{speaker:?} in {output}");
            }
        }
    }

    #[test]
    fn the_same_layout_passes_unchanged() {
        // The low-frequency channel, a channel without a place and samples past full level too.
        for format in [
            standard(1),
            standard(2),
            standard(6),
            masked(6, 0x60f),
            masked(4, 0x3),
            standard(20),
        ] {
            let frame: Vec<f32> = (0..format.channels).map(|n| 1.5 - f32::from(n) * 0.3).collect();
            let mut out = vec![9.0; frame.len()];
            Matrix::new(format, format).apply(&frame, &mut out);
            assert_eq!(out, frame);
        }
    }

    #[test]
    fn mono_goes_to_the_front_pair() {
        assert_gains(standard(1), standard(2), &[&[1.0, 1.0]]);
        assert_gains(standard(1), standard(6), &[&[1.0, 1.0, 0.0, 0.0, 0.0, 0.0]]);
    }

    #[test]
    fn stereo_goes_to_the_front_pair_and_to_half_each_in_mono() {
        let want: [&[f32]; 2] = [&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], &[0.0, 1.0, 0.0, 0.0, 0.0, 0.0]];
        assert_gains(standard(2), standard(6), &want);
        assert_gains(standard(2), standard(1), &[&[0.5], &[0.5]]);
    }

    #[test]
    fn back_and_side_speakers_stand_in_for_each_other() {
        // 5.1 to 5.1 of the other name: every channel in its place, at its level.
        for (channel, out) in each_alone(masked(6, 0x60f), standard(6)).iter().enumerate() {
            for (row, &sample) in out.iter().enumerate() {
                assert_eq!(sample, if row == channel { 1.0 } else { 0.0 });
            }
        }
        // 7.1 to 5.1: the sides join the backs.
        let k = 1.0 / (1.0 + M);
        let sides = &each_alone(standard(8), standard(6))[6];
        assert!((sides[4] - k * M).abs() < 1e-6 && sides[5] == 0.0, "{sides:?}");
    }

    #[test]
    fn a_channel_without_a_place_is_left_out() {
        assert_gains(
            masked(4, 0x3),
            standard(2),
            &[&[1.0, 0.0], &[0.0, 1.0], &[0.0, 0.0], &[0.0, 0.0]],
        );
    }

    #[test]
    fn an_output_without_a_named_front_is_the_standard_one() {
        assert_gains(standard(1), masked(2, 0x600), &[&[1.0, 1.0]]);
    }
}
