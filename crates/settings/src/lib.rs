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
    BubbleKind, CORNER_KEYS, ColorRange, ColorStandard, DEFAULT_FOLDER, DEFAULT_LIVE_KEY, DEFAULT_RECORD_KEY,
    DEFAULT_RECORD_VOLUME, DEFAULT_SCREENSHOT_KEY, DEFAULT_STREAMING_PORT, DEFAULT_VOLUME, DEVICES_LIMIT,
    DeviceChoices, FpsDisplay, General, Hotkeys, KnownApp, LIVE_BITRATE_MBPS, LIVE_FPS, LIVE_HEIGHTS,
    LIVE_PASSWORD_MAX, LIVE_VIEWER_LIMITS, LanguageSetting, LatencyDisplay, Live, LiveCategory, LiveDisplay, LiveLink,
    MIN_HEIGHT, MIN_WIDTH, ModeDisplay, NotificationPosition, Opening, OpeningKind, Overlay, Presentation, Preview,
    RECENT_LIMIT, RECORD_BITRATE_MBPS, RECORD_FPS, RECORD_HEIGHTS, RECORD_SOURCES_LIMIT, RecordCategory, RecordCodec,
    RecordSource, Recording, RecordingDisplay, STREAMING_PORTS, Settings, Shadow, Streaming, ThemeSetting, VERSION,
    WindowSettings, cut_password, is_public_address,
};
pub use store::Store;
pub use toml::Table;

/// The settings file's name.
pub const FILE_NAME: &str = "capturax.toml";
