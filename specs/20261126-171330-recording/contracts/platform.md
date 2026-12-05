# Contract: Platform Layer (additions)

New public items of `crates/platform` (constitution IV: the only crate with OS calls). Each has a
Windows and a Linux implementation, or a documented absence; the app sees this interface only.
Every call returns at once or runs on the platform's own threads; results come through
callbacks, as the existing audio and hotkey modules do.

## Screens and windows (`capture.rs`, Windows; research R7, R21)

```rust
pub struct Screen { pub path: String, pub model: String, pub left: i32, pub top: i32,
                    pub width: u32, pub height: u32, pub refresh_hz: u32,
                    pub handle: u64 /* HMONITOR */ }
pub struct Window { pub handle: u64 /* HWND */, pub process_id: u32, pub app: String,
                    pub title: String, pub icon: Option<Rgba>, pub width: u32, pub height: u32,
                    pub minimized: bool, pub screen: u64 /* HMONITOR holding most of it */ }
pub struct Rgba { pub width: u32, pub height: u32, pub pixels: Vec<u8> }
/// A window's icon is 64 × 64: the executable's, else the window's (research R7).

/// Windows only; Linux returns empty lists (the portal is used instead).
pub fn screens() -> Vec<Screen>;
pub fn windows() -> Vec<Window>;
/// Whether a window still exists and whether it is minimized (polled every 250 ms while it is
/// recorded).
pub fn window_state(handle: u64) -> Option<WindowState /* Normal | Minimized */>;

/// In every build (the app has no platform conditions); on Linux `on_image` is never called.
pub enum Thumbnail { Screen(String /* path */), Window(u64) }
pub struct Thumbnails { /* worker thread, at most 4 captures at a time */ }
impl Thumbnails {
    pub fn start(on_image: impl Fn(Thumbnail, Rgba) + Send + Sync + 'static) -> Thumbnails;
    /// The items to refresh about every 2 s; an empty list stops capturing (FR-009).
    pub fn set(&self, items: Vec<Thumbnail>);
}
```

## Screen sharing portal (`screencast.rs`, Linux; research R9)

```rust
pub enum CastKind { Monitor, Window }
pub struct Cast { pub fd: OwnedFd /* Linux only */, pub node: u32, pub kind: CastKind,
                  pub name: String, pub width: u32, pub height: u32 }
impl Cast {
    /// The remote's raw descriptor for capture::ScreenSource::Portal, in every build (-1 where
    /// there is no portal): the app has no platform conditions.
    pub fn raw_fd(&self) -> i32;
}
pub enum CastEvent {
    /// The picker was answered (or skipped with a valid token); `token` replaces the saved one.
    Started { cast: Cast, token: Option<String> },
    Cancelled,
    /// The system stopped the sharing (its indicator).
    Closed,
    /// No ScreenCast portal (degraded state, research R9).
    Unavailable,
    Failed(String),
}
pub struct ScreenCast { /* one portal session */ }
impl ScreenCast {
    pub fn available() -> bool;
    /// Opens the picker (`token` None or stale) or restores the saved source.
    pub fn start(token: Option<String>, on_event: impl Fn(CastEvent) + Send + Sync + 'static) -> ScreenCast;
    pub fn close(&mut self);
}
```

On Windows `available()` is false and `start` reports `Unavailable`.

Each cast has its own bus connection and `screencast` thread; the callback runs there and must not
call `close()`. `close()` closes the portal session (and the picker, if open) and the connection,
which ends the thread; no event comes after it. `name` is empty: KDE's and GNOME's portals give no
source name. `width` and `height` are the portal's `size`, 0 when it gives none (KDE gives none for
a window): read the size from the stream's caps. A token the portal refuses (`InvalidArgument`) is
dropped and the picker shown. Closing a shared window ends the session (`Closed`).

## Apps (`apps.rs`; research R10, R11, R13)

