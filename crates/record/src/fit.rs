//! The size to encode (compatibility FR-002, research R2): the one place that reduces a picture an
//! encoder, or a live's viewers, cannot take.

/// A live's longest side, and its largest area: what viewers' decoders take.
const LIVE_SIDE: u32 = 4096;
const LIVE_AREA: u64 = 4096 * 2304;

/// `size` when it fits an encoder's `limit` (its largest width and height), else the largest that
/// does in the same proportions, both sides rounded down to even. A `live` also keeps to
/// [`LIVE_SIDE`] and [`LIVE_AREA`].
pub fn fit(size: (u32, u32), limit: (u32, u32), live: bool) -> (u32, u32) {
    let (width, height) = (u64::from(size.0), u64::from(size.1));
    let side = if live { LIVE_SIDE } else { u32::MAX };
    let (most_wide, most_tall) = (u64::from(limit.0.min(side)), u64::from(limit.1.min(side)));
    let area = if live { LIVE_AREA } else { u64::MAX };
    if width <= most_wide && height <= most_tall && width * height <= area {
        return size;
    }
    // Whole numbers: a factor in floating point may fall just under a side that fits exactly.
    // The width each bound allows; the height follows from it.
    let by_height = width * most_tall / height.max(1);
    let by_area = if live {
        (area * width / height.max(1)).isqrt()
    } else {
        u64::MAX
    };
    let fitted = width.min(most_wide).min(by_height).min(by_area);
    let tall = if fitted == by_height {
        // The height is the bound: taken as it is, not from the width already rounded down.
        most_tall
    } else {
        height * fitted / width.max(1)
    };
    let even = |side: u64| (u32::try_from(side).unwrap_or(u32::MAX) & !1).max(2);
    (even(fitted), even(tall))
}

#[cfg(test)]
mod tests {
    use super::*;

    const H264: (u32, u32) = (4096, 4096);
    const HEVC: (u32, u32) = (8192, 8192);
    const HEVC_AMD: (u32, u32) = (8192, 4352);
    const OPENH264: (u32, u32) = (3840, 2160);

    #[test]
    fn a_size_that_fits_is_kept_and_another_reduced_in_its_proportions() {
        for (size, limit, live, want) in [
            // The wide screens, in H.264 and in a format that takes them.
            ((5120, 1440), H264, false, (4096, 1152)),
            ((7680, 2160), H264, false, (4096, 1152)),
            ((5120, 1440), HEVC, false, (5120, 1440)),
            ((7680, 2160), HEVC, false, (7680, 2160)),
            ((1440, 5120), H264, false, (1152, 4096)),
            // Each side has its own limit.
            ((4320, 7680), HEVC_AMD, false, (2448, 4352)),
            ((7680, 4320), HEVC_AMD, false, (7680, 4320)),
            ((3840, 2400), OPENH264, false, (3456, 2160)),
            // The largest that fits, exactly.
            ((4096, 4096), H264, false, (4096, 4096)),
            ((3440, 1440), H264, false, (3440, 1440)),
            // Only a live keeps to the viewers' limits, whatever the encoder takes.
            ((4096, 2560), H264, false, (4096, 2560)),
            ((4096, 2560), H264, true, (3884, 2428)),
            ((2560, 4096), H264, true, (2428, 3884)),
            ((3840, 2560), H264, true, (3762, 2508)),
            ((4096, 2304), H264, true, (4096, 2304)),
            ((3840, 2160), H264, true, (3840, 2160)),
            ((2160, 3840), H264, true, (2160, 3840)),
            ((7680, 2160), (16384, 16384), true, (4096, 1152)),
            ((7680, 4320), (16384, 16384), true, (4096, 2304)),
        ] {
            assert_eq!(fit(size, limit, live), want, "{size:?} in {limit:?}, live {live}");
        }
    }

    #[test]
    fn every_reduced_size_fits_is_even_and_keeps_the_proportions() {
        for limit in [H264, HEVC, HEVC_AMD, OPENH264] {
            for live in [false, true] {
                for width in (2..=9000).step_by(214) {
                    for height in (2..=9000).step_by(214) {
                        let got = fit((width, height), limit, live);
                        let case = format!("{width}x{height} in {limit:?}, live {live}: {got:?}");
                        assert!(got.0 <= limit.0 && got.1 <= limit.1, "{case}");
                        if live {
                            assert!(got.0.max(got.1) <= LIVE_SIDE, "{case}");
                            assert!(u64::from(got.0) * u64::from(got.1) <= LIVE_AREA, "{case}");
                        }
                        assert!(got.0.is_multiple_of(2) && got.1.is_multiple_of(2), "{case}");
                        assert_eq!(fit(got, limit, live), got, "{case}");
                        // Rounding moves each side by less than 3 px of the exact shape.
                        let exact = f64::from(got.0) * f64::from(height) / f64::from(width);
                        let slope = f64::from(height) / f64::from(width);
                        if got.0 > 2 && got.1 > 2 {
                            assert!((exact - f64::from(got.1)).abs() <= 3.0 * slope.max(1.0), "{case}");
                        }
                    }
                }
            }
        }
    }
}
