//! Bitrate table and size estimate (research R5).

use crate::encoders::Codec;

/// H.264 targets in kbit/s by output height (rows: ≤ 480, ≤ 720, ≤ 1080, ≤ 1440, above) and
/// frame rate (columns: ≤ 30, ≤ 60, above). The two last rows up to 60 are YouTube's recommendation for uploads
/// (source fixes research R23); above, 1.3 times that.
const H264_KBPS: [(u32, [u32; 3]); 5] = [
    (480, [2_500, 4_000, 5_000]),
    (720, [5_000, 8_000, 10_000]),
    (1080, [8_000, 12_000, 16_000]),
    (1440, [16_000, 24_000, 31_000]),
    (u32::MAX, [40_000, 60_000, 77_000]),
];

/// The live's H.264 targets in kbit/s (direct link research R10), with the same rows and columns:
/// about half the recording's, a home upload being the limit.
const LIVE_KBPS: [(u32, [u32; 3]); 5] = [
    (480, [1_500, 2_000, 2_500]),
    (720, [3_000, 4_000, 5_000]),
    (1080, [4_500, 6_000, 8_000]),
    (1440, [8_000, 10_000, 13_000]),
    (u32::MAX, [12_000, 16_000, 20_000]),
];

/// Each AAC track's bitrate in Mbit/s, for the estimate.
const AUDIO_MBPS: f64 = 0.16;

/// The live's one AAC track in Mbit/s (direct link research R2).
const LIVE_AUDIO_MBPS: f64 = 0.128;

/// A table's entry for an output height and frame rate.
fn lookup(table: &[(u32, [u32; 3]); 5], height: u32, fps: u32) -> u32 {
    let row = table
        .iter()
        .find(|(limit, _)| height <= *limit)
        .map_or(table[4].1, |(_, row)| *row);
    let column = match fps {
        0..=30 => 0,
        31..=60 => 1,
        _ => 2,
    };
    row[column]
}

/// The automatic bitrate in kbit/s (research R5): the H.264 table, HEVC × 0.7, AV1 × 0.6, rounded
/// to 0.5 Mbit/s.
pub fn auto_bitrate_kbps(codec: Codec, height: u32, fps: u32) -> u32 {
    let factor = match codec {
        Codec::H264 => 1.0,
        Codec::Hevc => 0.7,
        Codec::Av1 => 0.6,
    };
    let kbps = f64::from(lookup(&H264_KBPS, height, fps)) * factor;
    ((kbps / 500.0).round() * 500.0) as u32
}

/// The live's automatic bitrate in kbit/s (direct link research R10; H.264 only).
pub fn live_auto_kbps(height: u32, fps: u32) -> u32 {
    lookup(&LIVE_KBPS, height, fps)
}

/// The Quality line "≈ X Mbps/viewer" (direct link FR-010, research R10): the video plus the
/// 128 kbit/s audio track, in Mbit/s with one decimal.
pub fn mbps_per_viewer(video_kbps: u32) -> f64 {
    let mbps = f64::from(video_kbps) / 1000.0 + LIVE_AUDIO_MBPS;
    (mbps * 10.0).round() / 10.0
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
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1200, 60), 24_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 1440, 144), 31_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 2160, 60), 60_000);
        assert_eq!(auto_bitrate_kbps(Codec::H264, 2160, 30), 40_000);
    }

    #[test]
    fn hevc_and_av1_round_to_half_a_megabit() {
        // 12 × 0.7 = 8.4 → 8.5; 12 × 0.6 = 7.2 → 7.0.
        assert_eq!(auto_bitrate_kbps(Codec::Hevc, 1080, 60), 8_500);
        assert_eq!(auto_bitrate_kbps(Codec::Av1, 1080, 60), 7_000);
        // 2.5 × 0.7 = 1.75 → 2.0; 77 × 0.6 = 46.2 → 46.
        assert_eq!(auto_bitrate_kbps(Codec::Hevc, 480, 30), 2_000);
        assert_eq!(auto_bitrate_kbps(Codec::Av1, 2160, 120), 46_000);
    }

    #[test]
    fn size_estimate() {
        // The spec's story 4: Mix, System and the card.
        assert_eq!(gb_per_hour(12_000, 3), 5.6);
        assert_eq!(gb_per_hour(8_000, 3), 3.8);
        assert_eq!(gb_per_hour(12_000, 0), 5.4);
        assert_eq!(gb_per_hour(150_000, 9), 68.1);
    }

    #[test]
    fn live_table() {
        // The spec's anchor: about 6 Mbps at 1080p60.
        assert_eq!(live_auto_kbps(1080, 60), 6_000);
        assert_eq!(live_auto_kbps(720, 30), 3_000);
        assert_eq!(live_auto_kbps(2160, 120), 20_000);
        // Every row and column edge.
        assert_eq!(live_auto_kbps(480, 30), 1_500);
        assert_eq!(live_auto_kbps(360, 31), 2_000);
        assert_eq!(live_auto_kbps(480, 61), 2_500);
        assert_eq!(live_auto_kbps(481, 60), 4_000);
        assert_eq!(live_auto_kbps(720, 120), 5_000);
        assert_eq!(live_auto_kbps(1080, 30), 4_500);
        assert_eq!(live_auto_kbps(1080, 144), 8_000);
        assert_eq!(live_auto_kbps(1440, 30), 8_000);
        assert_eq!(live_auto_kbps(1200, 60), 10_000);
        assert_eq!(live_auto_kbps(1440, 120), 13_000);
        assert_eq!(live_auto_kbps(1441, 30), 12_000);
        assert_eq!(live_auto_kbps(2160, 60), 16_000);
    }

    #[test]
    fn per_viewer_line() {
        // FR-010's example: 1080p60 automatic is "≈ 6.1 Mbps/viewer".
        assert_eq!(mbps_per_viewer(6_000), 6.1);
        assert_eq!(format!("{:.1}", mbps_per_viewer(6_000)), "6.1");
        assert_eq!(mbps_per_viewer(3_000), 3.1);
        assert_eq!(mbps_per_viewer(1_000), 1.1);
        assert_eq!(mbps_per_viewer(50_000), 50.1);
        // 4.5 + 0.128 = 4.628 → 4.6; 2.45 + 0.128 = 2.578 → 2.6.
        assert_eq!(mbps_per_viewer(4_500), 4.6);
        assert_eq!(mbps_per_viewer(2_450), 2.6);
    }
}
