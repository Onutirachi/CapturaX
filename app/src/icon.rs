//! The app icon (`brand/X.svg`), rasterized by build.rs at the window and tray sizes.

use std::sync::OnceLock;

use platform::tray::{Activity, IconImage};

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

/// The live dot's color (direct link FR-037): a blue that stands apart from the orange X and the
/// red dot.
pub const LIVE_DOT: [u8; 3] = [0x2f, 0x8f, 0xff];

/// The dots of an activity, from the back (left) to the front (right).
fn dots(activity: Activity) -> &'static [[u8; 3]] {
    match activity {
        Activity::Idle => &[],
        Activity::Recording => &[DOT],
        Activity::Streaming => &[LIVE_DOT],
        Activity::Both => &[LIVE_DOT, DOT],
    }
}

/// The icon with `dots` (recording FR-038, direct link FR-037): discs about half the icon wide, the
/// front one at the bottom right and each one behind it half a disc to the left. A thin transparent
/// ring cuts each out of what is under it, so it reads over the icon and over the other dot; edges
/// antialiased. `rgba` is straight RGBA, `size × size`.
fn with_dots(size: u32, rgba: &[u8], dots: &[[u8; 3]]) -> Vec<u8> {
    let s = size as f32;
    let radius = s * 0.24;
    let gap = (s * 0.06).max(1.0);
    let center = s - radius - s * 0.02;
    let mut out = rgba.to_vec();
    for (index, color) in dots.iter().enumerate() {
        let center_x = center - (dots.len() - 1 - index) as f32 * radius;
        for y in 0..size {
            for x in 0..size {
                let (dx, dy) = (x as f32 + 0.5 - center_x, y as f32 + 0.5 - center);
                let distance = (dx * dx + dy * dy).sqrt();
                let disc = (radius + 0.5 - distance).clamp(0.0, 1.0);
                let cut = (radius + gap + 0.5 - distance).clamp(0.0, 1.0);
                if cut == 0.0 {
                    continue;
                }
                let at = ((y * size + x) * 4) as usize;
                let pixel = &mut out[at..at + 4];
                // What is under the ring fades out, then the disc goes over what is left.
                let under = f32::from(pixel[3]) / 255.0 * (1.0 - cut);
                let alpha = disc + under * (1.0 - disc);
                for (channel, dot) in pixel[..3].iter_mut().zip(*color) {
                    let mixed = f32::from(dot) * disc + f32::from(*channel) * under * (1.0 - disc);
                    *channel = if alpha > 0.0 { (mixed / alpha).round() as u8 } else { 0 };
                }
                pixel[3] = (alpha * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Every size of the tray icon for `activity`, the dots drawn once.
pub fn tray_icons(activity: Activity) -> Vec<IconImage<'static>> {
    static MADE: OnceLock<[Vec<Vec<u8>>; 4]> = OnceLock::new();
    let made = MADE.get_or_init(|| {
        Activity::ALL.map(|activity| {
            ICONS
                .iter()
                .map(|i| with_dots(i.size, i.rgba, dots(activity)))
                .collect()
        })
    });
    ICONS
        .iter()
        .zip(&made[activity as usize])
        .map(|(icon, rgba)| IconImage { size: icon.size, rgba })
        .collect()
}

/// The taskbar button's icon for `activity`: the tray's, at the window icon's size.
pub fn taskbar_icon(activity: Activity) -> Option<IconImage<'static>> {
    tray_icons(activity).into_iter().find(|i| i.size == 256)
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
        for IconImage { size, rgba } in tray_icons(Activity::Recording) {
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
        let dotted = with_dots(32, &[0; 32 * 32 * 4], &[DOT]);
        assert!(dotted.chunks(4).any(|p| p == [DOT[0], DOT[1], DOT[2], 255]));
        assert_eq!(&dotted[..4], &[0, 0, 0, 0]);
        // Over an opaque white icon, the ring between the dot and the icon is cleared.
        let white = vec![255; 32 * 32 * 4];
        let dotted = with_dots(32, &white, &[DOT]);
        let ring = |x: u32, y: u32| dotted[((y * 32 + x) * 4 + 3) as usize];
        // Centre 23.7, radius 7.7, gap 1.9: the pixel at x 15 on the dot's row sits in the gap.
        assert_eq!(ring(15, 24), 0);
        assert_eq!(ring(0, 0), 255);
    }

    /// The pixels of the dots' row, from the left.
    fn dots_row(size: u32, rgba: &[u8]) -> Vec<[u8; 4]> {
        let row = (size * 74 / 100 * size * 4) as usize;
        rgba[row..row + size as usize * 4].as_chunks::<4>().0.to_vec()
    }

    const fn opaque(dot: [u8; 3]) -> [u8; 4] {
        [dot[0], dot[1], dot[2], 255]
    }

    #[test]
    fn each_activity_has_its_dots() {
        for (index, icon) in ICONS.iter().enumerate() {
            let has = |activity| {
                let row = dots_row(icon.size, tray_icons(activity)[index].rgba);
                (row.contains(&opaque(DOT)), row.contains(&opaque(LIVE_DOT)))
            };
            assert_eq!(tray_icons(Activity::Idle)[index].rgba, icon.rgba);
            assert_eq!(has(Activity::Recording), (true, false), "size {}", icon.size);
            assert_eq!(has(Activity::Streaming), (false, true), "size {}", icon.size);
            assert_eq!(has(Activity::Both), (true, true), "size {}", icon.size);
        }
    }

    #[test]
    fn the_live_dot_is_behind_the_recordings_to_its_left() {
        for icon in &ICONS {
            let size = icon.size;
            let white = vec![255; (size * size * 4) as usize];
            let row = dots_row(size, &with_dots(size, &white, dots(Activity::Both)));
            let first = |dot| row.iter().position(|p| *p == opaque(dot)).unwrap();
            let (live, recording) = (first(LIVE_DOT), first(DOT));
            assert!(live < recording, "size {size}");
            // The ring between them lets the panel through.
            assert!(row[live..recording].iter().any(|p| p[3] < 128), "size {size}");
            // The recording's is whole, where it is alone.
            let alone = dots_row(size, &with_dots(size, &white, dots(Activity::Recording)));
            assert_eq!(row[recording..], alone[recording..], "size {size}");
        }
    }
}
