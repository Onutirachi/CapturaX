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
    /// The `HMONITOR` of the screen holding most of the window (the nearest one when it is off
    /// every screen): its refresh is the window's native rate (recording FR-023).
    pub screen: u64,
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

/// A screen or window whose preview image the Screens and Windows tabs show (research R21).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Thumbnail {
    /// A screen by its device path ([`Screen::path`]).
    Screen(String),
    /// A window by its handle ([`Window::handle`]).
    Window(u64),
}

/// Preview images of screens and windows taken on worker threads (Windows, research R21): one
/// Windows Graphics Capture frame per item about every 2 s, at most 4 at a time, without the
/// capture border or the cursor, scaled to at most 320 px wide. On Linux it exists so the app needs
/// no platform condition, and never gives an image: the portal card shows the stream's first
/// frame.
pub struct Thumbnails(os::thumbnails::Thumbnails);

impl Thumbnails {
    /// Starts the worker, idle until [`Thumbnails::set`] gives it items. `on_image` is called on a
    /// worker thread for each image taken; an item that gives no frame (a minimized window, a
    /// screen that left) is skipped until its next turn.
    pub fn start(on_image: impl Fn(Thumbnail, Rgba) + Send + Sync + 'static) -> Thumbnails {
        Thumbnails(os::thumbnails::Thumbnails::start(on_image))
    }

    /// The items to refresh about every 2 s; new ones are taken at once. An empty list stops
    /// capturing (FR-009).
    pub fn set(&self, items: Vec<Thumbnail>) {
        self.0.set(items);
    }
}

/// What a full-rate capture takes (Windows; direct link FR-043, research R21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuTarget {
    /// A screen by its current `HMONITOR`.
    Monitor { handle: u64 },
    /// A window by its `HWND`: its client area, or with `title_bar` the whole window.
    Window { handle: u64, title_bar: bool },
}

/// The Direct3D 11 device of a capture ([`GpuCapture::start`]).
pub struct GpuDevice {
    #[cfg(windows)]
    device: os::gpu_capture::Device,
    context: gst::Context,
}

impl GpuDevice {
    /// A device on the graphics card `card` ([`crate::GraphicsCard::luid`]), or on the default one:
    /// for None, and for a card that is not there. An error on Linux.
    pub fn new(card: Option<i64>) -> Result<GpuDevice, String> {
        #[cfg(windows)]
        {
            let device =
                os::gpu_capture::Device::new(card).map_err(|error| format!("no Direct3D 11 device: {error}"))?;
            let context = device.gst_context();
            Ok(GpuDevice { device, context })
        }
        #[cfg(not(windows))]
        {
            let _ = card;
            Err("no Direct3D 11 on this system".into())
        }
    }

    /// The graphics card it is on.
    pub fn card(&self) -> i64 {
        #[cfg(windows)]
        return self.device.card();
        #[cfg(not(windows))]
        0
    }

    /// The device as GStreamer's context (`gst.d3d11.device.handle`). The pipeline the pictures go
    /// to must have it before it plays: with another device it copies pictures not written yet
    /// (compatibility FR-009).
    pub fn context(&self) -> gst::Context {
        self.context.clone()
    }
}

