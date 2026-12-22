//! What the Record and Stream panels share (direct link tasks: the Stream panel reuses the Record
//! panel's rows): the Source category's device rows and the rule that saves a picked device, the
//! Audio list's edits, and the Screens and Windows tabs' cards with their preview images
//! (recording FR-006 to FR-011a, direct link FR-007, T047). Each panel decides which device is
//! chosen and which mode a device shows; the rows and cards are built here, without Slint.

use capture::Device;
use platform::capture::{Rgba, Screen, Thumbnail, Window};
use settings::{AudioSource, AudioSourceKind, RECORD_SOURCES_LIMIT, RecordSource};

use crate::features::preview::logic::{self as preview, Item};
use crate::recording::{self, SavedSource, ShownName};

/// The device the panel's settings choose: its `device`, or the preview's when that is empty;
/// none when the panel's source is not a device.
pub fn chosen_device<'a>(source: RecordSource, device: &'a str, preview: Option<&'a str>) -> Option<&'a str> {
    if source != RecordSource::Device {
        return None;
    }
    if device.is_empty() { preview } else { Some(device) }
}

/// The manual bitrate typed in the field, in Mbit/s: a whole number kept within `range`
/// ([`settings::RECORD_BITRATE_MBPS`], recording FR-026, or [`settings::LIVE_BITRATE_MBPS`]);
/// none when it is not a number.
pub fn typed_mbps(text: &str, range: std::ops::RangeInclusive<u32>) -> Option<u32> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some((value.round().max(0.0) as u32).clamp(*range.start(), *range.end()))
}

/// One row of the Source category's **Devices** tab (recording FR-007, direct link FR-007).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRow {
    pub id: String,
    /// The device's name, the mode it will run in and that mode's tags, as the toolbar's device
    /// menu shows them; `current` marks the chosen device (the orange check).
    pub item: Item,
    /// The preview's device: the **Preview** tag.
    pub preview: bool,
}

/// The **Devices** tab's rows: every listed device with the mode `mode` gives it (its stored mode
/// text, given the device and whether it is the preview's), `chosen` marked. An empty list is the
/// panel's "No devices" state.
pub fn device_rows<'a>(
    devices: &[Device],
    preview: Option<&str>,
    chosen: Option<&str>,
    mode: impl Fn(&Device, bool) -> Option<&'a str>,
) -> Vec<DeviceRow> {
    devices
        .iter()
        .map(|device| {
            let previews = preview == Some(device.id.as_str());
            DeviceRow {
                id: device.id.clone(),
                item: preview::device_item(device, mode(device, previews), chosen == Some(device.id.as_str())),
                preview: previews,
            }
        })
        .collect()
}

/// Whether a source of `kind` and `id` is in the list.
pub fn listed(sources: &[AudioSource], kind: AudioSourceKind, id: &str) -> bool {
    sources.iter().any(|s| s.kind == kind && s.id == id)
}

/// Adds an input at the end of the list (above **+ Add**) at 100 %; refused when it is listed
/// already or the list is full (recording FR-017, direct link FR-009).
pub fn add_input(sources: &mut Vec<AudioSource>, id: &str, name: &str) -> bool {
    if sources.len() >= RECORD_SOURCES_LIMIT || listed(sources, AudioSourceKind::Input, id) {
        return false;
    }
    sources.push(AudioSource {
        kind: AudioSourceKind::Input,
        id: id.to_string(),
        name: name.to_string(),
        volume: settings::DEFAULT_RECORD_VOLUME,
    });
    true
}

/// Takes a source out of the list by kind and id (a second click in an Add sheet); false when it
/// is not listed.
pub fn remove_listed(sources: &mut Vec<AudioSource>, kind: AudioSourceKind, id: &str) -> bool {
    let before = sources.len();
    sources.retain(|s| !(s.kind == kind && s.id == id));
    sources.len() != before
}

/// Removes the source at `index`; false past the end.
pub fn remove_source(sources: &mut Vec<AudioSource>, index: usize) -> bool {
    if index >= sources.len() {
        return false;
    }
    sources.remove(index);
    true
}