```rust
pub enum AppState { Playing, Open }
pub struct App { pub key: String, pub name: String, pub icon: Option<Rgba>, pub state: AppState }
pub struct AppWatcher { /* Windows: audio sessions + windows; Linux: PipeWire stream nodes */ }
impl AppWatcher {
    /// Reports the full list on start and on every change (at most every 500 ms).
    pub fn start(on_apps: impl Fn(Vec<App>) + Send + Sync + 'static) -> AppWatcher;
}
/// The icon of an app known by key only (a Closed app), when it can be found.
pub fn app_icon(key: &str) -> Option<Rgba>;
```

CapturaX itself is never listed.

## Audio capture (`audio.rs` additions; research R2, R10–R12)

```rust
pub trait Samples: Send + Sync {
    /// `captured`: the capture time of the first sample (QPC position / pw_stream_get_time).
    fn on_input(&self, samples: &[f32], format: Format, captured: Instant);   // gains `captured`
    fn fill(&self, out: &mut [f32], format: Format);
}

/// System comes in parts: Windows (one per app), not Linux (one stream from its sink).
pub const SYSTEM_IN_PARTS: bool;
pub enum CaptureTarget {
    /// An audio input endpoint, shared mode.
    Input(String),
    /// Every app except these keys (and CapturaX): Windows one include stream per app, summed
    /// by the caller from `Part`s; Linux one stream from the app's own virtual sink.
    System { exclude: Vec<String> },
    /// One app by key: Windows one part per process tree; Linux one part, the app's nodes linked
    /// into its own virtual sink (research R11).
    App(String),
}
pub enum CaptureEvent {
    /// `format`: what the device runs in; each `on_samples` call carries the samples' own.
    Opened { format: Format },
    /// Windows System and App: a stream for one process tree joined or left (the caller adds or
    /// removes a mixer input). Linux App: part 1 after `Opened`, never removed. `part` identifies it in `on_samples`; ids are never reused.
    /// `Opened` comes first (the capture is ready; 48 kHz stereo f32 asked of each stream), then
    /// parts as apps open sessions and leave; `close()` removes none (`Closed` ends them all).
    PartAdded(u64), PartRemoved(u64),
    /// Final: a capture is not reopened (the device left: `Gone`); the caller opens a new one.
    Error(AudioError),
    Closed,
}
pub trait CaptureSamples: Send + Sync {
    /// `part` is 0 for a single stream.
    fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant);
}
pub struct Capture { /* … */ }
impl Capture {
    pub fn open(target: CaptureTarget, samples: Arc<dyn CaptureSamples>,
                on_event: impl Fn(CaptureEvent) + Send + Sync + 'static) -> Capture;
    /// System: a new exclusion list while recording is not allowed (FR-004); used between
    /// recordings only.
    pub fn close(&mut self);
}
```

## Status (`tray.rs`, `taskbar.rs`; research R15)

```rust
impl Tray {
    pub fn set_recording(&self, recording: bool);       // icon variant + menu item text
}
pub enum TrayEvent { /* existing */ Record }           // the menu's Record / Stop recording

/// Windows: ITaskbarList3::SetOverlayIcon on the window; Linux: no-op.
pub fn set_taskbar_recording(window: &Window, recording: bool, description: &str);
```

## Files (`files.rs` additions; research R16)

```rust
pub fn videos_folder() -> Option<PathBuf>;              // FOLDERID_Videos / XDG_VIDEOS_DIR
pub fn free_space(folder: &Path) -> Option<u64>;        // bytes available to the user
// An executable for Add app and Choose apps (FR-017, FR-020): Windows `IFileOpenDialog` filtered
// on `.exe`, Linux the portal's file chooser (any file); `done` gets None when cancelled. As
// `pick_folder`: false when the dialog could not open.
pub fn pick_executable(owner: &Window, done: impl FnOnce(Option<PathBuf>) + Send + 'static) -> bool;
// The name shown for an executable picked by path: Windows its `FileDescription`, else None.
pub fn executable_name(path: &Path) -> Option<String>;
```

`files::show_in_folder` (spec #5) is reused for **Show** (FR-032).
