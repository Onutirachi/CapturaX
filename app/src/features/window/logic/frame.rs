//! The frameless window's own frame (FR-006, FR-007, research R5), ported from the stack spike's
//! `src/window.rs`: where the pointer resizes the window, its cursor there, and what Esc does.

use super::placement::Rect;

/// Width of the resize band along the window's edges and corners, in logical pixels.
const RESIZE_BAND: f64 = 6.0;

/// An edge or corner of the window, where a press resizes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// The pointer's shape over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Default,
    Grab,
    Grabbing,
    NsResize,
    EwResize,
    NwseResize,
    NeswResize,
}

/// Which edge or corner the pointer is on, if any: `size` and `position` in physical pixels.
/// `resizable` is false while the window is maximized or fullscreen: no band then.
pub fn resize_direction(size: (u32, u32), scale: f64, position: (f64, f64), resizable: bool) -> Option<Edge> {
    if !resizable {
        return None;
    }
    let band = RESIZE_BAND * scale;
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    let (left, right) = (position.0 < band, position.0 >= width - band);
    let (top, bottom) = (position.1 < band, position.1 >= height - band);
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => Edge::NorthWest,
        (_, true, true, _) => Edge::NorthEast,
        (true, _, _, true) => Edge::SouthWest,
        (_, true, _, true) => Edge::SouthEast,
        (true, ..) => Edge::West,
        (_, true, ..) => Edge::East,
        (_, _, true, _) => Edge::North,
        (_, _, _, true) => Edge::South,
        _ => return None,
    })
}

/// The pointer's shape: the UI's own (`ui`, main.slint's `pointer-cursor`: 1 grab, 2 grabbing,
/// else none) and the edge or corner under the pointer (research R8). An edge's shape wins over
/// the grab hand, since a press there resizes; the closed hand wins over the edge, since a bubble
/// is being dragged and its release is not a resize.
pub fn cursor(edge: Option<Edge>, ui: i32) -> Pointer {
    match (edge, ui) {
        (_, 2) => Pointer::Grabbing,
        (Some(Edge::North | Edge::South), _) => Pointer::NsResize,
        (Some(Edge::East | Edge::West), _) => Pointer::EwResize,
        (Some(Edge::NorthWest | Edge::SouthEast), _) => Pointer::NwseResize,
        (Some(Edge::NorthEast | Edge::SouthWest), _) => Pointer::NeswResize,
        (None, 1) => Pointer::Grab,
        (None, _) => Pointer::Default,
    }
}

/// The part of the maximize button that the system treats as its own for the snap layouts flyout
/// (FR-011): the button's rectangle without the top resize band, so a press there still resizes.
/// `None` when the band covers all of it.
pub fn snap_button(button: Rect, scale: f64, resizable: bool) -> Option<Rect> {
    let top = if resizable {
        button.y.max((RESIZE_BAND * scale).ceil() as i32)
    } else {
        button.y
    };
    let bottom = button.y + button.height as i32;
    (button.width > 0 && bottom > top).then(|| Rect {
        x: button.x,
        y: top,
        width: button.width,
        height: (bottom - top) as u32,
    })
}

/// What one Esc press does (FR-007): it never quits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escape {
    /// A menu is open: Slint gets the key and the menu closes itself.
    ToSlint,
    /// The settings or the Record panel is open: it closes.
    ClosePanel,
    LeaveFullscreen,
    /// Nothing to close: the key still reaches Slint.
    Nothing,
}

pub fn escape(menu_open: bool, panel_open: bool, fullscreen: bool) -> Escape {
    if menu_open {
        Escape::ToSlint
    } else if panel_open {
        Escape::ClosePanel
    } else if fullscreen {
        Escape::LeaveFullscreen
    } else {
        Escape::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (u32, u32) = (1000, 600);

    fn at(x: f64, y: f64, scale: f64) -> Option<Edge> {
        resize_direction(SIZE, scale, (x, y), true)
    }

    #[test]
    fn edges_and_corners() {
        assert_eq!(at(0.0, 0.0, 1.0), Some(Edge::NorthWest));
        assert_eq!(at(999.0, 0.0, 1.0), Some(Edge::NorthEast));
        assert_eq!(at(0.0, 599.0, 1.0), Some(Edge::SouthWest));
        assert_eq!(at(999.0, 599.0, 1.0), Some(Edge::SouthEast));
        assert_eq!(at(3.0, 300.0, 1.0), Some(Edge::West));
        assert_eq!(at(995.0, 300.0, 1.0), Some(Edge::East));
        assert_eq!(at(500.0, 5.9, 1.0), Some(Edge::North));
        assert_eq!(at(500.0, 594.0, 1.0), Some(Edge::South));
        assert_eq!(at(500.0, 300.0, 1.0), None);
        assert_eq!(at(6.0, 300.0, 1.0), None);
    }

    #[test]
    fn band_follows_the_scale() {
        assert_eq!(at(8.0, 300.0, 1.0), None);
        assert_eq!(at(8.0, 300.0, 1.5), Some(Edge::West));
        assert_eq!(at(11.9, 300.0, 2.0), Some(Edge::West));
        assert_eq!(at(12.0, 300.0, 2.0), None);
    }

    #[test]
    fn no_band_when_not_resizable() {
        assert_eq!(resize_direction(SIZE, 1.0, (0.0, 0.0), false), None);
    }

    #[test]
    fn cursors() {
        assert_eq!(cursor(None, 0), Pointer::Default);
        assert_eq!(cursor(Some(Edge::North), 0), Pointer::NsResize);
        assert_eq!(cursor(Some(Edge::West), 0), Pointer::EwResize);
        assert_eq!(cursor(Some(Edge::SouthEast), 0), Pointer::NwseResize);
        assert_eq!(cursor(Some(Edge::NorthEast), 0), Pointer::NeswResize);
    }

    #[test]
    fn grab_cursors() {
        assert_eq!(cursor(None, 1), Pointer::Grab);
        assert_eq!(cursor(None, 2), Pointer::Grabbing);
        // An unknown value is no shape of the UI's own.
        assert_eq!(cursor(None, 7), Pointer::Default);
        // The edge wins over the open hand, the closed hand over the edge.
        assert_eq!(cursor(Some(Edge::South), 1), Pointer::NsResize);
        assert_eq!(cursor(Some(Edge::South), 2), Pointer::Grabbing);
    }

    #[test]
    fn snap_button_leaves_the_band() {
        let at = |y, height, scale, resizable| {
            snap_button(
                Rect {
                    x: 900,
                    y,
                    width: 44,
                    height,
                },
                scale,
                resizable,
            )
        };
        let rect = |y, height| {
            Some(Rect {
                x: 900,
                y,
                width: 44,
                height,
            })
        };
        assert_eq!(at(4, 24, 1.0, true), rect(6, 22));
        assert_eq!(at(4, 24, 1.0, false), rect(4, 24));
        assert_eq!(at(6, 36, 1.5, true), rect(9, 33));
        assert_eq!(at(8, 48, 2.0, true), rect(12, 44));
        assert_eq!(at(0, 6, 1.0, true), None);
        assert_eq!(at(10, 20, 1.0, true), rect(10, 20));
    }

    #[test]
    fn escape_order() {
        assert_eq!(escape(true, true, true), Escape::ToSlint);
        assert_eq!(escape(false, true, true), Escape::ClosePanel);
        assert_eq!(escape(false, false, true), Escape::LeaveFullscreen);
        assert_eq!(escape(false, false, false), Escape::Nothing);
    }
}
