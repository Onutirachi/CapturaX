//! Tray icon and menu (FR-014a, research R11): the icon, a menu with Open, Record (recording
//! FR-037), Live (direct link FR-037) and Quit, and a click that opens the window. While recording
//! the icon has a red dot and Record reads Stop recording (recording FR-038); during a live it has
//! an orange dot and Live reads Stop live. Windows uses `tray-icon`, Linux `ksni`
//! (StatusNotifierItem over D-Bus).
//!
//! On both systems the icon and its menu live on a thread of their own, so an open menu never stops
//! the app (reliability FR-024). `on_event` runs there and must be cheap: it sends a user event to
//! the main loop.

use std::io;

use crate::os::tray as os;

/// What the user asked for from the tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// A click on the icon, or the menu's Open: show the window.
    Open,
    /// The menu's Quit: run the quit sequence.
    Quit,
    /// The menu's Record, or Stop recording while recording (recording FR-037).
    Record,
    /// The menu's Live, or Stop live during a live (direct link FR-037).
    Live,
}

/// What runs, for the tray's icon and menu (direct link FR-037).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Recording,
    Streaming,
    Both,
}

impl Activity {
    /// Every activity, in the order of [`create`]'s icons.
    pub const ALL: [Self; 4] = [Self::Idle, Self::Recording, Self::Streaming, Self::Both];

    pub fn new(recording: bool, streaming: bool) -> Self {
        match (recording, streaming) {
            (false, false) => Self::Idle,
            (true, false) => Self::Recording,
            (false, true) => Self::Streaming,
            (true, true) => Self::Both,
        }
    }

    pub fn recording(self) -> bool {
        matches!(self, Self::Recording | Self::Both)
    }

    pub fn streaming(self) -> bool {
        matches!(self, Self::Streaming | Self::Both)
    }
}

/// The tray's texts, read from `Texts` in the current language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    /// The tooltip, and the item's title on Linux.
    pub title: String,
    pub open: String,
    pub quit: String,
    /// The Record item while idle, and while recording (recording FR-037).
    pub record: String,
    pub stop_recording: String,
    /// The Live item without a live, and during one (direct link FR-037).
    pub live: String,
    pub stop_live: String,
}

impl Labels {
    /// The Record item's text.
    pub(crate) fn record_item(&self, activity: Activity) -> &str {
        if activity.recording() {
            &self.stop_recording
        } else {
            &self.record
        }
    }

    /// The Live item's text.
    pub(crate) fn live_item(&self, activity: Activity) -> &str {
        if activity.streaming() {
            &self.stop_live
        } else {
            &self.live
        }
    }
}

/// One size of the icon: straight (not premultiplied) RGBA, rows packed.
#[derive(Clone, Copy, Debug)]
pub struct IconImage<'a> {
    pub size: u32,
    pub rgba: &'a [u8],
}

/// Whether the desktop shows tray icons: always on Windows; on Linux when a StatusNotifierWatcher
/// owns its name on the session bus (GNOME without the extension has none). Without one the
/// Keep in tray setting is hidden and closing quits.
pub fn available() -> bool {
    os::available()
}

/// Calls `on_change` from a thread with whether the desktop shows tray icons: once at the start, then
/// each time its panel comes or goes (compatibility FR-029). Never on Windows, which always does.
pub fn watch(on_change: impl Fn(bool) + Send + 'static) {
    os::watch(on_change);
}

/// Shows the tray icon, idle, until the returned [`Tray`] drops. On Linux with no panel it is made
/// too and shows when one comes. `icons` are the sizes the app has
/// for each activity, in the order of [`Activity::ALL`]; each platform takes the sizes it needs.
pub fn create(
    icons: &[Vec<IconImage<'_>>; 4],
    labels: &Labels,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) -> io::Result<Tray> {
    os::Tray::create(icons, labels, Box::new(on_event)).map(Tray)
}

/// The tray icon; dropping it removes the icon (quit sequence).
pub struct Tray(os::Tray);

impl Tray {
    /// Changes the texts, for a language change.
    pub fn set_labels(&self, labels: &Labels) {
        self.0.set_labels(labels);
    }

    /// Shows what runs: the icon with its dots, **Record** or **Stop recording**, **Live** or
    /// **Stop live** (recording FR-037, FR-038; direct link FR-037).
    pub fn set_activity(&self, activity: Activity) {
        self.0.set_activity(activity);
    }
}

/// The handler type the OS parts receive.
pub(crate) type Handler = Box<dyn Fn(TrayEvent) + Send + Sync>;

/// The smallest icon at least `size` pixels wide, else the largest.
#[cfg_attr(not(windows), allow(dead_code, reason = "used on Windows and in tests"))]
pub(crate) fn pick<'a>(icons: &[IconImage<'a>], size: u32) -> Option<IconImage<'a>> {
    icons
        .iter()
        .filter(|i| i.size >= size)
        .min_by_key(|i| i.size)
        .or_else(|| icons.iter().max_by_key(|i| i.size))
        .copied()
}

/// Straight RGBA to the ARGB32 in network byte order that StatusNotifierItem pixmaps use.
#[cfg_attr(not(target_os = "linux"), allow(dead_code, reason = "used on Linux and in tests"))]
pub(crate) fn argb(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [a, r, g, b])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons() -> Vec<IconImage<'static>> {
        [16, 24, 32, 48]
            .iter()
            .map(|&size| IconImage { size, rgba: &[] })
            .collect()
    }

    #[test]
    fn pick_takes_the_smallest_large_enough() {
        let icons = icons();
        assert_eq!(pick(&icons, 16).unwrap().size, 16);
        assert_eq!(pick(&icons, 20).unwrap().size, 24);
        assert_eq!(pick(&icons, 32).unwrap().size, 32);
        assert_eq!(pick(&icons, 64).unwrap().size, 48);
        assert!(pick(&[], 16).is_none());
    }

    #[test]
    fn the_items_follow_the_activity() {
        let labels = Labels {
            record: "Record".into(),
            stop_recording: "Stop recording".into(),
            live: "Live".into(),
            stop_live: "Stop live".into(),
            ..Labels::default()
        };
        let items = |recording, streaming| {
            let activity = Activity::new(recording, streaming);
            (labels.record_item(activity), labels.live_item(activity))
        };
        assert_eq!(items(false, false), ("Record", "Live"));
        assert_eq!(items(true, false), ("Stop recording", "Live"));
        assert_eq!(items(false, true), ("Record", "Stop live"));
        assert_eq!(items(true, true), ("Stop recording", "Stop live"));
        // `create`'s icons are indexed by the activity.
        for (index, activity) in Activity::ALL.into_iter().enumerate() {
            assert_eq!(activity as usize, index);
        }
    }

    #[test]
    fn argb_moves_alpha_first() {
        assert_eq!(argb(&[1, 2, 3, 4, 5, 6, 7, 8]), [4, 1, 2, 3, 8, 5, 6, 7]);
        assert!(argb(&[]).is_empty());
    }
}