/// Moves the source at `from` to `to` (a grip's drag or Alt+Up/Alt+Down); false when either is
/// past the end or they are the same.
pub fn move_source(sources: &mut Vec<AudioSource>, from: usize, to: usize) -> bool {
    let len = sources.len();
    if from >= len || to >= len || from == to {
        return false;
    }
    let source = sources.remove(from);
    sources.insert(to, source);
    true
}

/// The device saved for a picked device (`recording.device`, `live.device`): empty for the
/// preview's device, so the panel follows the preview's device as by default; else the device's
/// id (recording FR-007, FR-014; direct link FR-007).
pub fn device_choice(picked: &str, preview: Option<&str>) -> String {
    if preview == Some(picked) {
        String::new()
    } else {
        picked.to_string()
    }
}

/// The Source category's tabs (FR-006). Screens and Windows exist on Windows only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceTab {
    Devices,
    Screens,
    Windows,
}

impl SourceTab {
    /// The tab at the tab row's `index` (0 Devices, 1 Screens, 2 Windows).
    pub fn at(index: i32) -> SourceTab {
        match index {
            1 => SourceTab::Screens,
            2 => SourceTab::Windows,
            _ => SourceTab::Devices,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            SourceTab::Devices => 0,
            SourceTab::Screens => 1,
            SourceTab::Windows => 2,
        }
    }
}

/// The panel whose Source category shows the cards: only one panel is open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Record,
    Stream,
}

/// The tab the panel opens on (recording FR-014, direct link FR-007): Screens when a listed screen
/// is the saved choice, else Devices (a window choice is never saved; a screen not listed falls
/// back to the device).
pub fn initial_tab<'a>(saved: impl Into<SavedSource<'a>>, screens: &[Screen]) -> SourceTab {
    let saved = saved.into();
    if saved.source == RecordSource::Screen && screens.iter().any(|screen| screen.path == saved.screen) {
        SourceTab::Screens
    } else {
        SourceTab::Devices
    }
}

/// The Linux **Screen or window** tab's index in the tab row (FR-006).
pub const CAST_TAB: i32 = 1;

/// Linux: the panel opens on **Screen or window** when the saved source is the portal's and the
/// desktop has a picker, else on Devices (FR-014).
pub fn initial_cast_tab<'a>(saved: impl Into<SavedSource<'a>>, available: bool) -> i32 {
    if available && saved.into().source == RecordSource::Screen {
        CAST_TAB
    } else {
        SourceTab::Devices.index()
    }
}

/// The size of the session that takes the Linux card's image: the image box `box_width` logical
/// pixels wide at `scale`, 16:9, both even (the scaled NV12 needs even sizes), at least 2 × 2.
pub fn cast_image_size(box_width: f32, scale: f32) -> (u32, u32) {
    let even = |value: f32| ((value / 2.0).round() as u32 * 2).max(2);
    let width = even(box_width * scale);
    (width, even(width as f32 * 9.0 / 16.0))
}

/// A card of the **Screens** tab (FR-008): its shown name, its size and refresh rate (the aspect
/// tag comes from the size), and whether it is the chosen screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenCard {
    pub path: String,
    pub name: ShownName,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub chosen: bool,
}

/// The **Screens** tab's cards, in the order of `screens`. The chosen screen is the saved one
/// (`recording.screen` or `live.screen` with `source = "screen"`), unless a window is picked in
/// this run.
pub fn screen_cards<'a>(screens: &[Screen], window_picked: bool, saved: impl Into<SavedSource<'a>>) -> Vec<ScreenCard> {
    let saved = saved.into();
    let chosen =
        |screen: &Screen| !window_picked && saved.source == RecordSource::Screen && saved.screen == screen.path;
    screens
        .iter()
        .zip(recording::screen_names(screens))
        .map(|(screen, name)| ScreenCard {
            path: screen.path.clone(),
            name,
            width: screen.width,
            height: screen.height,
            refresh_hz: screen.refresh_hz,
            chosen: chosen(screen),
        })
        .collect()
}

