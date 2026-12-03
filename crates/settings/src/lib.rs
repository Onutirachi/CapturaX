//! The CapturaX settings file (contracts/settings-file.md of the app shell spec): the settings and
//! their lenient reading, loading and atomic saving, and the store that saves after each change.

pub mod file;
pub mod location;
mod model;
mod store;

pub use file::LoadOutcome;
pub use location::{FileTimes, Location, LocationKind};
pub use model::{
    AUDIO_DEVICES_LIMIT, Arrangement, Audio, AudioDevice, AudioSource, AudioSourceKind, BOTTOM_RIGHT, Background,
    BubbleKind, CORNER_KEYS, ColorRange, DEFAULT_EXCLUDE, DEFAULT_FOLDER, DEFAULT_RECORD_KEY, DEFAULT_RECORD_VOLUME,
    DEFAULT_SCREENSHOT_KEY, DEFAULT_VOLUME, DEVICES_LIMIT, DeviceChoices, FpsDisplay, General, Hotkeys, KnownApp,
    LanguageSetting, LatencyDisplay, MIN_HEIGHT, MIN_WIDTH, ModeDisplay, NotificationPosition, Overlay, Presentation,
    Preview, RECENT_LIMIT, RECORD_BITRATE_MBPS, RECORD_FPS, RECORD_HEIGHTS, RECORD_SOURCES_LIMIT, RecordCategory,
    RecordCodec, RecordSource, Recording, RecordingDisplay, Settings, Shadow, ThemeSetting, VERSION, WindowSettings,
};
pub use store::Store;

/// The settings file's name.
pub const FILE_NAME: &str = "capturax.toml";