/// A screen or window captured through Windows Graphics Capture at the screen's full rate
/// (direct link FR-043, research R21): each new picture as it is composed, on the GPU, without
/// the capture border; with the cursor for a screen, for a window only while its app is in front
/// (hardening FR-008). Stops when dropped. Not on Linux.
pub struct GpuCapture(#[cfg(windows)] os::gpu_capture::Capture);

impl GpuCapture {
    /// Whether this system captures at the full rate: Windows 11 24H2 or later
    /// (`GraphicsCaptureSession.MinUpdateInterval`). False on Linux.
    pub fn full_rate() -> bool {
        #[cfg(windows)]
        return os::gpu_capture::full_rate();
        #[cfg(not(windows))]
        false
    }

    /// Starts capturing `target` on `device` for a `fps` output: at most two pictures a frame period
    /// come. None leaves Windows its own pace, about 60 a second, as before Windows 11 24H2. `on_picture` runs on a system thread for each new picture (none while nothing changes or a
    /// window is minimized): a buffer of one `D3D11Memory` (B8G8R8A8, shareable with Direct3D 12
    /// on the GPU; its texture is reused once the buffer is freed), its size and when Windows
    /// composed it. `on_closed` runs once when the window closes, the screen leaves or the
    /// graphics device is lost (a driver reset or update, hardening FR-006).
    pub fn start(
        device: GpuDevice,
        target: GpuTarget,
        fps: Option<u32>,
        on_picture: impl Fn(gst::Buffer, (u32, u32), std::time::Instant) + Send + Sync + 'static,
        on_closed: impl Fn() + Send + Sync + 'static,
    ) -> Result<GpuCapture, String> {
        #[cfg(windows)]
        return os::gpu_capture::Capture::start(device.device, target, fps, on_picture, on_closed)
            .map(GpuCapture)
            .map_err(|error| format!("cannot capture {target:?}: {error}"));
        #[cfg(not(windows))]
        {
            let _ = (device, fps, on_picture, on_closed);
            Err(format!("cannot capture {target:?} on this system"))
        }
    }

    /// Whether Windows refused this window's full rate: about 60 pictures a second at most
    /// (source fixes FR-009).
    pub fn limited(&self) -> bool {
        #[cfg(windows)]
        return self.0.limited();
        #[cfg(not(windows))]
        false
    }
}

/// Whether Windows Graphics Capture gives about 60 pictures a second at most here: Windows before 11
/// 24H2, without `MinUpdateInterval` (compatibility FR-005a). False on Linux, which has none.
pub fn rate_capped() -> bool {
    cfg!(windows) && !GpuCapture::full_rate()
}

/// `MinUpdateInterval` for a `fps` output, in 100 ns units: half the frame period, at least 1 ms
/// (OBS, Apollo; below 1 ms Windows falls back to its default pacing).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn min_update_interval_100ns(fps: u32) -> i64 {
    (10_000_000 / (2 * i64::from(fps.max(1)))).max(10_000)
}

/// A window's client area inside the picture Windows Graphics Capture gives of it (the window's
/// extended frame bounds), physical pixels: its top left corner and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) struct ClientArea {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// A region of a picture to copy: `left..right` × `top..bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) struct CropBox {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// The region of a `width × height` window picture to copy for its client area (FR-011a): the
/// client area clipped to the picture; the whole picture when the area is unknown. None when
/// nothing is left (a minimized window).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn client_box(client: Option<ClientArea>, width: u32, height: u32) -> Option<CropBox> {
    let Some(client) = client else {
        return Some(CropBox {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        });
    };
    let clip = |start: i32, size: u32, limit: u32| {
        let first = u32::try_from(start.max(0)).unwrap_or(0).min(limit);
        let end = i64::from(start) + i64::from(size);
        let last = u32::try_from(end.clamp(0, i64::from(limit))).unwrap_or(0);
        (first, last)
    };
    let (left, right) = clip(client.left, client.width, width);
    let (top, bottom) = clip(client.top, client.height, height);
    (right > left && bottom > top).then_some(CropBox {
        left,
        top,
        right,
        bottom,
    })
}

/// Whether a picture of a window just restored still holds only its minimized caption: less than
/// half of its client area in either direction (hardening FR-010b).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn only_caption(client: ClientArea, crop: CropBox) -> bool {
    let (width, height) = (
        crop.right.saturating_sub(crop.left),
        crop.bottom.saturating_sub(crop.top),
    );
    width < client.width / 2 || height < client.height / 2
}

/// How often each item's preview image is taken again (FR-009).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) const THUMBNAIL_PERIOD: std::time::Duration = std::time::Duration::from_secs(2);

/// The widest a preview image is, pixels.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) const THUMBNAIL_WIDTH: u32 = 320;