/// A card of the **Windows** tab (FR-008): its title, its size, whether it is minimized (its app
/// icon then shows in place of the image) and whether it is the window picked in this run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCard {
    pub handle: u64,
    pub name: ShownName,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
    pub chosen: bool,
}

/// The **Windows** tab's cards, in the order of `windows`.
pub fn window_cards(windows: &[Window], picked: Option<u64>) -> Vec<WindowCard> {
    windows
        .iter()
        .map(|window| WindowCard {
            handle: window.handle,
            name: recording::window_name(window),
            width: window.width,
            height: window.height,
            minimized: window.minimized,
            chosen: picked == Some(window.handle),
        })
        .collect()
}

/// A new list in the order the cards already show (FR-009, "cards keeping their places"): the
/// items shown before keep their order, those that left are dropped, new ones go at the end in
/// the list's order.
pub fn keep_places<T, K: PartialEq>(shown: &[T], list: Vec<T>, key: impl Fn(&T) -> K) -> Vec<T> {
    let place = |item: &T| {
        let wanted = key(item);
        shown.iter().position(|old| key(old) == wanted).unwrap_or(usize::MAX)
    };
    let mut placed: Vec<(usize, usize, T)> = list
        .into_iter()
        .enumerate()
        .map(|(index, item)| (place(&item), index, item))
        .collect();
    placed.sort_by_key(|(place, index, _)| (*place, *index));
    placed.into_iter().map(|(_, _, item)| item).collect()
}

/// The screens in the order the Screens tab shows them first: by their place on the desktop, left
/// to right, then top to bottom (as "Screen N" counts them).
pub fn by_place(mut screens: Vec<Screen>) -> Vec<Screen> {
    screens.sort_by_key(|screen| (screen.left, screen.top));
    screens
}

/// The items whose preview images the shown tab needs (FR-009): every screen on Screens, every
/// window not minimized on Windows (a minimized one shows its app icon and gives no frame);
/// nothing while no card tab shows.
pub fn thumbnail_items(shown: Option<SourceTab>, screens: &[Screen], windows: &[Window]) -> Vec<Thumbnail> {
    match shown {
        Some(SourceTab::Screens) => screens.iter().map(|s| Thumbnail::Screen(s.path.clone())).collect(),
        Some(SourceTab::Windows) => windows
            .iter()
            .filter(|w| !w.minimized)
            .map(|w| Thumbnail::Window(w.handle))
            .collect(),
        Some(SourceTab::Devices) | None => Vec::new(),
    }
}

/// The card tab that shows, if any: the panel open on the Source category with Screens or Windows
/// chosen (FR-009: nothing is captured otherwise).
pub fn shown_tab(open: bool, source_category: bool, tab: SourceTab) -> Option<SourceTab> {
    (open && source_category && tab != SourceTab::Devices).then_some(tab)
}

