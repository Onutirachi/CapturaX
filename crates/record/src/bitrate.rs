//! Bitrate table and size estimate (research R5).

use crate::encoders::Codec;

/// H.264 targets in kbit/s by output height (rows: ≤ 480, ≤ 720, ≤ 1080, ≤ 1440, above) and
/// frame rate (columns: ≤ 30, ≤ 60, above).
const H264_KBPS: [(u32, [u32; 3]); 5] = [
    (480, [2_500, 4_000, 5_000]),
    (720, [5_000, 8_000, 10_000]),
    (1080, [8_000, 12_000, 16_000]),
    (1440, [14_000, 20_000, 26_000]),
    (u32::MAX, [25_000, 35_000, 45_000]),
];

/// Each AAC track's bitrate in Mbit/s, for the estimate.
const AUDIO_MBPS: f64 = 0.16;

/// The automatic bitrate in kbit/s (research R5): the H.264 table, HEVC × 0.7, AV1 × 0.6, rounded
/// to 0.5 Mbit/s.
pub fn auto_bitrate_kbps(codec: Codec, height: u32, fps: u32) -> u32 {
    let row = H264_KBPS
        .iter()
        .find(|(limit, _)| height <= *limit)
        .map_or(H264_KBPS[4].1, |(_, row)| *row);
    let column = match fps {
        0..=30 => 0,
        31..=60 => 1,
        _ => 2,
    };
    let factor = match codec {
        Codec::H264 => 1.0,
        Codec::Hevc => 0.7,
        Codec::Av1 => 0.6,
    };
    let kbps = f64::from(row[column]) * factor;
    ((kbps / 500.0).round() * 500.0) as u32
}

/// The size estimate in GB per hour (FR-026, research R5): `(video + 0.16 × audio tracks)` Mbit/s
/// over an hour, one decimal.
pub fn gb_per_hour(video_kbps: u32, audio_tracks: u32) -> f64 {
    let mbps = f64::from(video_kbps) / 1000.0 + AUDIO_MBPS * f64::from(audio_tracks);
    let gb = mbps * 3600.0 / 8.0 / 1000.0;
    (gb * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_table() {
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1080, 60), 12_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1080, 30), 8_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1080, 120), 16_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 480, 25), 2_500);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 360, 60), 4_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 720, 50), 8_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1200, 60), 20_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1440, 144), 26_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 2160, 60), 35_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 2160, 30), 25_000);
    }

    #[test]
    fn hevc_and_av1_round_to_half_a_megabit() {
        // 12 × 0.7 = 8.4 → 8.5; 12 × 0.6 = 7.2 → 7.0.
        assert_eq!(auto_bitrate_kbps(Codec::Hevc, 1080, 60), 8_500);
        assert_eq!(auto_bitrate_kbps(Codec::Av1, 1080, 60), 7_000);
        // 2.5 × 0.7 = 1.75 → 2.0; 45 × 0.6 = 27.
        assert_eq!(auto_bitrate_kbps(Codec::Hevc, 480, 30), 2_000);
        assert_eq!(auto_bitrate_kbps(Codec::Av1, 2160, 120), 27_000);
    }

    #[test]
    fn size_estimate() {
        // The spec's story 4: Mix, System and the card.
        assert_eq!(gb_per_hour(12_000, 3), 5.6);
        assert_eq!(gb_per_hour(8_000, 3), 3.8);
        assert_eq!(gb_per_hour(12_000, 0), 5.4);
        assert_eq!(gb_per_hour(150_000, 9), 68.1);
    }
}
