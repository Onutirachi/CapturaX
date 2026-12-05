//! The app icon (`brand/X.svg`), rasterized by build.rs at the window and tray sizes.

/// One icon size: straight RGBA, rows packed.
pub struct Icon {
    pub size: u32,
    pub rgba: &'static [u8],
}

macro_rules! icon {
    ($size:literal) => {
        Icon {
            size: $size,
            rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon-", $size, ".rgba")),
        }
    };
}

pub const ICONS: [Icon; 7] = [
    icon!(16),
    icon!(24),
    icon!(32),
    icon!(48),
    icon!(64),
    icon!(128),
    icon!(256),
];

/// The smallest icon at least `size` pixels wide (the largest if none is).
pub fn at_least(size: u32) -> &'static Icon {
    ICONS.iter().find(|i| i.size >= size).unwrap_or(&ICONS[ICONS.len() - 1])
}

/// The recording dot's color (recording FR-038): a strong red that reads on light and dark
/// panels.
pub const DOT: [u8; 3] = [0xe5, 0x32, 0x2d];

/// The icon with the recording dot (recording FR-038, research R15): a red disc at the bottom
/// right, about half the icon wide, cut out of the icon by a thin transparent ring so it reads over
/// it; edges antialiased. `rgba` is straight RGBA, `size × size`.
pub fn with_dot(size: u32, rgba: &[u8]) -> Vec<u8> {
    let s = size as f32;
    let radius = s * 0.24;
    let gap = (s * 0.06).max(1.0);
    let center = s - radius - s * 0.02;
    let mut out = rgba.to_vec();
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - center, y as f32 + 0.5 - center);
            let distance = (dx * dx + dy * dy).sqrt();
            let disc = (radius + 0.5 - distance).clamp(0.0, 1.0);
            let cut = (radius + gap + 0.5 - distance).clamp(0.0, 1.0);
            if cut == 0.0 {
                continue;
            }
            let at = ((y * size + x) * 4) as usize;
            let pixel = &mut out[at..at + 4];
            // The icon under the ring fades out, then the disc goes over what is left.
            let under = f32::from(pixel[3]) / 255.0 * (1.0 - cut);
            let alpha = disc + under * (1.0 - disc);
            for (channel, dot) in pixel[..3].iter_mut().zip(DOT) {
                let mixed = f32::from(dot) * disc + f32::from(*channel) * under * (1.0 - disc);
                *channel = if alpha > 0.0 { (mixed / alpha).round() as u8 } else { 0 };
            }
            pixel[3] = (alpha * 255.0).round() as u8;
        }
    }
    out
}

/// Every icon size with the recording dot, made once.
pub fn recording_icons() -> &'static [(u32, Vec<u8>)] {
    static MADE: std::sync::OnceLock<Vec<(u32, Vec<u8>)>> = std::sync::OnceLock::new();
    MADE.get_or_init(|| ICONS.iter().map(|i| (i.size, with_dot(i.size, i.rgba))).collect())
}

/// The icon for the window and taskbar.
pub fn window_icon() -> Option<winit::window::Icon> {
    let icon = at_least(256);
    winit::window::Icon::from_rgba(icon.rgba.to_vec(), icon.size, icon.size).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_is_complete_and_not_empty() {
        for icon in &ICONS {
            assert_eq!(icon.rgba.len(), (icon.size * icon.size * 4) as usize);
            assert!(icon.rgba.chunks(4).any(|p| p[3] > 0), "icon {} is empty", icon.size);
        }
        assert_eq!(at_least(20).size, 24);
        assert_eq!(at_least(1000).size, 256);
    }

    #[test]
    fn the_recording_icon_has_a_red_dot_at_the_bottom_right() {
        for (size, rgba) in recording_icons() {
            let size = *size;
            let original = ICONS.iter().find(|i| i.size == size).unwrap().rgba;
            assert_eq!(rgba.len(), original.len());
            let at = |x: u32, y: u32| {
                let i = ((y * size + x) * 4) as usize;
                &rgba[i..i + 4]
            };
            // The dot's middle is the red, opaque.
            let middle = size - size * 26 / 100;
            assert_eq!(at(middle, middle), [DOT[0], DOT[1], DOT[2], 255], "size {size}");
            // The top left is the icon as it was.
            assert_eq!(
                at(1, 1),
                &original[(size as usize + 1) * 4..(size as usize + 1) * 4 + 4]
            );
        }
        // A blank icon gets the dot alone, its ring transparent.
        let dotted = with_dot(32, &[0; 32 * 32 * 4]);
        assert!(dotted.chunks(4).any(|p| p == [DOT[0], DOT[1], DOT[2], 255]));
        assert_eq!(&dotted[..4], &[0, 0, 0, 0]);
        // Over an opaque white icon, the ring between the dot and the icon is cleared.
        let white = vec![255; 32 * 32 * 4];
        let dotted = with_dot(32, &white);
        let ring = |x: u32, y: u32| dotted[((y * 32 + x) * 4 + 3) as usize];
        // Centre 23.7, radius 7.7, gap 1.9: the pixel at x 15 on the dot's row sits in the gap.
        assert_eq!(ring(15, 24), 0);
        assert_eq!(ring(0, 0), 255);
    }
}
