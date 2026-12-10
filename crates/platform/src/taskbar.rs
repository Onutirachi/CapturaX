//! The taskbar button's recording badge (recording FR-038, research R15): Windows overlays a red
//! dot on the button (`ITaskbarList3::SetOverlayIcon`); Linux desktops have no such badge, so
//! there the tray icon alone shows the state.

use winit::window::Window;

/// The dot's color: the tray icon's (the app's `icon::DOT`).
const DOT: [u8; 3] = [0xe5, 0x32, 0x2d];

/// Shows or clears the badge on `window`'s taskbar button; `description` is what screen readers
/// say ("Recording"). Nothing on Linux.
pub fn set_taskbar_recording(window: &Window, recording: bool, description: &str) {
    crate::os::taskbar::set_recording(window, recording, description);
}

/// The badge: a red disc filling `size × size`, antialiased, as straight RGBA rows.
#[cfg_attr(not(windows), allow(dead_code, reason = "used on Windows and in tests"))]
pub(crate) fn dot(size: u32) -> Vec<u8> {
    let radius = size as f32 / 2.0;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
            let cover = (radius - 0.5 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[DOT[0], DOT[1], DOT[2], (cover * 255.0).round() as u8]);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_is_a_red_disc() {
        let size = 16;
        let rgba = dot(size);
        assert_eq!(rgba.len(), (size * size * 4) as usize);
        let alpha = |x: u32, y: u32| rgba[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha(8, 8), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(15, 15), 0);
        assert!(alpha(0, 8) > 0 && alpha(0, 8) < 255, "an antialiased edge");
        assert!(rgba.chunks(4).all(|p| p[..3] == DOT));
    }
}
