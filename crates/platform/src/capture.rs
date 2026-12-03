//! The screens and windows a recording can capture (recording research R7, R13,
//! contracts/platform.md "Screens and windows"). Windows only: Linux records screens and windows
//! through the system's screen sharing portal, so its lists are empty.

use crate::os;

/// An active screen (Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// The monitor's device path (`monitorDevicePath`): the identity a recording remembers
    /// (FR-014). Two screens showing a clone share no path.
    pub path: String,
    /// The monitor's model (`monitorFriendlyDeviceName`, "27G2G4"); empty when the monitor gives
    /// none.
    pub model: String,
    /// The screen's top left corner on the desktop, physical pixels.
    pub left: i32,
    pub top: i32,
    /// The desktop mode's size, physical pixels.
    pub width: u32,
    pub height: u32,
    /// The refresh rate, rounded to a whole number (59.94 → 60).
    pub refresh_hz: u32,
    /// The screen's current `HMONITOR`; it changes when the screen leaves and comes back.
    pub handle: u64,
}

/// A top-level window a recording can capture (Windows).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    /// The window's `HWND`.
    pub handle: u64,
    pub process_id: u32,
    /// The app's key (research R13): the executable's name, lowercase, without `.exe`; empty when
    /// the process cannot be read.
    pub app: String,
    pub title: String,
    /// The window's icon at 32 × 32, else its executable's.
    pub icon: Option<Rgba>,
    /// The client area's size in physical pixels; for a minimized window the size of the whole
    /// window when restored.
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
}

/// An image, rows from the top, 4 bytes per pixel in R, G, B, A order, straight (not
/// premultiplied) alpha.
#[derive(Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rgba({}x{})", self.width, self.height)
    }
}

/// A window that still exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Minimized,
}

/// The active screens, in the system's path order. Empty on Linux.
pub fn screens() -> Vec<Screen> {
    os::capture::screens()
}

/// The windows a recording can capture, front to back (the system's z-order). Empty on Linux.
pub fn windows() -> Vec<Window> {
    os::capture::windows()
}

/// Whether a window still exists and whether it is minimized (polled every 250 ms while it is
/// recorded). None when the window is gone, and always on Linux.
pub fn window_state(handle: u64) -> Option<WindowState> {
    os::capture::window_state(handle)
}

/// What the window list reads of a top-level window before keeping it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct WindowTraits {
    pub visible: bool,
    /// The title is not empty.
    pub titled: bool,
    /// Hidden by the compositor (`DWMWA_CLOAKED`): another virtual desktop's window, a
    /// suspended store app.
    pub cloaked: bool,
    /// `WS_EX_TOOLWINDOW`.
    pub tool_window: bool,
    /// Has an owner window (dialogs, palettes).
    pub owned: bool,
    /// `WS_EX_APPWINDOW`: on the taskbar even when owned.
    pub app_window: bool,
    pub process_id: u32,
}

/// Whether the window list keeps a window (research R7): visible, titled, not cloaked, not a
/// tool window, without an owner or marked an app window, and not this app's own.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_listed(traits: &WindowTraits, own_process: u32) -> bool {
    traits.visible
        && traits.titled
        && !traits.cloaked
        && !traits.tool_window
        && (!traits.owned || traits.app_window)
        && traits.process_id != own_process
}

/// An app's key from its executable's path (research R13): the file name, lowercase, without
/// `.exe`. Both separators are read, so the rule is the same whatever system runs the tests.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn app_key(executable: &str) -> String {
    let name = executable.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    match name.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => name,
    }
}

/// A refresh rate given as a fraction, rounded to the nearest whole hertz; 0 for an unknown rate
/// (a zero denominator).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn refresh_hz(numerator: u32, denominator: u32) -> u32 {
    if denominator == 0 {
        return 0;
    }
    let (numerator, denominator) = (u64::from(numerator), u64::from(denominator));
    u32::try_from((numerator + denominator / 2) / denominator).unwrap_or(u32::MAX)
}

/// An icon's RGBA pixels from two drawings of it, one over black and one over white (B, G, R, X
/// order, as a 32-bit DIB): a pixel's alpha is how much the background shows through, its color
/// the black drawing divided by that alpha. Works for every kind of icon (alpha, masked, both).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn unblend(over_black: &[u8], over_white: &[u8]) -> Vec<u8> {
    over_black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(over_white.as_chunks::<4>().0)
        .flat_map(|(black, white)| {
            let shown: u32 = (0..3)
                .map(|c| u32::from(white[c].saturating_sub(black[c])))
                .sum::<u32>();
            let alpha = 255 - (shown + 1) / 3;
            let color = |c: usize| {
                (u32::from(black[c]) * 255 + alpha / 2)
                    .checked_div(alpha)
                    .map_or(0, |value| value.min(255) as u8)
            };
            [color(2), color(1), color(0), alpha as u8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed() -> WindowTraits {
        WindowTraits {
            visible: true,
            titled: true,
            process_id: 42,
            ..WindowTraits::default()
        }
    }

    #[test]
    fn a_plain_visible_titled_window_is_listed() {
        assert!(is_listed(&listed(), 7));
    }

    #[test]
    fn hidden_untitled_cloaked_and_tool_windows_are_left_out() {
        for traits in [
            WindowTraits {
                visible: false,
                ..listed()
            },
            WindowTraits {
                titled: false,
                ..listed()
            },
            WindowTraits {
                cloaked: true,
                ..listed()
            },
            WindowTraits {
                tool_window: true,
                ..listed()
            },
            WindowTraits {
                tool_window: true,
                app_window: true,
                ..listed()
            },
        ] {
            assert!(!is_listed(&traits, 7), "{traits:?}");
        }
    }

    #[test]
    fn an_owned_window_is_listed_only_as_an_app_window() {
        assert!(!is_listed(
            &WindowTraits {
                owned: true,
                ..listed()
            },
            7
        ));
        assert!(is_listed(
            &WindowTraits {
                owned: true,
                app_window: true,
                ..listed()
            },
            7
        ));
    }

    #[test]
    fn this_apps_own_windows_are_left_out() {
        assert!(!is_listed(&listed(), 42));
    }

    #[test]
    fn the_app_key_is_the_executable_name_lowercase_without_exe() {
        assert_eq!(app_key(r"C:\Program Files\Discord\Discord.exe"), "discord");
        assert_eq!(app_key(r"C:\Games\GTA5.EXE"), "gta5");
        assert_eq!(app_key(r"C:\Tools\obs64.portable.exe"), "obs64.portable");
        assert_eq!(app_key("/usr/bin/vesktop"), "vesktop");
        assert_eq!(app_key("chrome.exe"), "chrome");
        assert_eq!(app_key(""), "");
    }

    #[test]
    fn refresh_rates_round_to_whole_hertz() {
        assert_eq!(refresh_hz(60_000, 1_001), 60);
        assert_eq!(refresh_hz(59_940, 1_000), 60);
        assert_eq!(refresh_hz(143_981, 1_000), 144);
        assert_eq!(refresh_hz(165, 1), 165);
        assert_eq!(refresh_hz(0, 0), 0);
    }

    #[test]
    fn unblending_finds_alpha_and_straight_color() {
        // Opaque red, see-through, half-covered pure blue (premultiplied 128 over black).
        let black = [0, 0, 255, 0, 0, 0, 0, 0, 128, 0, 0, 0];
        let white = [0, 0, 255, 0, 255, 255, 255, 0, 255, 127, 127, 0];
        assert_eq!(
            unblend(&black, &white),
            vec![255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255, 128]
        );
    }
}