/// The items whose turn has come at `now` (never tried, or tried `period` ago or more), in the
/// list's order, and how long until the next of the others is due (None when every item is
/// due). `last` holds when each item was last tried.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn due_items<T: Clone + Eq + std::hash::Hash>(
    items: &[T],
    last: &std::collections::HashMap<T, std::time::Instant>,
    now: std::time::Instant,
    period: std::time::Duration,
) -> (Vec<T>, Option<std::time::Duration>) {
    let mut due = Vec::new();
    let mut wait: Option<std::time::Duration> = None;
    for item in items {
        match last.get(item).map(|at| (*at + period).saturating_duration_since(now)) {
            Some(left) if !left.is_zero() => wait = Some(wait.map_or(left, |wait| wait.min(left))),
            _ => due.push(item.clone()),
        }
    }
    (due, wait)
}

/// A preview image's size for a source of `width × height`: at most [`THUMBNAIL_WIDTH`] wide
/// (never wider than the source), the height keeping the aspect, at least 1 × 1.
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn thumbnail_size(width: u32, height: u32) -> (u32, u32) {
    let out_width = width.clamp(1, THUMBNAIL_WIDTH);
    let source_width = u64::from(width.max(1));
    let out_height = (u64::from(height) * u64::from(out_width) + source_width / 2) / source_width;
    (out_width, u32::try_from(out_height).unwrap_or(u32::MAX).max(1))
}

/// Shrinks a B, G, R, A image (rows `pitch` bytes apart) to [`thumbnail_size`] by averaging the
/// source pixels each output pixel covers; the result is opaque RGBA (the capture's alpha is not
/// meaningful).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn shrink_bgra(bgra: &[u8], width: u32, height: u32, pitch: usize) -> Rgba {
    let (out_width, out_height) = thumbnail_size(width, height);
    let (width, height) = (width.max(1) as usize, height.max(1) as usize);
    let (ow, oh) = (out_width as usize, out_height as usize);
    let span = |index: usize, out: usize, total: usize| {
        let start = index * total / out;
        (start, ((index + 1) * total / out).max(start + 1).min(total))
    };
    let mut pixels = Vec::with_capacity(ow * oh * 4);
    for oy in 0..oh {
        let (y0, y1) = span(oy, oh, height);
        for ox in 0..ow {
            let (x0, x1) = span(ox, ow, width);
            let mut sum = [0u32; 3];
            for y in y0..y1 {
                let row = &bgra[y * pitch + x0 * 4..y * pitch + x1 * 4];
                for pixel in row.as_chunks::<4>().0 {
                    for (total, value) in sum.iter_mut().zip(pixel) {
                        *total += u32::from(*value);
                    }
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            let average = |c: usize| ((sum[c] + count / 2) / count) as u8;
            pixels.extend_from_slice(&[average(2), average(1), average(0), 255]);
        }
    }
    Rgba {
        width: out_width,
        height: out_height,
        pixels,
    }
}

/// What the window list reads of a top-level window before keeping it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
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
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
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
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
pub(crate) fn app_key(executable: &str) -> String {
    let name = executable.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    match name.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => name,
    }
}