/// A square icon shrunk to `size` × `size` pixels by averaging the pixels each output pixel covers,
/// weighted by their alpha, so an icon shows sharp at the exact pixel size the screen draws it
/// (Slint's software renderer samples a larger image without averaging). An icon already that
/// small or smaller is kept.
pub fn shrink_icon(icon: &Rgba, size: u32) -> Rgba {
    let size = size.max(1);
    if icon.width <= size || icon.height <= size || icon.pixels.len() < (icon.width * icon.height * 4) as usize {
        return icon.clone();
    }
    let (width, height, out) = (icon.width as usize, icon.height as usize, size as usize);
    let span = |index: usize, total: usize| {
        let start = index * total / out;
        (start, ((index + 1) * total / out).max(start + 1).min(total))
    };
    let mut pixels = Vec::with_capacity(out * out * 4);
    for oy in 0..out {
        let (y0, y1) = span(oy, height);
        for ox in 0..out {
            let (x0, x1) = span(ox, width);
            let (mut color, mut alpha) = ([0u64; 3], 0u64);
            for y in y0..y1 {
                for pixel in icon.pixels[(y * width + x0) * 4..(y * width + x1) * 4]
                    .as_chunks::<4>()
                    .0
                {
                    let a = u64::from(pixel[3]);
                    for (total, value) in color.iter_mut().zip(pixel) {
                        *total += u64::from(*value) * a;
                    }
                    alpha += a;
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u64;
            let channel = |c: usize| (color[c] + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
            pixels.extend_from_slice(&[channel(0), channel(1), channel(2), ((alpha + count / 2) / count) as u8]);
        }
    }
    Rgba {
        width: size,
        height: size,
        pixels,
    }
}

/// The corner radius, in the image's pixels, that shows as `radius` logical pixels once the image
/// is fitted (`image-fit: contain`) into a 16:9 box `box_width` logical pixels wide.
pub fn image_radius(width: u32, height: u32, box_width: f32, radius: f32) -> f32 {
    if width == 0 || height == 0 || box_width <= 0.0 {
        return 0.0;
    }
    let (width, height) = (width as f32, height as f32);
    let fitted = box_width.min(box_width * 9.0 / 16.0 * width / height);
    radius * width / fitted
}

/// Makes the image's corners round with `radius` pixels, the edge antialiased (FR-008's cards; the
/// software renderer does not clip an image to a rounded box).
pub fn round_corners(image: &mut Rgba, radius: f32) {
    let (width, height) = (image.width as usize, image.height as usize);
    let radius = radius.min(width as f32 / 2.0).min(height as f32 / 2.0);
    if radius <= 0.0 || image.pixels.len() < width * height * 4 {
        return;
    }
    let reach = radius.ceil() as usize;
    for y in (0..reach).chain(height.saturating_sub(reach).max(reach)..height) {
        for x in (0..reach).chain(width.saturating_sub(reach).max(reach)..width) {
            // The pixel's center against the corner circle's center.
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let cx = if px < radius { radius } else { width as f32 - radius };
            let cy = if py < radius { radius } else { height as f32 - radius };
            if (px < radius || px > width as f32 - radius) && (py < radius || py > height as f32 - radius) {
                let distance = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
                let alpha = &mut image.pixels[(y * width + x) * 4 + 3];
                *alpha = (f32::from(*alpha) * coverage).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use settings::Settings;

    fn screen(path: &str, model: &str, left: i32, top: i32) -> Screen {
        Screen {
            path: path.into(),
            model: model.into(),
            left,
            top,
            width: 1920,
            height: 1080,
            refresh_hz: 144,
            handle: 1,
        }
    }

    fn window(handle: u64, title: &str, minimized: bool) -> Window {
        Window {
            handle,
            process_id: 7,
            app: "app".into(),
            title: title.into(),
            icon: None,
            width: 1280,
            height: 720,
            minimized,
            screen: 1,
        }
    }

    #[test]
    fn the_tab_opens_on_screens_only_for_a_listed_saved_screen() {
        let screens = [screen("a", "27G2G4", 0, 0)];
        let mut settings = Settings::default();
        assert_eq!(initial_tab(&settings.recording, &screens), SourceTab::Devices);
        settings.recording.source = RecordSource::Screen;
        settings.recording.screen = "a".into();
        assert_eq!(initial_tab(&settings.recording, &screens), SourceTab::Screens);
        // The screen is gone: the device.
        assert_eq!(initial_tab(&settings.recording, &[]), SourceTab::Devices);
        settings.recording.screen = "b".into();
        assert_eq!(initial_tab(&settings.recording, &screens), SourceTab::Devices);
        for tab in [SourceTab::Devices, SourceTab::Screens, SourceTab::Windows] {
            assert_eq!(SourceTab::at(tab.index()), tab);
        }
        assert_eq!(SourceTab::at(7), SourceTab::Devices);
    }

    #[test]
    fn each_panel_reads_its_own_saved_screen() {
        let screens = [screen("a", "27G2G4", 0, 0), screen("b", "C24FG7x", 1920, 0)];
        let mut settings = Settings::default();
        settings.recording.source = RecordSource::Screen;
        settings.recording.screen = "a".into();
        settings.live.source = RecordSource::Screen;
        settings.live.screen = "b".into();
        let chosen = |cards: Vec<ScreenCard>| cards.into_iter().find(|c| c.chosen).map(|c| c.path);
        assert_eq!(
            chosen(screen_cards(&screens, false, &settings.recording)),
            Some("a".into())
        );
        assert_eq!(chosen(screen_cards(&screens, false, &settings.live)), Some("b".into()));
        // The live streams a device: the Stream panel opens on Devices, the Record panel on Screens.
        settings.live.source = RecordSource::Device;
        assert_eq!(initial_tab(&settings.live, &screens), SourceTab::Devices);
        assert_eq!(initial_tab(&settings.recording, &screens), SourceTab::Screens);
        assert_eq!(initial_cast_tab(&settings.live, true), 0);
        assert_eq!(initial_cast_tab(&settings.recording, true), CAST_TAB);
    }

    #[test]
    fn linux_opens_on_screen_or_window_for_a_saved_portal_source() {
        let mut settings = Settings::default();
        assert_eq!(initial_cast_tab(&settings.recording, true), 0);
        settings.recording.source = RecordSource::Screen;
        assert_eq!(initial_cast_tab(&settings.recording, true), CAST_TAB);
        // No picker on this desktop: the device.
        assert_eq!(initial_cast_tab(&settings.recording, false), 0);
    }

    #[test]
    fn the_card_image_is_taken_at_the_box_pixels() {
        assert_eq!(cast_image_size(220.0, 1.0), (220, 124));
        assert_eq!(cast_image_size(220.0, 1.25), (276, 156));
        assert_eq!(cast_image_size(220.0, 2.0), (440, 248));
        assert_eq!(cast_image_size(0.0, 1.0), (2, 2));
    }

    #[test]
    fn screen_cards_name_and_check_the_saved_screen() {
        let screens = by_place(vec![
            screen("right", "27G2G4", 1920, 0),
            screen("left", "", -1920, 0),
            screen("middle", "C24FG7x", 0, 0),
        ]);
        let mut settings = Settings::default();
        settings.recording.source = RecordSource::Screen;
        settings.recording.screen = "middle".into();
        let cards = screen_cards(&screens, false, &settings.recording);
        let shown: Vec<(&str, &ShownName, bool)> = cards.iter().map(|c| (c.path.as_str(), &c.name, c.chosen)).collect();
        assert_eq!(
            shown,
            [
                ("left", &ShownName::ScreenNumber(1), false),
                ("middle", &ShownName::Given("C24FG7x".into()), true),
                ("right", &ShownName::Given("27G2G4".into()), false),
            ]
        );
        assert_eq!(
            (cards[0].width, cards[0].height, cards[0].refresh_hz),
            (1920, 1080, 144)
        );
        // A window picked: no screen is chosen.
        assert!(
            screen_cards(&screens, true, &settings.recording)
                .iter()
                .all(|c| !c.chosen)
        );
        // The device saved: none either.
        settings.recording.source = RecordSource::Device;
        assert!(
            screen_cards(&screens, false, &settings.recording)
                .iter()
                .all(|c| !c.chosen)
        );
    }

    #[test]
    fn window_cards_show_the_title_size_and_the_picked_one() {
        let windows = [window(5, "Steam", false), window(9, "Videos", true)];
        let cards = window_cards(&windows, Some(9));
        assert_eq!(cards[0].name, ShownName::Given("Steam".into()));
        assert_eq!((cards[0].width, cards[0].height), (1280, 720));
        assert_eq!((cards[0].minimized, cards[0].chosen), (false, false));
        assert_eq!((cards[1].minimized, cards[1].chosen), (true, true));
        assert!(window_cards(&windows, None).iter().all(|c| !c.chosen));
    }

    #[test]
    fn cards_keep_their_places_and_new_ones_go_last() {
        let shown = [3, 1, 2];
        // The system now lists 2 first, 1 is gone, 4 and 0 are new.
        assert_eq!(keep_places(&shown, vec![2, 4, 3, 0], |n| *n), vec![3, 2, 4, 0]);
        assert_eq!(keep_places(&[], vec![2, 1], |n| *n), vec![2, 1]);
        assert_eq!(keep_places(&shown, Vec::new(), |n| *n), Vec::<i32>::new());
    }

    #[test]
    fn preview_images_only_for_the_shown_card_tab() {
        let screens = [screen("a", "A", 0, 0), screen("b", "B", 1920, 0)];
        let windows = [window(5, "Steam", false), window(9, "Videos", true)];
        assert_eq!(
            thumbnail_items(Some(SourceTab::Screens), &screens, &windows),
            [Thumbnail::Screen("a".into()), Thumbnail::Screen("b".into())]
        );
        // The minimized window shows its icon: no capture.
        assert_eq!(
            thumbnail_items(Some(SourceTab::Windows), &screens, &windows),
            [Thumbnail::Window(5)]
        );
        assert!(thumbnail_items(Some(SourceTab::Devices), &screens, &windows).is_empty());
        assert!(thumbnail_items(None, &screens, &windows).is_empty());
    }

    #[test]
    fn a_card_tab_shows_only_in_the_open_panels_source_category() {
        assert_eq!(shown_tab(true, true, SourceTab::Windows), Some(SourceTab::Windows));
        assert_eq!(shown_tab(true, true, SourceTab::Screens), Some(SourceTab::Screens));
        assert_eq!(shown_tab(true, true, SourceTab::Devices), None);
        assert_eq!(shown_tab(false, true, SourceTab::Screens), None);
        assert_eq!(shown_tab(true, false, SourceTab::Screens), None);
    }

    fn filled(width: u32, height: u32, pixel: [u8; 4]) -> Rgba {
        Rgba {
            width,
            height,
            pixels: pixel.repeat((width * height) as usize),
        }
    }

    #[test]
    fn an_icon_shrinks_by_averaging_weighted_by_alpha() {
        // Left half opaque red, right half transparent: the shrunk pixel is red, half covered.
        let mut icon = filled(4, 4, [0, 0, 0, 0]);
        for y in 0..4 {
            for x in 0..2 {
                icon.pixels[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        let small = shrink_icon(&icon, 1);
        assert_eq!((small.width, small.height), (1, 1));
        assert_eq!(small.pixels, vec![255, 0, 0, 128]);
        let half = shrink_icon(&icon, 2);
        assert_eq!(half.pixels, [[255, 0, 0, 255], [0, 0, 0, 0]].concat().repeat(2));
        // Never enlarged.
        assert_eq!(shrink_icon(&icon, 8), icon);
    }

    #[test]
    fn the_radius_follows_the_fitted_image() {
        // A 16:9 image fills the box: 320 px shown on 160 logical px, radius doubles.
        assert_eq!(image_radius(320, 180, 160.0, 8.0), 16.0);
        // A square image fits the box's height (90 logical px for 160 wide).
        assert_eq!(image_radius(90, 90, 160.0, 8.0), 8.0);
        // A wide image fits the box's width.
        assert_eq!(image_radius(320, 100, 160.0, 8.0), 16.0);
        assert_eq!(image_radius(0, 100, 160.0, 8.0), 0.0);
        assert_eq!(image_radius(320, 180, 0.0, 8.0), 0.0);
    }

    #[test]
    fn corners_turn_transparent_and_the_middle_stays() {
        let mut image = filled(20, 10, [9, 9, 9, 255]);
        round_corners(&mut image, 4.0);
        let alpha = |x: usize, y: usize| image.pixels[(y * 20 + x) * 4 + 3];
        for (x, y) in [(0, 0), (19, 0), (0, 9), (19, 9)] {
            assert_eq!(alpha(x, y), 0, "corner {x},{y}");
        }
        for (x, y) in [(10, 0), (0, 5), (10, 5), (19, 5), (10, 9), (4, 4)] {
            assert_eq!(alpha(x, y), 255, "inside {x},{y}");
        }
        // The edge is antialiased: a pixel the circle crosses is partly covered.
        assert!((1..255).contains(&alpha(1, 1)), "edge {}", alpha(1, 1));
        // No radius: untouched.
        let mut plain = filled(4, 4, [1, 2, 3, 255]);
        round_corners(&mut plain, 0.0);
        assert_eq!(plain, filled(4, 4, [1, 2, 3, 255]));
    }
}
