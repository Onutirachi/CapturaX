//! Where each channel of a stream is heard (compatibility research R9): the speaker positions
//! beside a [`Format`](crate::resample::Format), in the stream's own order.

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
}