/// A refresh rate given as a fraction, rounded to the nearest whole hertz; 0 for an unknown rate
/// (a zero denominator).
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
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
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows calls it; tested on every system")
)]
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

    #[test]
    fn new_and_stale_items_are_due_and_the_rest_wait_for_the_soonest() {
        use std::collections::HashMap;
        use std::time::{Duration, Instant};
        let now = Instant::now() + Duration::from_secs(10);
        let period = Duration::from_secs(2);
        let last = HashMap::from([
            ("stale", now - Duration::from_secs(3)),
            ("exact", now - period),
            ("fresh", now - Duration::from_millis(500)),
            ("fresher", now - Duration::from_millis(100)),
        ]);
        let items = ["fresher", "new", "stale", "fresh", "exact"];
        let (due, wait) = due_items(&items, &last, now, period);
        assert_eq!(due, vec!["new", "stale", "exact"]);
        assert_eq!(wait, Some(Duration::from_millis(1500)));
        assert_eq!(due_items(&["new"], &last, now, period), (vec!["new"], None));
        assert_eq!(due_items::<&str>(&[], &last, now, period), (vec![], None));
    }

    #[test]
    fn preview_images_are_at_most_320_wide_keeping_the_aspect() {
        assert_eq!(thumbnail_size(1920, 1080), (320, 180));
        assert_eq!(thumbnail_size(2560, 1080), (320, 135));
        assert_eq!(thumbnail_size(1080, 1920), (320, 569));
        assert_eq!(thumbnail_size(200, 100), (200, 100));
        assert_eq!(thumbnail_size(3000, 1), (320, 1));
        assert_eq!(thumbnail_size(0, 0), (1, 1));
    }

    #[test]
    fn a_small_image_keeps_its_size_and_turns_into_opaque_rgba() {
        // 4 × 1 B, G, R, A in a 20-byte row (4 padding bytes).
        let mut bgra = vec![0u8; 20];
        for (i, pixel) in [[10, 20, 30, 0], [40, 50, 60, 0], [1, 2, 3, 9], [4, 5, 6, 9]]
            .iter()
            .enumerate()
        {
            bgra[i * 4..i * 4 + 4].copy_from_slice(pixel);
        }
        let image = shrink_bgra(&bgra, 4, 1, 20);
        assert_eq!((image.width, image.height), (4, 1));
        assert_eq!(
            image.pixels,
            vec![30, 20, 10, 255, 60, 50, 40, 255, 3, 2, 1, 255, 6, 5, 4, 255]
        );
    }

    #[test]
    fn shrinking_averages_the_pixels_each_output_pixel_covers() {
        // 640 × 2 shrinks to 320 × 1: each output pixel is a 2 × 2 block's mean.
        let pitch = 640 * 4;
        let mut bgra = vec![0u8; pitch * 2];
        for y in 0..2 {
            for x in 0..640 {
                let value = match x {
                    0..320 if (x + y) % 2 == 0 => 100,
                    0..320 => 200,
                    _ => 7,
                };
                bgra[y * pitch + x * 4..y * pitch + x * 4 + 4].copy_from_slice(&[value, value, 0, 0]);
            }
        }
        let image = shrink_bgra(&bgra, 640, 2, pitch);
        assert_eq!((image.width, image.height), (320, 1));
        assert_eq!(&image.pixels[..4], &[0, 150, 150, 255]);
        assert_eq!(&image.pixels[319 * 4..], &[0, 7, 7, 255]);
    }

    #[test]
    fn the_update_interval_is_half_a_frame_and_at_least_a_millisecond() {
        assert_eq!(min_update_interval_100ns(144), 34_722);
        assert_eq!(min_update_interval_100ns(60), 83_333);
        assert_eq!(min_update_interval_100ns(500), 10_000);
        assert_eq!(min_update_interval_100ns(0), 5_000_000);
    }

    #[test]
    fn a_window_picture_is_cropped_to_its_client_area() {
        let area = |left, top, width, height| ClientArea {
            left,
            top,
            width,
            height,
        };
        let crop = |left, top, right, bottom| CropBox {
            left,
            top,
            right,
            bottom,
        };
        // A title bar of 31 pixels and no side borders (Windows 11).
        assert_eq!(
            client_box(Some(area(0, 31, 1280, 689)), 1280, 720),
            Some(crop(0, 31, 1280, 720))
        );
        // Unknown: the whole picture.
        assert_eq!(client_box(None, 800, 600), Some(crop(0, 0, 800, 600)));
        // A client area reaching past the picture (a frame still at the old size) is clipped.
        assert_eq!(
            client_box(Some(area(-2, 31, 1300, 700)), 1280, 720),
            Some(crop(0, 31, 1280, 720))
        );
        // Minimized: nothing.
        assert_eq!(client_box(Some(area(0, 0, 0, 0)), 160, 28), None);
        assert_eq!(client_box(Some(area(200, 31, 100, 100)), 160, 28), None);
        // Chrome restored: its first picture is still the caption's.
        assert!(only_caption(area(0, 0, 1920, 1032), crop(0, 0, 144, 20)));
        assert!(!only_caption(area(0, 0, 1920, 1032), crop(0, 0, 1920, 1032)));
        assert!(!only_caption(area(-2, 31, 1300, 700), crop(0, 31, 1280, 720)));
    }
}
