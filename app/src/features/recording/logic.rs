//! The recording (spec 20261126-171330-recording; code structure T036): the plan rules
//! (data-model.md "Recording settings in effect"), the recording's state machine (data-model.md
//! "Recording") and the feature around it: the encoder table, what the footer and the bubble show,
//! and the order of what the machine asks. Pure: what the executor measured and what the pipeline
//! reported go in, commands for the executor and notes for the others come out. No GStreamer call,
//! no file system call, no settings write but through [`Edit`].
//!
//! The data-model's `WriteFailed` is [`Event::Failed`] with [`RecordError::DiskFull`] or
//! [`RecordError::NotWritable`]: the pipeline reports write errors as failures. A failure while
//! recording finishes the recording at once, since no `Finished` follows it (crates/record).
//!
//! Start chooses the source ([`crate::panels::source`], with what the system and the hubs show
//! read as the event is handled, [`Input`]) and asks the source features to hold it; a source that
//! opens comes back as [`Event::HeldDevice`] or [`Event::HeldScreen`]. The recorder just built is told as [`Note::PipelineBuilt`], the sources'
//! features feed it (the audio taps are the inputs'); and what must follow the sources' release (the
//! recorder dropped, the file removed) waits for [`Event::Released`] after
//! [`Note::RecordingReleasing`], in the machine's order. The end of stream waits only for the sound's
//! taps ([`Note::RecordingStopping`]): the video source stays until the file is finished, as frames
//! captured before Stop may still come (reliability research R4).
//!
//! The Record panel's decisions are in [`panel`]: its rows, the window picked in this run and
//! its Audio list, every choice saved as an [`Edit`].

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use audio::sound::Sound;
use record::encoders::{self, Codec, Encoder, Failure, Vendor};
use record::name::{LocalTime, file_name};
use record::pipeline::{InputMemory, Output, Plan, RECORDING_AUDIO_KBPS, RecordError, RecordEvent, Track, Tracks};
use settings::{RecordCodec, RecordingDisplay};

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::device_source::logic::Change as DeviceChange;
use crate::features::notices::EventNotice;
use crate::features::screen_source::logic::Change as ScreenChange;
use crate::features::source_tabs::logic::Pick;
use crate::panels::DeviceRow;
use crate::panels::audio::{AppChoice, AudioRows, AudioUi, KnownApp, WindowAudio};
use crate::panels::quality::{QualityRows, QualityUi, Reduced};
use crate::panels::running::{StatsAsk, StatsWake};
use crate::panels::source::{self, Found, NoToken, Prepared};
use crate::services::screens::Consumer;

pub mod panel;

pub use panel::{AppTarget, Listed, Part};

/// Start is refused below this much free space in the folder (edge cases).
pub const MIN_FREE: u64 = 1_000_000_000;
/// How long a quit waits for the file to be finished (data-model.md "Recording", `Quit`).
pub const QUIT_LIMIT: Duration = Duration::from_secs(5);
/// How long a start waits for its first frame out of the encoder (recording FR-028), or a live
/// for its first key chunk served (direct link FR-033), before it fails.
pub const START_LIMIT: Duration = Duration::from_secs(5);
/// The System track's title (FR-021).
pub const SYSTEM_TITLE: &str = "System";
/// How often the footer and the bubble show the time and size while recording (FR-003, FR-034).
pub const STATUS_EVERY: Duration = Duration::from_secs(1);

/// The chosen source's video as it will be recorded: for a device its session's mode and range
/// in use; for a screen or window its size and rate (T039, T058 add their rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceVideo {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub format: capture::PixelFormat,
    pub range: capture::Range,
    /// The matrix a device's session reads its frames in; None: the height's (a screen or window).
    pub matrix: Option<capture::Matrix>,
    /// System memory for a device; D3D12 for a screen or window (T040).
    pub memory: InputMemory,
}

/// Why Start was refused (edge cases, T020's notices).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// "Cannot create the folder <folder>".
    FolderNotCreatable(PathBuf),
    /// "Less than 1 GB free in <folder>".
    LowSpace(PathBuf),
    /// No source can be recorded (no device, the chosen screen or window gone).
    NoSource,
    /// "No encoder".
    NoEncoder,
}

/// What the executor measures at Start (data-model.md "Recording"): the folder of the setting,
/// whether it exists or was just made, its free space, the local time and the names already there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measures {
    pub folder: PathBuf,
    pub folder_ready: bool,
    pub free: Option<u64>,
    pub now: LocalTime,
    /// The file names in the folder a recording's name could take (FR-028).
    pub taken: Vec<String>,
}

/// What Start needs: the settings in effect, the source, the table and [`Measures`].
#[derive(Debug, Clone)]
pub struct StartFacts<'a> {
    pub settings: &'a settings::Recording,
    /// The folder of the setting (`io::folder`).
    pub folder: &'a Path,
    /// The folder exists or was just made.
    pub folder_ready: bool,
    /// The folder's free space; none when it cannot be read (Start goes on).
    pub free: Option<u64>,
    /// None when no source is available.
    pub source: Option<SourceVideo>,
    /// The encoder table (crates/record::encoders), in order.
    pub encoders: &'a [Encoder],
    /// The local time of the press, for the file name.
    pub now: LocalTime,
}

/// The checks of Start in order (folder creatable, at least [`MIN_FREE`] free, a source, an
/// encoder), then the recording settings in effect (data-model.md). `exists` says whether a file
/// is already there, for the name's number (FR-028).
pub fn plan(facts: &StartFacts<'_>, exists: impl Fn(&Path) -> bool) -> Result<Plan, Refusal> {
    if !facts.folder_ready {
        return Err(Refusal::FolderNotCreatable(facts.folder.to_path_buf()));
    }
    if facts.free.is_some_and(|free| free < MIN_FREE) {
        return Err(Refusal::LowSpace(facts.folder.to_path_buf()));
    }
    let source = facts.source.ok_or(Refusal::NoSource)?;
    let settings = facts.settings;
    let encoder = encoder(settings.codec, facts.encoders).ok_or(Refusal::NoEncoder)?;
    let chosen = (source.width, source.height);
    let (width, height) = Reduced::of(chosen, &encoder, false).map_or(chosen, |reduced| reduced.size);
    let bitrate_kbps = match settings.bitrate {
        Some(mbps) => mbps * 1000,
        None => record::bitrate::auto_bitrate_kbps(encoder.codec, height, source.fps),
    };
    let name = file_name(facts.now, |name| exists(&facts.folder.join(name)));
    Ok(Plan {
        output: Output::File(facts.folder.join(name)),
        tracks: Tracks::Separate,
        audio_kbps: RECORDING_AUDIO_KBPS,
        // Scaled down when the encoder does not take the source's size (compatibility FR-002).
        input_size: ((width, height) != chosen).then_some(chosen),
        live: false,
        width,
        height,
        fps: source.fps,
        input_format: source.format,
        input_memory: source.memory,
        // The file is always limited range; this is what the input holds (research R6).
        input_range: source.range,
        input_matrix: source.matrix,
        encoder,
        bitrate_kbps,
        sources: tracks(settings),
    })
}

/// The size `plan` makes, when its encoder does not take the source's.
fn reduced(plan: &Plan) -> Option<Reduced> {
    let from = plan.input_size?;
    log::info!(
        "recording: reduced from {}x{} to {}x{}: the limit of {} is {}x{}",
        from.0,
        from.1,
        plan.width,
        plan.height,
        plan.encoder.element,
        plan.encoder.limit.0,
        plan.encoder.limit.1
    );
    Some(Reduced {
        size: (plan.width, plan.height),
        codec: plan.encoder.codec,
    })
}

/// The recording's file: a recording's plan always writes one.
fn file(plan: &Plan) -> PathBuf {
    plan.output.file().map(Path::to_path_buf).unwrap_or_default()
}

/// The table's entry for the chosen format; H.264's when the table has none for it (the Codec
/// select then shows H.264, T059). None when the table is empty.
pub fn encoder(codec: RecordCodec, table: &[Encoder]) -> Option<Encoder> {
    let wanted = match codec {
        RecordCodec::H264 => Codec::H264,
        RecordCodec::Hevc => Codec::Hevc,
        RecordCodec::Av1 => Codec::Av1,
    };
    let entry = |codec| table.iter().find(|entry| entry.codec == codec).cloned();
    entry(wanted).or_else(|| entry(Codec::H264))
}

/// The mode text and color range a device opens in for the recording when no session of it plays
/// (FR-024): the preview's device the preview's stored mode and range (what showing it would
/// open); another device its `record_mode` and `record_range`, an empty `record_mode` being the
/// preview's default mode (spec #3 FR-008). `None` as the mode text opens the default mode.
pub fn device_open_choice(
    stored: Option<&settings::DeviceChoices>,
    previews: bool,
) -> (Option<&str>, settings::ColorRange) {
    match stored {
        None => (None, settings::ColorRange::Auto),
        Some(choices) if previews => (Some(choices.mode.as_str()), choices.color_range),
        Some(choices) => (
            Some(choices.record_mode.as_str()).filter(|mode| !mode.is_empty()),
            choices.record_range,
        ),
    }
}

/// The rate a screen or window records at when its source gives none (a portal window's stream
/// may carry no rate until it plays).
pub const FALLBACK_FPS: u32 = 60;

/// A screen's or window's video as it records (data-model.md "Recording settings in effect"):
/// its native size, rounded down to even, and its native refresh; read at Start and fixed for the
/// recording (FR-004). The screen session hands over NV12 in limited range (research R7, R9).
/// The Resolution and FPS choices narrow it ([`narrowed`]).
pub fn screen_video(width: u32, height: u32, fps: u32, memory: InputMemory) -> SourceVideo {
    let even = |size: u32| (size & !1).max(2);
    SourceVideo {
        width: even(width),
        height: even(height),
        fps: if fps == 0 { FALLBACK_FPS } else { fps },
        format: capture::PixelFormat::Nv12,
        range: capture::Range::Limited,
        matrix: None,
        memory,
    }
}

/// The Resolution choices for a source `native` pixels tall (FR-023): native (`None`) first, then
/// each of 1440, 1080 and 720 below it.
pub fn resolution_choices(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(
            settings::RECORD_HEIGHTS
                .iter()
                .filter(|&&h| h < native)
                .map(|&h| Some(h)),
        )
        .collect()
}

/// The FPS choices for a source refreshing `native` times a second (FR-023): native (`None`)
/// first, then each of 120, 60 and 30 below it.
pub fn fps_choices(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(settings::RECORD_FPS.iter().filter(|&&f| f < native).map(|&f| Some(f)))
        .collect()
}

/// A screen's or window's video narrowed by the Resolution and FPS choices (data-model.md
/// "Recording settings in effect"): the chosen height when below the native one, the width keeping
/// the source's aspect, both rounded to even; the chosen rate when below the native one. Never
/// above native.
pub fn narrowed(video: SourceVideo, resolution: Option<u32>, fps: Option<u32>) -> SourceVideo {
    let even = |size: u32| (size & !1).max(2);
    let (width, height) = match resolution {
        Some(height) if height < video.height => {
            let width =
                (u64::from(video.width) * u64::from(height) + u64::from(video.height) / 2) / u64::from(video.height);
            (even(u32::try_from(width).unwrap_or(u32::MAX)), even(height))
        }
        _ => (video.width, video.height),
    };
    SourceVideo {
        width,
        height,
        fps: fps.filter(|&f| f > 0 && f < video.fps).unwrap_or(video.fps),
        ..video
    }
}

/// A screen's, window's or portal source's shown name (FR-008, data-model.md "Sources"); the
/// texts other than a model or a title are translated where they show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShownName {
    /// The monitor's model, a window's title or the portal's name, as given.
    Given(String),
    /// "Screen N": the N-th screen counting left to right, then top to bottom.
    ScreenNumber(usize),
    /// "Screen": a portal monitor without a name.
    Screen,
    /// "Window": a portal window without a name.
    Window,
}

/// The shown names of `screens`, in the same order: each its model, or "Screen N" when its model
/// is empty or another screen has the same (N by desktop position, left to right, then top to
/// bottom, among all the screens).
pub fn screen_names(screens: &[platform::capture::Screen]) -> Vec<ShownName> {
    let mut by_place: Vec<usize> = (0..screens.len()).collect();
    by_place.sort_by_key(|&index| (screens[index].left, screens[index].top));
    let number = |index: usize| by_place.iter().position(|&placed| placed == index).unwrap_or(index) + 1;
    screens
        .iter()
        .enumerate()
        .map(|(index, screen)| {
            let model = screen.model.trim();
            let shared = screens
                .iter()
                .enumerate()
                .any(|(other, them)| other != index && them.model.trim() == model);
            if model.is_empty() || shared {
                ShownName::ScreenNumber(number(index))
            } else {
                ShownName::Given(model.to_owned())
            }
        })
        .collect()
}

/// A window's shown name: its title.
pub fn window_name(window: &platform::capture::Window) -> ShownName {
    ShownName::Given(window.title.clone())
}

/// A portal source's shown name (Linux): the name the portal gives, else "Screen" or "Window" by
/// its kind.
pub fn cast_name(kind: platform::screencast::CastKind, name: &str) -> ShownName {
    use platform::screencast::CastKind;
    match (name.trim(), kind) {
        ("", CastKind::Monitor) => ShownName::Screen,
        ("", CastKind::Window) => ShownName::Window,
        (name, _) => ShownName::Given(name.to_owned()),
    }
}

/// What the recording's video comes from at Start (FR-014, data-model.md "Recording settings").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoChoice {
    /// The Devices tab's choice.
    Device,
    /// Windows: the saved screen, listed now (its current handle).
    Screen(platform::capture::Screen),
    /// Windows: the window picked in this run, still listed.
    Window(platform::capture::Window),
    /// Linux: the portal's source, restored by the saved token (or the card's stream, T042).
    Portal,
}

/// A panel's saved video choice: the recording's (FR-014) or the live's (direct link FR-007).
#[derive(Debug, Clone, Copy)]
pub struct SavedSource<'a> {
    pub source: settings::RecordSource,
    /// A monitor device path.
    pub screen: &'a str,
}

impl<'a> From<&'a settings::Recording> for SavedSource<'a> {
    fn from(recording: &'a settings::Recording) -> Self {
        Self {
            source: recording.source,
            screen: &recording.screen,
        }
    }
}

impl<'a> From<&'a settings::Live> for SavedSource<'a> {
    fn from(live: &'a settings::Live) -> Self {
        Self {
            source: live.source,
            screen: &live.screen,
        }
    }
}

/// The video source at Start (or Go live): the window picked in this run (`window`, never
/// saved), else the saved kind. A saved screen that is not listed falls back to the device
/// (FR-014); on Linux (`portal`) a saved screen is the portal's source. None when the picked
/// window is gone ("No source to record").
pub fn video_choice<'a>(
    saved: impl Into<SavedSource<'a>>,
    screens: &[platform::capture::Screen],
    window: Option<u64>,
    windows: &[platform::capture::Window],
    portal: bool,
) -> Option<VideoChoice> {
    let settings = saved.into();
    if let Some(handle) = window {
        return windows
            .iter()
            .find(|listed| listed.handle == handle)
            .map(|listed| VideoChoice::Window(listed.clone()));
    }
    if settings.source != settings::RecordSource::Screen {
        return Some(VideoChoice::Device);
    }
    if portal {
        return Some(VideoChoice::Portal);
    }
    Some(
        screens
            .iter()
            .find(|screen| screen.path == settings.screen)
            .map_or(VideoChoice::Device, |screen| VideoChoice::Screen(screen.clone())),
    )
}

/// A window's native rate: the refresh of the screen holding it (0 when that screen is not
/// listed; [`screen_video`] then uses [`FALLBACK_FPS`]).
pub fn window_fps(window: &platform::capture::Window, screens: &[platform::capture::Screen]) -> u32 {
    screens
        .iter()
        .find(|screen| screen.handle == window.screen)
        .map_or(0, |screen| screen.refresh_hz)
}

/// A source of the recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded<'a> {
    /// Every app but the excluded ones and those with a source of their own (FR-019).
    System,
    /// An entry of the list: an input or an app.
    Source(&'a settings::AudioSource),
}

impl Recorded<'_> {
    /// Summed from parts in the recorder (`Track::parts`, research R10, R11): System on Windows
    /// (one stream per app) and an app everywhere (one stream per process tree, or per node).
    /// Linux System is one stream, from the app's own sink.
    pub fn parts(self) -> bool {
        match self {
            Recorded::System => platform::audio::SYSTEM_IN_PARTS,
            Recorded::Source(source) => source.kind == settings::AudioSourceKind::App,
        }
    }
}

/// The sources recorded, in track order (FR-021): System when on, then the list in order.
pub fn recorded_sources(settings: &settings::Recording) -> impl Iterator<Item = Recorded<'_>> {
    settings
        .system
        .then_some(Recorded::System)
        .into_iter()
        .chain(settings.sources.iter().map(Recorded::Source))
}

/// The tracks of [`recorded_sources`], each with its name as its title. The mix, first in the
/// file, is made by the pipeline.
pub fn tracks(settings: &settings::Recording) -> Vec<Track> {
    recorded_sources(settings)
        .map(|recorded| {
            let (title, volume) = match recorded {
                Recorded::System => (SYSTEM_TITLE.to_string(), settings.system_volume),
                Recorded::Source(source) => (source.name.clone(), source.volume),
            };
            Track {
                title,
                volume: f32::from(volume.min(100)) / 100.0,
                parts: recorded.parts(),
            }
        })
        .collect()
}

/// The plan's source number (`Recorder::set_volume`, `Recorder::audio`) of the list's source at
/// `index`; none past the list. The list and System's switch are locked while recording, so the
/// numbers hold from Start to the end.
pub fn recorded_index(settings: &settings::Recording, index: usize) -> Option<usize> {
    (index < settings.sources.len()).then(|| index + usize::from(settings.system))
}

/// System's source number; none when System is off.
pub fn system_index(settings: &settings::Recording) -> Option<usize> {
    settings.system.then_some(0)
}

/// The apps System leaves out (FR-019): the excluded keys, then the keys of the apps with a
/// source of their own, each once.
pub fn system_exclude(settings: &settings::Recording) -> Vec<String> {
    exclude_keys(&settings.exclude, &settings.sources)
}

/// The keys System leaves out of a list: `exclude`, then the keys of the `App` entries of
/// `sources`, each once (the recording's System, and the live's, direct link FR-009).
pub fn exclude_keys(exclude: &[String], sources: &[settings::AudioSource]) -> Vec<String> {
    let own = sources
        .iter()
        .filter(|source| source.kind == settings::AudioSourceKind::App)
        .map(|source| &source.id);
    let mut keys: Vec<String> = Vec::new();
    for key in exclude.iter().chain(own) {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    keys
}

/// What stopped a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// **Stop**, the hotkey or the tray.
    User,
    /// The app quit.
    Quit,
    /// The recorded window was closed (FR-013).
    WindowClosed,
    /// The Linux portal's sharing was stopped.
    SharingStopped,
    DiskFull,
    /// "Folder not writable".
    NotWritable,
    /// The pipeline failed otherwise (the encoder stopped working).
    Error,
}

impl Reason {
    /// The reason the saved notice names: a recording that ended by itself (FR-032).
    fn shown(self) -> Option<Reason> {
        (!matches!(self, Self::User | Self::Quit)).then_some(self)
    }

    fn of(error: &RecordError) -> Reason {
        match error {
            RecordError::DiskFull => Self::DiskFull,
            RecordError::NotWritable => Self::NotWritable,
            RecordError::EncoderFailed(_) | RecordError::Other(_) => Self::Error,
        }
    }
}

/// The "Recording saved" notice (FR-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    /// Set when the recording ended by itself.
    pub reason: Option<Reason>,
    /// How long the source was missing (FR-013a); zero when it never was.
    pub missing: Duration,
}

/// Who asked to stop: the tray opens the panel when nothing records (FR-037).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopFrom {
    Button,
    Hotkey,
    Tray,
}

/// What goes into [`Machine::handle`], and into the feature's [`Recording::handle`].
#[derive(Debug, Clone)]
pub enum Event {
    /// **Start**, the hotkey or a notice's **Try again**, with the result of [`plan`]; `Err(NoSource)`
    /// when the source did not open.
    Start(Result<Plan, Refusal>),
    /// The pipeline's `Started`.
    Started,
    /// The pipeline's `Failed`.
    Failed(RecordError),
    /// The pipeline's `Size`.
    Size(u64),
    /// The pipeline's `Finished`.
    Finished,
    Stop(StopFrom),
    WindowClosed,
    SharingStopped,
    /// The recorded device or screen is gone since this moment; the feeder holds the last frame
    /// (FR-013a).
    SourceMissing(Instant),
    SourceBack,
    /// The wake came: the start's or the quit's limit, or the footer's second.
    Tick,
    /// The copy into a plain MP4 is done or was not made (FR-028); any state.
    Copied(Saved),
    /// Tray **Quit**, or the window closed to quit.
    Quit,
    /// **Start**: the source is chosen and held, then the executor measures the folder.
    StartAsked,
    /// A notice's **Try again** (FR-035b): as Start, less the encoder whose passing failure the
    /// notice tells (reliability FR-014).
    RetryAsked,
    /// The Record hotkey (FR-035): starts when nothing records, else stops (or cancels a start,
    /// also one waiting for its source).
    KeyPressed,
    /// What changed for the held device (the device source's `HeldDeviceChanged`).
    HeldDevice(crate::features::device_source::logic::Change),
    /// What changed for the held screen, window or cast (the screen source's `HeldScreenChanged`).
    HeldScreen(crate::features::screen_source::logic::Change),
    /// What the executor measured for the Start under way.
    Measured(Measures),
    /// An event of the recorder with this number (the executor leaves out an old recorder's).
    Recorder {
        serial: u64,
        event: RecordEvent,
    },
    /// The copy with this number ended (the executor dropped its handle).
    CopyEnded {
        serial: u64,
        saved: Saved,
        result: Result<(), RecordError>,
    },
    /// The recording's sources were let go, after [`Note::RecordingReleasing`], or its sound's taps,
    /// after [`Note::RecordingStopping`]: what waited for it runs.
    Released,
    /// Whether its held source waits to play or give frames changed ([`Note::SourceWaiting`]):
    /// "Starting…" follows.
    SourceWaiting,
    /// The executor's answer to [`Command::Stats`]: the next `[record]` line is due then.
    StatsDue(Option<Instant>),
    /// The video thread started on an adapter of this vendor (PCI id, 0 unknown): the encoders are
    /// validated once (research R4).
    Probe(u32),
    /// The encoders the probe validated.
    Encoders(Vec<Encoder>),
    /// An encoder failed at the live's start: left out for this run (direct link FR-011).
    EncoderFailed(String),
    /// The recording bubble's display, chosen from its menu (FR-034).
    Display(RecordingDisplay),
    /// The app exits: a recorder still running keeps what it wrote (F22), the copies under way are
    /// cancelled, the recorded files kept (data-model.md).
    Exiting,
    /// A part of the Record panel shown again when it changed (the preview's devices,
    /// the panel opened, a recording began or ended).
    Show(Part),
    /// The panel's rows are shown again even if unchanged (a toolbar pick, the language).
    MenusReset,
    /// The panel's category, opened next time (FR-002).
    Category(settings::RecordCategory),
    /// A row of the Devices tab, by its index in the rows last shown (FR-007).
    Device(usize),
    /// The Audio category (FR-016 to FR-022).
    Audio(AudioUi),
    /// A choice in the Quality category (FR-023 to FR-026).
    Quality(QualityUi),
    /// The Screens and Windows tabs' Title bar switch (FR-009).
    TitleBar(bool),
    /// A pick in the panel's source tab, with the name the app watcher gives a picked window's app,
    /// read as it is handled (FR-008 to FR-010, FR-018a).
    Picked {
        pick: Pick,
        name: Option<String>,
    },
    /// What the executor listed for the Quality category; None while it does not show.
    Screens(Option<Listed>),
    /// The known apps the executor listed for the Audio list; `stale`: an icon changed.
    KnownApps {
        known: Vec<KnownApp>,
        stale: bool,
        /// Whether this system captures System and apps (`platform::audio::app_sound`).
        app_sound: bool,
    },
    /// The app a typed or picked executable names (None: not an executable); `exclude`: Choose
    /// apps leaves it out of System, else Add app adds it.
    AppResolved {
        app: Option<AppChoice>,
        exclude: bool,
    },
    /// Which of the Record and Stream panels show: the app watcher runs while one does (FR-017,
    /// direct link FR-009); a closed Record panel drops its sheet.
    PanelsViewed {
        record: bool,
        stream: bool,
    },
    /// The app watcher's list while it runs (FR-017, FR-020).
    Apps(Vec<platform::apps::App>),
    /// Escape over the panel's sheet: the sheet closes, not the panel (FR-017).
    CloseSheet,
    /// A notice's button for the source (FR-035b): the panel opens on Source.
    SourceAsked,
}

/// A recording event with what the choice of its source reads of the system and the hubs, for the
/// events that choose ([`Recording::wants_found`]).
#[derive(Debug)]
pub struct Input {
    pub event: Event,
    pub found: Option<Box<Found>>,
    /// The video tap's drops, read on a tick for the `[record]` line (`--stats`).
    pub tapdrop: Option<u64>,
}

/// The notes as the feature's outs.
fn told(notes: Vec<Note>) -> Vec<Out<Command, Edit>> {
    notes.into_iter().map(Out::Tell).collect()
}

/// What the machine asks, in order: the feature turns each step into commands for its executor
/// and notes for the others ([`Recording`]), the release of the sources first where a step needs it.
#[derive(Debug, Clone)]
pub enum Step {
    /// Tell why Start was refused.
    Refuse(Refusal),
    /// Build the `Recorder` from the plan.
    BuildPipeline(Plan),
    /// Attach the chosen sources to the recorder (each story's source-attach hook).
    OpenSources,
    /// The state changed or a second passed: show [`Recording::status`] (footer, dock, tray,
    /// taskbar, bubble, locks).
    ShowStatus,
    /// `Recorder::stop`: the file is finished, `Finished` follows.
    SendEos,
    /// A start that did not record: drop the recorder, release the sources, remove the file.
    Discard { path: PathBuf },
    /// The recording is over: drop the recorder and release the sources.
    Release,
    /// The pipeline could not start: tell why ("The encoder failed to start", …).
    StartFailed(RecordError),
    /// Remove this encoder from the table for the rest of the run (`encoders::mark_failed`).
    EncoderFailed(String),
    /// This encoder's failure may pass: only the next **Try again** leaves it out (reliability FR-014).
    SkipOnce(String),
    /// Copy the file into a plain MP4, then send [`Event::Copied`] with `saved`.
    Copy { path: PathBuf, saved: Saved },
    /// Show the "Recording saved" notice with **Show**.
    ShowSaved(Saved),
    /// Show the main window with the Record panel open: the tray's Record when idle (FR-037).
    OpenPanel,
    /// Close the Record panel: the recording began (FR-003).
    ClosePanel,
    /// Play the start sound (`Started`) or the stop sound (leaving `Recording` for any reason)
    /// on the sound player (FR-035a).
    PlaySound(Sound),
    /// Quit the app.
    Quit,
}

/// A recording under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub started: Instant,
    pub path: PathBuf,
    /// The file's size, from the pipeline.
    pub size: u64,
    pub missing_since: Option<Instant>,
    /// The missing time of the spans already over.
    pub missing_total: Duration,
}

impl Run {
    /// How long the source was missing up to `now`, the current span included.
    fn missing(&self, now: Instant) -> Duration {
        self.missing_total
            + self
                .missing_since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }
}

#[derive(Debug, Clone)]
pub enum State {
    Idle,
    /// The pipeline is being built; nothing written yet. Fails at `since` + [`START_LIMIT`].
    Starting {
        plan: Plan,
        since: Instant,
    },
    Recording(Run),
    /// The end of stream was sent; waiting for `Finished`. `stopped` freezes the elapsed time and
    /// the missing time.
    Finishing {
        run: Run,
        reason: Reason,
        stopped: Instant,
    },
}

/// The footer's and the bubble's values (FR-003, FR-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub elapsed: Duration,
    pub size: u64,
}

/// The recording's state machine (data-model.md "Recording").
#[derive(Debug)]
pub struct Machine {
    state: State,
    /// Set by [`Event::Quit`] while the file is being finished: the app quits at `Finished` or
    /// at this time, whichever comes first.
    quit_by: Option<Instant>,
}

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

impl Machine {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            quit_by: None,
        }
    }

    #[cfg(test)]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Nothing records or starts: Start can be pressed.
    /// The pipeline is built and waits for its first frame.
    pub fn is_starting(&self) -> bool {
        matches!(self.state, State::Starting { .. })
    }

    pub fn is_idle(&self) -> bool {
        matches!(self.state, State::Idle)
    }

    /// A recording is running or being finished: the dock's button is red, the panel is locked
    /// (FR-004) and the preview's Mode and Color range are locked when its device is recorded.
    pub fn is_recording(&self) -> bool {
        matches!(self.state, State::Recording(_) | State::Finishing { .. })
    }

    /// The elapsed time and the size while recording or finishing.
    pub fn status(&self, now: Instant) -> Option<Status> {
        let (run, end) = match &self.state {
            State::Recording(run) => (run, now),
            State::Finishing { run, stopped, .. } => (run, *stopped),
            State::Idle | State::Starting { .. } => return None,
        };
        Some(Status {
            elapsed: end.saturating_duration_since(run.started),
            size: run.size,
        })
    }

    /// When the app quits even if the file is not finished.
    pub fn quit_by(&self) -> Option<Instant> {
        self.quit_by
    }

    /// When a start still waiting for its first frame fails (checked on `Tick`).
    pub fn start_by(&self) -> Option<Instant> {
        match &self.state {
            State::Starting { since, .. } => Some(*since + START_LIMIT),
            _ => None,
        }
    }

    pub fn handle(&mut self, event: Event, now: Instant) -> Vec<Step> {
        use Step as C;
        if matches!(event, Event::Quit) {
            return self.quit(now);
        }
        let state = std::mem::replace(&mut self.state, State::Idle);
        let (state, commands) = match (state, event) {
            // Any state.
            (state, Event::Copied(saved)) => (state, vec![C::ShowSaved(saved)]),

            // Start.
            // A start that does not record leaves the window and the panel as they are; the notice's
            // button leads to the fix (FR-035b).
            (State::Idle, Event::Start(Err(refusal))) => (State::Idle, vec![C::Refuse(refusal)]),
            (State::Idle, Event::Start(Ok(plan))) => (
                State::Starting {
                    plan: plan.clone(),
                    since: now,
                },
                vec![C::BuildPipeline(plan), C::OpenSources, C::ShowStatus],
            ),
            (State::Starting { plan, .. }, Event::Started) => (
                State::Recording(Run {
                    started: now,
                    path: file(&plan),
                    size: 0,
                    missing_since: None,
                    missing_total: Duration::ZERO,
                }),
                vec![C::PlaySound(Sound::RecordStart), C::ClosePanel, C::ShowStatus],
            ),
            (State::Starting { plan, .. }, Event::Failed(error)) => {
                let mut commands = vec![C::Discard { path: file(&plan) }];
                match error {
                    RecordError::EncoderFailed(Failure::Repeats) => {
                        commands.push(C::EncoderFailed(plan.encoder.element.clone()));
                    }
                    RecordError::EncoderFailed(Failure::Passing) => {
                        commands.push(C::SkipOnce(plan.encoder.element.clone()))
                    }
                    _ => {}
                }
                commands.extend([C::StartFailed(error), C::ShowStatus]);
                (State::Idle, commands)
            }
            // No first frame within the limit: the start fails instead of hanging (FR-028).
            (State::Starting { plan, since }, Event::Tick) if now >= since + START_LIMIT => {
                log::warn!("recording: no frame within {START_LIMIT:?}; not started");
                let error = RecordError::Other(format!("no frame within {} s", START_LIMIT.as_secs()));
                (
                    State::Idle,
                    vec![C::Discard { path: file(&plan) }, C::StartFailed(error), C::ShowStatus],
                )
            }
            (State::Starting { plan, .. }, Event::Stop(_) | Event::WindowClosed | Event::SharingStopped) => {
                (State::Idle, vec![C::Discard { path: file(&plan) }, C::ShowStatus])
            }

            // Stop.
            (State::Idle, Event::Stop(StopFrom::Tray)) => (State::Idle, vec![C::OpenPanel]),
            (State::Recording(run), Event::Stop(_)) => finish(run, Reason::User, now),
            (State::Recording(run), Event::WindowClosed) => finish(run, Reason::WindowClosed, now),
            (State::Recording(run), Event::SharingStopped) => finish(run, Reason::SharingStopped, now),

            // While recording.
            (State::Recording(mut run), Event::SourceMissing(since)) => {
                run.missing_since.get_or_insert(since.max(run.started));
                (State::Recording(run), vec![])
            }
            (State::Recording(mut run), Event::SourceBack) => {
                run.missing_total = run.missing(now);
                run.missing_since = None;
                (State::Recording(run), vec![])
            }
            (State::Recording(mut run), Event::Size(size)) => {
                run.size = size;
                (State::Recording(run), vec![])
            }
            (
                State::Finishing {
                    mut run,
                    reason,
                    stopped,
                },
                Event::Size(size),
            ) => {
                run.size = size;
                (State::Finishing { run, reason, stopped }, vec![])
            }
            (State::Recording(run), Event::Tick) => (State::Recording(run), vec![C::ShowStatus]),

            // The end: `Finished`, or a failure (no `Finished` follows it).
            (State::Recording(run), Event::Failed(error)) => {
                let reason = Reason::of(&error);
                stopped(done(&run, reason, now, self.quit_by.is_some()))
            }
            (State::Recording(run), Event::Finished) => stopped(done(&run, Reason::Error, now, self.quit_by.is_some())),
            (State::Finishing { run, reason, stopped }, Event::Finished) => {
                done(&run, reason, stopped, self.quit_by.is_some())
            }
            (State::Finishing { run, reason, stopped }, Event::Failed(error)) => {
                let reason = if reason == Reason::User {
                    Reason::of(&error)
                } else {
                    reason
                };
                done(&run, reason, stopped, self.quit_by.is_some())
            }
            (State::Finishing { .. }, Event::Tick) if self.quit_by.is_some_and(|limit| now >= limit) => {
                log::warn!("recording: not finished {QUIT_LIMIT:?} after quit; quitting");
                (State::Idle, vec![C::Release, C::Quit])
            }

            (state, event) => {
                log::debug!("recording: {event:?} ignored in {}", name(&state));
                (state, vec![])
            }
        };
        if commands.iter().any(|c| matches!(c, C::Quit)) {
            self.quit_by = None;
        }
        self.state = state;
        commands
    }

    /// `Quit`: at once when nothing records, else the file is finished first and the app quits
    /// at `Finished`, or after [`QUIT_LIMIT`] (checked on `Tick`).
    fn quit(&mut self, now: Instant) -> Vec<Step> {
        use Step as C;
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => vec![C::Quit],
            State::Starting { plan, .. } => vec![C::Discard { path: file(&plan) }, C::ShowStatus, C::Quit],
            State::Recording(run) => {
                self.quit_by = Some(now + QUIT_LIMIT);
                let (state, commands) = finish(run, Reason::Quit, now);
                self.state = state;
                commands
            }
            finishing @ State::Finishing { .. } => {
                self.quit_by.get_or_insert(now + QUIT_LIMIT);
                self.state = finishing;
                vec![]
            }
        }
    }
}

/// The name of a state, for the log.
fn name(state: &State) -> &'static str {
    match state {
        State::Idle => "idle",
        State::Starting { .. } => "starting",
        State::Recording(_) => "recording",
        State::Finishing { .. } => "finishing",
    }
}

/// Sends the end of stream: the file is finished and `Finished` follows.
fn finish(run: Run, reason: Reason, now: Instant) -> (State, Vec<Step>) {
    stopped((
        State::Finishing {
            run,
            reason,
            stopped: now,
        },
        vec![Step::SendEos, Step::ShowStatus],
    ))
}

/// A move out of `Recording`: the stop sound first (FR-035a).
fn stopped((state, mut commands): (State, Vec<Step>)) -> (State, Vec<Step>) {
    commands.insert(0, Step::PlaySound(Sound::RecordStop));
    (state, commands)
}

/// The file is finished (or the pipeline failed and keeps what was written): back to idle, the
/// copy and its notice, or the quit.
fn done(run: &Run, reason: Reason, stopped: Instant, quitting: bool) -> (State, Vec<Step>) {
    let mut commands = vec![Step::Release, Step::ShowStatus];
    if quitting {
        // A copy would be cancelled at quit (data-model.md): the recorded file stays as it is.
        commands.push(Step::Quit);
    } else {
        commands.push(Step::Copy {
            path: run.path.clone(),
            saved: Saved {
                path: run.path.clone(),
                reason: reason.shown(),
                missing: run.missing(stopped),
            },
        });
    }
    (State::Idle, commands)
}

/// The encoder table's source (research R4): validated once per run on a worker, then less the
/// encoders that failed at a start, the recording's or the live's.
#[derive(Debug, Clone, Default)]
pub struct Encoders {
    /// The presenting GPU's vendor, ranked first.
    preferred: Option<Vendor>,
    /// None until the probe started; `Some(None)` while it runs.
    validated: Option<Option<Vec<Encoder>>>,
}

/// While the table is probed, H.264 in software (T059: "H.264 Software while the table is
/// probing").
fn probing() -> Encoder {
    Encoder::new(Codec::H264, "x264enc", Vendor::Software)
}

impl Encoders {
    /// The table in effect: one per format (research R4).
    pub fn table(&self) -> Vec<Encoder> {
        match &self.validated {
            Some(Some(validated)) => encoders::order(validated, self.preferred),
            _ => vec![probing()],
        }
    }

    /// The live's encoder: the table's H.264 entry (direct link FR-011), H.264 Software while the
    /// table is probed. None when no H.264 encoder is left.
    pub fn live(&self) -> Option<Encoder> {
        match &self.validated {
            Some(Some(validated)) => encoders::live_encoder(validated, self.preferred),
            _ => Some(probing()),
        }
    }

    /// The live's encoder after [`Encoders::live`]'s, for a **Try again** that skips that one.
    fn live_next(&self) -> Option<Encoder> {
        let first = self.live()?;
        let Some(Some(validated)) = &self.validated else {
            return None;
        };
        let mut left = validated.clone();
        encoders::mark_failed(&mut left, &first.element);
        encoders::live_encoder(&left, self.preferred)
    }

    /// The table for a start in `codec` that leaves `skip` out; the whole table when nothing else
    /// could record.
    fn table_without(&self, skip: Option<&str>, codec: RecordCodec) -> Vec<Encoder> {
        if let (Some(skip), Some(Some(validated))) = (skip, &self.validated) {
            let mut left = validated.clone();
            encoders::mark_failed(&mut left, skip);
            let table = encoders::order(&left, self.preferred);
            if encoder(codec, &table).is_some() {
                return table;
            }
        }
        self.table()
    }

    /// An encoder whose failure repeats is left out for this run, for the recording and the live.
    fn mark_failed(&mut self, element: &str) {
        if let Some(Some(validated)) = &mut self.validated {
            encoders::mark_failed(validated, element);
        }
    }
}

/// What the executor does for the recording.
#[derive(Debug, Clone)]
pub enum Command {
    /// Measure the folder of this setting for Start: made if missing, its free space, the time and
    /// the names taken; answered with [`Event::Measured`].
    Measure { setting: String },
    /// Build the `Recorder` from the plan; `kind` is the `[record]` line's `src` (contracts/
    /// stats.md). A recorder that cannot start is answered with [`Event::Failed`].
    Build { plan: Box<Plan>, kind: &'static str },
    /// `Recorder::stop`: the file is finished, `Finished` follows.
    Stop,
    /// Drop the recorder (a recorder dropped without its end of stream keeps every fragment
    /// written, F22) and remove the file of a start that did not record.
    Discard { path: PathBuf },
    /// Drop the recorder: the recording is over.
    Drop,
    /// Copy the file into a plain MP4 (FR-028), then answer [`Event::CopyEnded`] with `saved`.
    Copy { path: PathBuf, saved: Saved },
    /// The footer, the dock and the bubble (FR-003, FR-034).
    Show(Shown),
    /// Open the Record panel: the tray's Record when idle (FR-037).
    OpenPanel,
    /// Close the Record panel: the recording began (FR-003).
    ClosePanel,
    /// Validate the encoders on a worker, this vendor first; answered with [`Event::Encoders`].
    Probe(Option<Vendor>),
    /// The app exits: drop the recorder and cancel the copies, the recorded files kept.
    Exit,
    /// The Devices tab's rows (FR-007).
    ShowDevices(Vec<DeviceRow>),
    /// List the known apps of this list in effect, answered with [`Event::KnownApps`].
    ListAudio(Box<settings::Recording>),
    /// The Audio category's rows and sheets (FR-016, FR-017).
    ShowAudio(AudioRows),
    /// While Quality shows, list the screens, the windows (`windows`) and whether the portal casts
    /// (`portal`: the source is a screen); answered with [`Event::Screens`].
    ListScreens { windows: bool, portal: bool },
    /// The Quality category's rows (FR-023 to FR-026).
    ShowQuality(QualityRows),
    /// The Title bar switch shows this value (FR-009).
    ShowTitleBar(bool),
    /// Move a row of the shown Audio list at once, so the dropped row stays where it was dropped.
    MoveShown { from: usize, to: usize },
    /// A recorded track's volume, 0–100, reaches the recorder that runs (FR-022).
    Volume { track: usize, volume: u8 },
    /// Open the system's dialog for an executable (FR-017); its answer comes as [`Event::Audio`].
    Browse,
    /// The executable dialog answered.
    DialogClosed,
    /// The sheet says that the desktop has no file dialog (source fixes FR-015).
    ShowPickerMissing,
    /// Name a typed or picked executable, answered with [`Event::AppResolved`].
    ResolveApp { text: String, target: AppTarget },
    /// The matrix and range in use of the held device `id` reach the recorder that runs (FR-027,
    /// compatibility FR-013).
    InputColor {
        id: String,
        matrix: capture::Matrix,
        range: capture::Range,
    },
    /// **Start** reads "Starting…", or not (FR-003).
    ShowStarting(bool),
    /// Run the app watcher, its lists answered with [`Event::Apps`] (FR-017).
    WatchApps,
    /// Stop the app watcher; the rows' grips forget their cursor.
    StopApps,
    /// The apps the watcher listed, for the Audio lists (FR-017).
    SeenApps(Vec<platform::apps::App>),
    /// Close the panel's sheet.
    CloseSheet,
    /// Open the panel on Source with the devices lit (FR-035b).
    ShowSource,
    /// The `[record]` line, printed when due (`--stats`); answered with [`Event::StatsDue`].
    Stats(StatsAsk),
}

/// What the footer, the dock and the recording bubble show (FR-003, FR-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// A recording runs or is being finished: the dock's button is red, Stop shows.
    pub recording: bool,
    /// The footer's elapsed time and size, while recording or finishing; kept as they were
    /// otherwise.
    pub footer: Option<(String, String)>,
    /// The bubble's text, empty when not recording so it slides out.
    pub bubble: String,
}

/// A settings change of the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// The recording bubble's display (FR-034).
    Display(RecordingDisplay),
    /// The Record panel's choices (FR-002, FR-007 to FR-026): the recording settings as changed.
    Recording(Box<settings::Recording>),
    /// The mode a device not in the preview records in (FR-024).
    RecordMode { id: String, name: String, mode: String },
    /// The Color range a device not in the preview records in (FR-024).
    RecordRange {
        id: String,
        name: String,
        range: settings::ColorRange,
    },
    /// A device's color standard, the preview's too (compatibility FR-013).
    Standard {
        id: String,
        name: String,
        standard: capture::StandardChoice,
    },
}

impl Apply for Edit {
    fn apply(&self, settings: &mut settings::Settings) {
        match self {
            Self::Display(display) => settings.overlay.recording = *display,
            Self::Recording(recording) => settings.recording = (**recording).clone(),
            Self::RecordMode { id, name, mode } => settings.touch_device(id, name).record_mode = mode.clone(),
            Self::RecordRange { id, name, range } => settings.touch_device(id, name).record_range = *range,
            Self::Standard { id, name, standard } => {
                settings.touch_device(id, name).color_standard =
                    crate::features::preview::logic::color_standard(*standard);
            }
        }
    }
}

/// Where the recording is, for the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// Nothing records or starts: Start can be pressed.
    #[default]
    Idle,
    /// The pipeline is built and waits for its first frame.
    Starting,
    /// A recording runs or is being finished.
    Recording,
}

/// What the recording publishes: where it is, its footer values, the encoder table and the window
/// picked in this run (read by the power, the tray, the screenshot, the view and the source tabs; by
/// the live: its encoder).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Published {
    pub phase: Phase,
    /// The encoder table in effect (research R4).
    pub table: Vec<Encoder>,
    /// The live's encoder (direct link FR-011).
    pub live_encoder: Option<Encoder>,
    /// The one after it, for the live's **Try again** (reliability FR-014).
    pub live_next: Option<Encoder>,
    /// The window picked in this run (FR-014) and its Audio list (FR-018a), for Start's source.
    pub window: Option<u64>,
    pub window_audio: Option<WindowAudio>,
}

impl Published {
    pub fn is_idle(&self) -> bool {
        self.phase == Phase::Idle
    }

    /// A recording runs or is being finished.
    pub fn is_recording(&self) -> bool {
        self.phase == Phase::Recording
    }
}

/// The recording feature: the machine, the encoder table and what waits around them.
#[derive(Debug, Default)]
pub struct Recording {
    machine: Machine,
    encoders: Encoders,
    /// The encoder of the last start's passing failure: the next **Try again** leaves it out, once;
    /// Start clears it.
    skip_once: Option<String>,
    /// The last start came from the key or a notice's **Try again**: the panel's warning was not
    /// seen, a notice tells of a reduced size.
    unseen: bool,
    /// The smaller size the panel warned of when its **Start** was pressed.
    warned: Option<Reduced>,
    /// The reduced size to tell once it records.
    reduced: Option<Reduced>,
    /// This recording's capped capture was told (compatibility FR-005a).
    capped_told: bool,
    /// The Start under way, waiting for its measures: the source and the settings in effect.
    pending: Option<(Option<SourceVideo>, Box<settings::Recording>)>,
    /// The sources are being let go: the machine's steps wait for [`Event::Released`], in order.
    releasing: bool,
    /// Only the sound's taps are being let go, for the end of stream.
    sound_only: bool,
    held: VecDeque<Step>,
    /// The app exits once the sources are let go.
    exiting: bool,
    /// Whether the last footer shown was recording: its change reaches the others.
    shown: bool,
    /// The footer's next second while recording.
    status_at: Option<Instant>,
    /// The machine asked to quit: the file is finished or given up on.
    quit: bool,
    /// **Start** reads "Starting…": the source opening, or the pipeline waiting for its first frame
    /// (FR-003).
    starting: bool,
    /// The `[record]` line's wake (`--stats`).
    stats: StatsWake,
    /// The Record panel.
    panel: panel::Panel,
    /// The app watcher runs: the Record or the Stream panel shows.
    watching: bool,
}

/// A machine's step that runs only once the recording's sources were let go: the taps push nothing
/// into a recorder dropped, nor, for the sound's (all the end of stream waits for), after it.
fn after_release(step: &Step) -> bool {
    matches!(
        step,
        Step::SendEos | Step::Discard { .. } | Step::Release | Step::Refuse(_)
    )
}

impl Recording {
    /// The machine's state, for tests.
    #[cfg(test)]
    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    /// Runs the machine's steps in order; at the first that waits for the sources' release, the
    /// sources are asked to go and it and the rest wait for [`Event::Released`].
    fn steps(&mut self, steps: Vec<Step>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.releasing {
            self.held.extend(steps);
            return Vec::new();
        }
        let mut steps: VecDeque<Step> = steps.into();
        let mut outs = Vec::new();
        while let Some(step) = steps.pop_front() {
            if after_release(&step) {
                self.releasing = true;
                self.sound_only = matches!(step, Step::SendEos);
                self.held.push_back(step);
                self.held.extend(steps);
                outs.push(Out::Tell(if self.sound_only {
                    Note::RecordingStopping
                } else {
                    Note::RecordingReleasing
                }));
                return outs;
            }
            outs.extend(self.step(step, ctx));
        }
        outs
    }

    /// The panels' view changed: a closed Record panel drops its sheet; the app watcher runs while
    /// a panel is `open`, and its stop shows the lists again.
    fn panels_viewed(&mut self, record: bool, open: bool) -> Vec<Out<Command, Edit>> {
        let mut outs = Vec::new();
        if !record {
            outs.push(Out::Do(Command::CloseSheet));
        }
        if open && !self.watching {
            self.watching = true;
            outs.push(Out::Do(Command::WatchApps));
        } else if !open && self.watching {
            self.watching = false;
            outs.push(Out::Do(Command::StopApps));
            outs.push(Out::Tell(Note::AppsChanged));
        }
        outs
    }

    /// The sources were let go: the step that waited for it runs, then the rest in order.
    fn released(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if !self.releasing {
            return if self.exiting {
                vec![Out::Do(Command::Exit)]
            } else {
                Vec::new()
            };
        }
        self.releasing = false;
        let sound_only = std::mem::take(&mut self.sound_only);
        let mut held = std::mem::take(&mut self.held);
        let mut outs = held.pop_front().map(|first| self.step(first, ctx)).unwrap_or_default();
        outs.extend(self.steps(held.into(), ctx));
        if self.exiting && !self.releasing {
            outs.push(if sound_only {
                // The video source is still held: the exit follows its release.
                Out::Tell(Note::RecordingReleasing)
            } else {
                Out::Do(Command::Exit)
            });
        }
        outs
    }

    /// What one machine step becomes.
    fn step(&mut self, step: Step, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match step {
            Step::Refuse(refusal) => vec![Out::Tell(Note::ShowNotice(EventNotice::RecordingRefused(refusal)))],
            Step::BuildPipeline(plan) => {
                let kind = ctx
                    .facts
                    .screen_source
                    .get(Consumer::Recording)
                    .map_or("device", |held| held.target.kind());
                vec![Out::Do(Command::Build {
                    plan: Box::new(plan),
                    kind,
                })]
            }
            Step::OpenSources => {
                // The Audio list in effect: a chosen window's own (FR-018a).
                let in_effect =
                    crate::panels::audio::audio_in_effect(&ctx.settings.recording, self.panel.window_audio.as_ref());
                let audio = crate::features::inputs::logic::Tapped::all(recorded_sources(&in_effect), || {
                    system_exclude(&in_effect)
                });
                vec![Out::Tell(Note::PipelineBuilt {
                    consumer: Consumer::Recording,
                    audio,
                })]
            }
            Step::ShowStatus => self.show(ctx.settings.overlay.recording, ctx.now),
            Step::SendEos => vec![Out::Do(Command::Stop)],
            Step::Discard { path } => vec![Out::Do(Command::Discard { path })],
            Step::Release => vec![Out::Do(Command::Drop)],
            Step::StartFailed(error) => vec![Out::Tell(Note::ShowNotice(EventNotice::RecordingNotStarted(error)))],
            Step::EncoderFailed(element) => {
                log::warn!("recording: {element} left out for this run");
                self.encoders.mark_failed(&element);
                // Codec shows the format's next encoder, or loses the format (FR-025).
                self.panel.show(Part::Quality, ctx.settings, ctx.facts)
            }
            Step::SkipOnce(element) => {
                self.skip_once = Some(element);
                Vec::new()
            }
            Step::Copy { path, saved } => vec![Out::Do(Command::Copy { path, saved })],
            Step::ShowSaved(saved) => vec![Out::Tell(Note::ShowNotice(EventNotice::RecordingSaved(saved)))],
            // The tray's Record when idle (T064): the window with the panel.
            Step::OpenPanel => vec![Out::Do(Command::OpenPanel), Out::Tell(Note::WindowAsked)],
            Step::ClosePanel => vec![Out::Do(Command::ClosePanel)],
            Step::PlaySound(sound) => vec![Out::Tell(Note::PlaySound(sound))],
            Step::Quit => {
                self.quit = true;
                Vec::new()
            }
        }
    }

    /// The footer, the dock and the bubble, with the bubble's `display`; a change between
    /// recording and not is told (the view, the preview's state, the Devices tab, the tray).
    fn show(&mut self, display: RecordingDisplay, now: Instant) -> Vec<Out<Command, Edit>> {
        let recording = self.machine.is_recording();
        let status = self.machine.status(now);
        let shown = Shown {
            recording,
            footer: status.map(|status| (elapsed_text(status.elapsed), size_text(status.size))),
            bubble: status
                .filter(|_| recording)
                .map(|status| bubble_text(display, status))
                .unwrap_or_default(),
        };
        let mut outs = vec![Out::Do(Command::Show(shown))];
        if std::mem::replace(&mut self.shown, recording) != recording {
            outs.push(Out::Tell(Note::RecordingChanged(recording)));
        }
        outs
    }

    /// Start's measures came: the plan from them, then the machine's Start.
    fn measured(&mut self, measures: Measures, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Some((source, settings)) = self.pending.take() else {
            return Vec::new();
        };
        let skip = self.skip_once.take();
        let table = self.encoders.table_without(skip.as_deref(), settings.codec);
        let facts = StartFacts {
            settings: &settings,
            folder: &measures.folder,
            folder_ready: measures.folder_ready,
            free: measures.free,
            source,
            encoders: &table,
            now: measures.now,
        };
        let plan = plan(&facts, |path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| measures.taken.iter().any(|taken| taken == name))
        });
        if let Err(refusal) = &plan {
            log::info!("recording: start refused: {refusal:?}");
        }
        self.capped_told = false;
        // The panel's warning may be out of date (a window that grew, a live that ended).
        let made = plan.as_ref().ok().and_then(reduced);
        self.reduced = made.filter(|made| self.warned != Some(*made));
        let steps = self.machine.handle(Event::Start(plan), ctx.now);
        self.steps(steps, ctx)
    }

    /// What the system and the hubs must show for `event`, read as it is handled (in
    /// `features::Bound::handle`): for a Start, the hotkey and a screen ready, the choice of the
    /// source; `Some(window)`: the open windows are listed too, a window being picked.
    pub fn wants_found(&self, event: &Event) -> Option<bool> {
        matches!(
            event,
            Event::StartAsked | Event::RetryAsked | Event::KeyPressed | Event::HeldScreen(ScreenChange::Ready)
        )
        .then_some(self.panel.window.is_some())
    }

    /// The recording settings with the Audio list in effect: while a window is chosen, its own
    /// list (FR-018a).
    fn in_effect(&self, ctx: &Ctx) -> Box<settings::Recording> {
        Box::new(crate::panels::audio::audio_in_effect(
            &ctx.settings.recording,
            self.panel.window_audio.as_ref(),
        ))
    }

    /// The machine's steps for `event`.
    fn machine_event(&mut self, event: Event, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let steps = self.machine.handle(event, ctx.now);
        self.steps(steps, ctx)
    }

    /// A start asked by the user: only a `retry` keeps the encoder to skip; `unseen` when not from
    /// the panel. One that waits for its source is left as it is.
    fn start_asked(&mut self, retry: bool, unseen: bool, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.machine.is_idle() && !source::waiting(ctx.facts, Consumer::Recording) {
            self.unseen = unseen;
            self.warned = self.panel.warned().filter(|_| !unseen);
            if !retry {
                self.skip_once = None;
            }
        }
        self.start(found, ctx)
    }

    /// **Start**, the hotkey or a notice's **Try again** (FR-035b): the source chosen and held,
    /// then the recording measures and plans (data-model.md "Recording"). A source that opens
    /// comes back with its `Plays` or its `Ready`.
    fn start(&mut self, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if !self.machine.is_idle() || source::waiting(ctx.facts, Consumer::Recording) {
            return Vec::new();
        }
        let Some(found) = found else {
            return Vec::new();
        };
        let mut notes = Vec::new();
        let source = match self.choose(found, ctx, &mut notes) {
            Prepared::Ready(video) => Some(video),
            Prepared::Waiting => return told(notes),
            Prepared::None => None,
        };
        let mut outs = told(notes);
        outs.extend(self.begin(source, self.in_effect(ctx)));
        outs
    }

    /// The source to record: the chosen kind held for the recording (the other kind held before
    /// released); `Waiting` while it opens.
    fn choose(&self, found: &Found, ctx: &Ctx, notes: &mut Vec<Note>) -> Prepared {
        let (settings, facts) = (ctx.settings, ctx.facts);
        let portal = settings.recording.source == settings::RecordSource::Screen && found.portal;
        let choice = video_choice(
            &settings.recording,
            &found.screens,
            self.panel.window,
            &found.windows,
            portal,
        );
        match choice {
            None => {
                log::info!("recording: the chosen window is gone");
                notes.push(Note::ReleaseSources(Consumer::Recording));
                Prepared::None
            }
            Some(VideoChoice::Device) => {
                source::release_screen(facts, Consumer::Recording, notes);
                match source::record_device(settings, facts) {
                    Some(device) => source::hold_device(facts, Consumer::Recording, device, false, notes),
                    None => {
                        source::release_device(facts, Consumer::Recording, notes);
                        Prepared::None
                    }
                }
            }
            Some(choice) => {
                source::release_device(facts, Consumer::Recording, notes);
                let codec = settings.recording.codec;
                let table = self.encoders.table_without(self.skip_once.as_deref(), codec);
                let encoder = encoder(codec, &table);
                source::prepare_screen(
                    Consumer::Recording,
                    &choice,
                    found,
                    NoToken::ShowTab,
                    encoder.as_ref(),
                    ctx,
                    notes,
                )
            }
        }
    }

    /// Start goes on with `source` (None: nothing to record) and the recording `settings` in
    /// effect: the executor measures the folder.
    fn begin(&mut self, source: Option<SourceVideo>, settings: Box<settings::Recording>) -> Vec<Out<Command, Edit>> {
        if !self.machine.is_idle() {
            return Vec::new();
        }
        let setting = settings.folder.clone();
        self.pending = Some((source, settings));
        vec![Out::Do(Command::Measure { setting })]
    }

    /// The Record hotkey (FR-035): starts when nothing records, else stops (or cancels a start,
    /// also one waiting for its source).
    fn key_pressed(&mut self, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if source::waiting(ctx.facts, Consumer::Recording) {
            log::info!("recording: start cancelled while the source opens");
            return vec![Out::Tell(Note::ReleaseSources(Consumer::Recording))];
        }
        if self.machine.is_idle() {
            return self.start_asked(false, true, found, ctx);
        }
        self.machine_event(Event::Stop(StopFrom::Hotkey), ctx)
    }

    /// What changed for the held device: Start goes on once it plays or is refused, the color in
    /// use goes to the recorder, and a missing or back device shows in the recording's state and
    /// **View in preview** (FR-013a).
    fn held_device(&mut self, change: DeviceChange, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match change {
            DeviceChange::Plays(playing) => {
                let settings = self.in_effect(ctx);
                self.begin(Some(playing.video()), settings)
            }
            DeviceChange::Failed => {
                let mut notes = Vec::new();
                source::release_device(ctx.facts, Consumer::Recording, &mut notes);
                let mut outs = told(notes);
                outs.extend(self.machine_event(Event::Start(Err(Refusal::NoSource)), ctx));
                outs
            }
            DeviceChange::Color(matrix, range) => ctx
                .facts
                .device_source
                .get(Consumer::Recording)
                .map(|held| {
                    Out::Do(Command::InputColor {
                        id: held.id.clone(),
                        matrix,
                        range,
                    })
                })
                .into_iter()
                .collect(),
            DeviceChange::Missing(since) => self.source_event(Event::SourceMissing(since), ctx),
            DeviceChange::Back => self.source_event(Event::SourceBack, ctx),
        }
    }

    /// `event` for the machine, then **View in preview** follows the source.
    fn source_event(&mut self, event: Event, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let mut outs = self.machine_event(event, ctx);
        outs.push(Out::Tell(Note::SourceChanged(Consumer::Recording)));
        outs
    }

    /// What changed for the held screen, window or cast: Start goes on once it is ready or is
    /// refused; a closed window, the sharing's stop or a missing screen ends or holds what runs,
    /// and what shows in **View in preview** follows (FR-013, FR-013a).
    fn held_screen(&mut self, change: ScreenChange, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if ctx.facts.screen_source.get(Consumer::Recording).is_none() {
            return Vec::new();
        }
        let mut notes = Vec::new();
        match change {
            ScreenChange::Ready => self.start(found, ctx),
            ScreenChange::Failed => {
                source::release_screen(ctx.facts, Consumer::Recording, &mut notes);
                let mut outs = told(notes);
                outs.extend(self.machine_event(Event::Start(Err(Refusal::NoSource)), ctx));
                outs
            }
            ScreenChange::Cancelled => {
                source::release_screen(ctx.facts, Consumer::Recording, &mut notes);
                told(notes)
            }
            ScreenChange::Closed | ScreenChange::Stopped | ScreenChange::Missing if self.machine.is_idle() => {
                source::release_screen(ctx.facts, Consumer::Recording, &mut notes);
                told(notes)
            }
            ScreenChange::Closed => self.machine_event(Event::WindowClosed, ctx),
            ScreenChange::Stopped => self.machine_event(Event::SharingStopped, ctx),
            ScreenChange::Missing => self.source_event(Event::SourceMissing(ctx.now), ctx),
            ScreenChange::Back if self.machine.is_recording() => self.source_event(Event::SourceBack, ctx),
            ScreenChange::Back | ScreenChange::Minimized(_) | ScreenChange::Reopened => {
                vec![Out::Tell(Note::SourceChanged(Consumer::Recording))]
            }
        }
    }

    /// The footer's next second on the recording's own clock, while it records.
    fn next_status(&self, now: Instant) -> Option<Instant> {
        let State::Recording(run) = &self.machine.state else {
            return None;
        };
        let seconds = now.saturating_duration_since(run.started).as_secs() + 1;
        Some(run.started + STATUS_EVERY * u32::try_from(seconds).unwrap_or(u32::MAX))
    }
}

impl Logic for Recording {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Input { event, found, tapdrop } = input;
        let found = found.as_deref();
        let mut outs = match event {
            Event::StartAsked => self.start_asked(false, false, found, ctx),
            Event::RetryAsked => self.start_asked(true, true, found, ctx),
            Event::KeyPressed => self.key_pressed(found, ctx),
            Event::HeldDevice(change) => self.held_device(change, ctx),
            Event::HeldScreen(change) => self.held_screen(change, found, ctx),
            Event::Measured(measures) => self.measured(measures, ctx),
            Event::Recorder { event, .. } => {
                let event = match event {
                    RecordEvent::Started => Some(Event::Started),
                    RecordEvent::Size(size) => Some(Event::Size(size)),
                    RecordEvent::Failed(error) => {
                        log::warn!("recording: failed: {error}");
                        Some(Event::Failed(error))
                    }
                    RecordEvent::Finished => Some(Event::Finished),
                    RecordEvent::Overloaded => None,
                };
                match event {
                    Some(event) => {
                        let steps = self.machine.handle(event, ctx.now);
                        self.steps(steps, ctx)
                    }
                    // Told once by the pipeline; the recording goes on.
                    None => vec![Out::Tell(Note::ShowNotice(EventNotice::RecordingOverloaded))],
                }
            }
            Event::CopyEnded { saved, result, .. } => {
                match result {
                    Ok(()) => log::info!("recording: {} copied into a plain MP4", saved.path.display()),
                    Err(e) => log::warn!("recording: {} not copied ({e}); kept as recorded", saved.path.display()),
                }
                let steps = self.machine.handle(Event::Copied(saved), ctx.now);
                self.steps(steps, ctx)
            }
            Event::SourceWaiting => Vec::new(),
            Event::StatsDue(at) => {
                self.stats.answered(at);
                Vec::new()
            }
            Event::Released => self.released(ctx),
            Event::Probe(vendor) => {
                if self.encoders.validated.is_some() {
                    return Vec::new();
                }
                self.encoders.preferred = Vendor::from_pci_id(vendor);
                self.encoders.validated = Some(None);
                vec![Out::Do(Command::Probe(self.encoders.preferred))]
            }
            // Codec shows the table (FR-025).
            Event::Encoders(validated) => {
                self.encoders.validated = Some(Some(validated));
                self.panel.show(Part::Quality, ctx.settings, ctx.facts)
            }
            Event::EncoderFailed(element) => {
                self.encoders.mark_failed(&element);
                self.panel.show(Part::Quality, ctx.settings, ctx.facts)
            }
            Event::Show(part) => self.panel.show(part, ctx.settings, ctx.facts),
            Event::MenusReset => {
                self.panel.forget();
                Vec::new()
            }
            Event::Category(category) => self.panel.category(category, &mut ctx.settings.clone(), ctx.facts),
            Event::Device(index) if self.machine.is_idle() => {
                self.panel.pick_device(index, &mut ctx.settings.clone(), ctx.facts)
            }
            Event::Audio(ui) => {
                let idle = self.machine.is_idle();
                self.panel.audio(ui, idle, &mut ctx.settings.clone(), ctx.facts)
            }
            Event::Quality(ui) => {
                let idle = self.machine.is_idle();
                self.panel.quality(ui, idle, &mut ctx.settings.clone(), ctx.facts)
            }
            Event::TitleBar(on) => {
                let idle = self.machine.is_idle();
                self.panel.title_bar(on, idle, &mut ctx.settings.clone())
            }
            Event::Picked { pick, name } if self.machine.is_idle() => {
                self.panel
                    .picked(pick, name.as_deref(), &mut ctx.settings.clone(), ctx.facts)
            }
            // Refused while recording (FR-004).
            Event::Device(_) | Event::Picked { .. } => Vec::new(),
            Event::Screens(listed) => {
                let table = self.encoders.table();
                self.panel.screens(listed.as_ref(), ctx.settings, ctx.facts, &table)
            }
            Event::KnownApps {
                known,
                stale,
                app_sound,
            } => self.panel.known_apps(&known, stale, app_sound, ctx.settings, ctx.facts),
            Event::AppResolved { app, exclude } => {
                let idle = self.machine.is_idle();
                self.panel
                    .app_resolved(app.as_ref(), exclude, idle, &mut ctx.settings.clone(), ctx.facts)
            }
            Event::PanelsViewed { record, stream } => self.panels_viewed(record, record || stream),
            Event::Apps(running) if self.watching => self.panel.apps(running, &mut ctx.settings.clone()),
            Event::Apps(_) => Vec::new(),
            Event::CloseSheet => vec![Out::Do(Command::CloseSheet)],
            Event::SourceAsked => self.panel.source_asked(&mut ctx.settings.clone()),
            Event::Display(display) => {
                let mut outs = vec![Out::Save(Edit::Display(display))];
                outs.extend(self.show(display, ctx.now));
                outs
            }
            Event::Exiting => {
                self.exiting = true;
                if self.releasing {
                    Vec::new()
                } else {
                    vec![Out::Tell(Note::RecordingReleasing)]
                }
            }
            event => {
                let steps = self.machine.handle(event, ctx.now);
                self.steps(steps, ctx)
            }
        };
        // Read as it runs: a screen may turn to its other way after the start.
        // Before the reduced size's notice, which takes its place when both come.
        let fps = ctx
            .facts
            .screen_source
            .get(Consumer::Recording)
            .map_or(0, |held| held.video().fps);
        // A window Windows limits by itself: the panel did not warn (source fixes FR-009).
        let unseen = self.unseen || !self.panel.warns_windows();
        if self.machine.is_recording()
            && !self.capped_told
            && source::tells_cap(ctx.facts, Consumer::Recording, fps, unseen)
        {
            self.capped_told = true;
            outs.push(Out::Tell(Note::ShowNotice(EventNotice::RecordingCapped)));
        }
        if self.machine.is_recording()
            && let Some(reduced) = self.reduced.take()
        {
            outs.push(Out::Tell(Note::ShowNotice(EventNotice::RecordingReduced(reduced))));
        }
        self.status_at = self.next_status(ctx.now);
        // "Starting…" follows the machine and the source's wait, as each event leaves them.
        let starting = source::waiting(ctx.facts, Consumer::Recording) || self.machine.is_starting();
        if starting != self.starting {
            self.starting = starting;
            outs.push(Out::Do(Command::ShowStarting(starting)));
        }
        let elapsed = self.machine.status(ctx.now).map(|status| status.elapsed);
        outs.extend(
            self.stats
                .follow(ctx.now, elapsed, tapdrop, false)
                .map(|ask| Out::Do(Command::Stats(ask))),
        );
        outs
    }

    /// The start's limit, the quit's, the footer's next second and the `[record]` line.
    fn next_wake(&self) -> Option<Instant> {
        [
            self.machine.start_by(),
            self.machine.quit_by(),
            self.status_at,
            self.stats.next_wake(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn publish(&self, facts: &mut Facts) {
        let machine = &self.machine;
        facts.recording = Published {
            phase: if machine.is_recording() {
                Phase::Recording
            } else if machine.is_starting() {
                Phase::Starting
            } else {
                Phase::Idle
            },
            table: self.encoders.table(),
            live_encoder: self.encoders.live(),
            live_next: self.encoders.live_next(),
            window: self.panel.window,
            window_audio: self.panel.window_audio.clone(),
        };
    }

    fn quit_ready(&self) -> bool {
        self.quit
    }
}

/// The elapsed time as the footer and the bubble show it: `HH:MM:SS` (FR-003, FR-034); the hours
/// grow past 99.
pub fn elapsed_text(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// The file size as the footer shows it (FR-003): whole megabytes below a gigabyte (`812 MB`),
/// else gigabytes with one decimal (`1.4 GB`). Decimal units, as the size estimate (research R5).
pub fn size_text(bytes: u64) -> String {
    let mb = (bytes as f64 / 1e6).round();
    if mb < 1000.0 {
        format!("{mb} MB")
    } else {
        format!("{:.1} GB", bytes as f64 / 1e9)
    }
}

/// What the recording bubble shows (FR-034): `00:12:34`, `1.4 GB` or `00:12:34 · 1.4 GB`. With
/// the REC tag alone the bubble hides its text, and the time is still sent: the bubble shows while
/// its text is not empty, and the time is its accessible label.
pub fn bubble_text(display: RecordingDisplay, status: Status) -> String {
    match display {
        RecordingDisplay::Time | RecordingDisplay::Rec => elapsed_text(status.elapsed),
        RecordingDisplay::Size => size_text(status.size),
        RecordingDisplay::TimeSize => format!("{} · {}", elapsed_text(status.elapsed), size_text(status.size)),
    }
}

/// The recording bubble's display at this row of its menu (after the header): Time 0, Size 1,
/// Time and size 2, REC only 3; another index is the default.
pub fn bubble_display(index: i32) -> RecordingDisplay {
    match index {
        0 => RecordingDisplay::Time,
        1 => RecordingDisplay::Size,
        3 => RecordingDisplay::Rec,
        _ => RecordingDisplay::TimeSize,
    }
}

/// The menu row of a display, as [`bubble_display`] reads it.
pub fn bubble_index(display: RecordingDisplay) -> i32 {
    match display {
        RecordingDisplay::Time => 0,
        RecordingDisplay::Size => 1,
        RecordingDisplay::TimeSize => 2,
        RecordingDisplay::Rec => 3,
    }
}

/// How long the source was missing, for the saved notice's "Source missing for {}" (FR-013a):
/// `2 min 10 s`, `45 s`, `1 h 3 min`; zero parts left out, at least `1 s`.
pub fn missing_text(missing: Duration) -> String {
    let secs = (missing.as_secs_f64().round() as u64).max(1);
    let parts = [(secs / 3600, "h"), (secs / 60 % 60, "min"), (secs % 60, "s")];
    parts
        .iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, unit)| format!("{value} {unit}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
pub(crate) use tests::feature_recording;

#[cfg(test)]
mod tests {
    use super::*;
    use record::encoders::Vendor;
    use settings::{AudioSource, AudioSourceKind};

    const NOW: LocalTime = LocalTime {
        year: 2026,
        month: 12,
        day: 1,
        hour: 9,
        minute: 5,
        second: 7,
    };
    const NAME: &str = "CapturaX 2026-12-01 09-05-07.mp4";

    const VIDEO: SourceVideo = SourceVideo {
        width: 1920,
        height: 1080,
        fps: 60,
        format: capture::PixelFormat::Nv12,
        range: capture::Range::Full,
        matrix: Some(capture::Matrix::Bt601),
        memory: InputMemory::System,
    };

    fn entry(codec: Codec, element: &'static str, vendor: Vendor) -> Encoder {
        Encoder::new(codec, element, vendor)
    }

    fn table() -> Vec<Encoder> {
        vec![
            entry(Codec::H264, "nvh264enc", Vendor::Nvidia),
            entry(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
        ]
    }

    fn source(kind: AudioSourceKind, name: &str, volume: u8) -> AudioSource {
        AudioSource {
            kind,
            id: format!("{name} id"),
            name: name.into(),
            volume,
        }
    }

    fn facts<'a>(settings: &'a settings::Recording, folder: &'a Path, encoders: &'a [Encoder]) -> StartFacts<'a> {
        StartFacts {
            settings,
            folder,
            folder_ready: true,
            free: Some(MIN_FREE),
            source: Some(VIDEO),
            encoders,
            now: NOW,
        }
    }

    fn folder_path() -> PathBuf {
        std::env::temp_dir().join("Videos").join("CapturaX")
    }

    fn a_plan() -> Plan {
        let settings = settings::Recording::default();
        let folder = folder_path();
        let table = table();
        plan(&facts(&settings, &folder, &table), |_| false).unwrap()
    }

    // Plan rules.

    #[test]
    fn the_plan_takes_the_source_video_and_the_table_encoder() {
        let plan = a_plan();
        assert_eq!(file(&plan), folder_path().join(NAME));
        assert_eq!((plan.width, plan.height, plan.fps), (1920, 1080, 60));
        assert_eq!(plan.input_format, capture::PixelFormat::Nv12);
        // The input's range; the pipeline always writes limited range.
        assert_eq!(plan.input_range, capture::Range::Full);
        assert_eq!(plan.input_matrix, Some(capture::Matrix::Bt601));
        assert_eq!(plan.encoder.element, "nvh264enc");
        // Research R5: 1080p60 H.264.
        assert_eq!(plan.bitrate_kbps, 12_000);
    }

    #[test]
    fn a_wide_screen_is_reduced_for_the_codec_that_does_not_take_it() {
        let folder = folder_path();
        let table = [
            entry(Codec::H264, "nvh264enc", Vendor::Nvidia),
            entry(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
        ];
        let made = |width, height, codec| {
            let settings = settings::Recording {
                codec,
                ..settings::Recording::default()
            };
            let mut facts = facts(&settings, &folder, &table);
            facts.source = Some(screen_video(width, height, 60, InputMemory::D3d12));
            let plan = plan(&facts, |_| false).unwrap();
            ((plan.width, plan.height), plan.input_size, plan.bitrate_kbps)
        };
        // The bitrate is the size made's: 1152 lines, not 2160.
        assert_eq!(
            made(5120, 1440, RecordCodec::H264),
            ((4096, 1152), Some((5120, 1440)), 24_000)
        );
        assert_eq!(
            made(7680, 2160, RecordCodec::H264),
            ((4096, 1152), Some((7680, 2160)), 24_000)
        );
        assert_eq!(made(7680, 2160, RecordCodec::Hevc), ((7680, 2160), None, 42_000));
        assert_eq!(made(3840, 2160, RecordCodec::H264), ((3840, 2160), None, 60_000));
    }

    #[test]
    fn the_name_takes_a_number_when_taken() {
        let settings = settings::Recording::default();
        let folder = folder_path();
        let table = table();
        let taken = [folder.join(NAME), folder.join("CapturaX 2026-12-01 09-05-07 (2).mp4")];
        let plan = plan(&facts(&settings, &folder, &table), |path| {
            taken.iter().any(|t| t == path)
        })
        .unwrap();
        assert_eq!(file(&plan), folder.join("CapturaX 2026-12-01 09-05-07 (3).mp4"));
    }

    #[test]
    fn the_codec_picks_its_entry_else_h264() {
        let table = table();
        let element = |codec| encoder(codec, &table).map(|e| e.element);
        assert_eq!(element(RecordCodec::H264), Some("nvh264enc".into()));
        assert_eq!(element(RecordCodec::Hevc), Some("nvh265enc".into()));
        assert_eq!(element(RecordCodec::Av1), Some("nvh264enc".into()));
        assert_eq!(encoder(RecordCodec::H264, &[]), None);
        assert_eq!(
            encoder(RecordCodec::Av1, &[entry(Codec::Hevc, "vah265enc", Vendor::Amd)]),
            None
        );
    }

    #[test]
    fn the_bitrate_is_automatic_or_the_chosen_mbps() {
        let mut settings = settings::Recording {
            codec: RecordCodec::Hevc,
            ..Default::default()
        };
        let folder = folder_path();
        let table = table();
        // HEVC: the H.264 table × 0.7, rounded to 0.5 Mbit/s.
        assert_eq!(
            plan(&facts(&settings, &folder, &table), |_| false)
                .unwrap()
                .bitrate_kbps,
            8_500
        );
        settings.bitrate = Some(40);
        assert_eq!(
            plan(&facts(&settings, &folder, &table), |_| false)
                .unwrap()
                .bitrate_kbps,
            40_000
        );
    }

    #[test]
    fn the_tracks_are_system_then_the_list_in_order() {
        let mut settings = settings::Recording {
            system_volume: 80,
            sources: vec![
                source(AudioSourceKind::Input, "HDMI (ezcap Live GAMER ULTRA)", 100),
                source(AudioSourceKind::App, "Discord", 50),
                source(AudioSourceKind::Input, "Microphone", 0),
            ],
            ..Default::default()
        };
        let titles = |settings: &settings::Recording| {
            tracks(settings)
                .into_iter()
                .map(|t| (t.title, t.volume, t.parts))
                .collect::<Vec<_>>()
        };
        // System, on by default, is the first source (the second track, after the mix).
        assert!(settings.system);
        assert_eq!(
            titles(&settings),
            [
                ("System".to_string(), 0.8, platform::audio::SYSTEM_IN_PARTS),
                ("HDMI (ezcap Live GAMER ULTRA)".to_string(), 1.0, false),
                ("Discord".to_string(), 0.5, true),
                ("Microphone".to_string(), 0.0, false),
            ]
        );
        settings.system = false;
        assert_eq!(titles(&settings)[0].0, "HDMI (ezcap Live GAMER ULTRA)");
        assert_eq!(titles(&settings).len(), 3);
        settings.sources.clear();
        assert!(tracks(&settings).is_empty());
        settings.system = true;
        assert_eq!(titles(&settings).len(), 1);
    }

    #[test]
    fn a_list_index_maps_to_its_recorded_source() {
        let mut settings = settings::Recording {
            sources: vec![
                source(AudioSourceKind::Input, "HDMI (ezcap Live GAMER ULTRA)", 100),
                source(AudioSourceKind::App, "Discord", 50),
                source(AudioSourceKind::Input, "Microphone", 0),
            ],
            ..Default::default()
        };
        let mapped = |settings: &settings::Recording| (0..4).map(|i| recorded_index(settings, i)).collect::<Vec<_>>();
        assert_eq!(mapped(&settings), [Some(1), Some(2), Some(3), None]);
        assert_eq!(system_index(&settings), Some(0));
        settings.system = false;
        assert_eq!(mapped(&settings), [Some(0), Some(1), Some(2), None]);
        assert_eq!(system_index(&settings), None);
    }

    #[test]
    fn system_leaves_out_the_excluded_apps_and_those_with_a_source() {
        let mut discord = source(AudioSourceKind::App, "Discord", 100);
        discord.id = "discord".into();
        let mut spotify = source(AudioSourceKind::App, "Spotify", 100);
        spotify.id = "spotify".into();
        let mut settings = settings::Recording {
            exclude: vec!["discord".into(), "obs64".into()],
            sources: vec![discord, source(AudioSourceKind::Input, "Microphone", 100), spotify],
            ..Default::default()
        };
        assert_eq!(system_exclude(&settings), ["discord", "obs64", "spotify"]);
        settings.exclude.clear();
        assert_eq!(system_exclude(&settings), ["discord", "spotify"]);
        settings.sources.clear();
        assert!(system_exclude(&settings).is_empty());
    }

    #[test]
    fn start_checks_in_order() {
        let settings = settings::Recording::default();
        let folder = folder_path();
        let table = table();
        let refused = |change: &dyn Fn(&mut StartFacts<'_>)| {
            let mut facts = facts(&settings, &folder, &table);
            change(&mut facts);
            plan(&facts, |_| false).unwrap_err()
        };
        // Everything wrong: the folder is named first.
        assert_eq!(
            refused(&|f| {
                f.folder_ready = false;
                f.free = Some(0);
                f.source = None;
                f.encoders = &[];
            }),
            Refusal::FolderNotCreatable(folder.clone())
        );
        assert_eq!(
            refused(&|f| {
                f.free = Some(MIN_FREE - 1);
                f.source = None;
            }),
            Refusal::LowSpace(folder.clone())
        );
        assert_eq!(
            refused(&|f| {
                f.source = None;
                f.encoders = &[];
            }),
            Refusal::NoSource
        );
        assert_eq!(refused(&|f| f.encoders = &[]), Refusal::NoEncoder);
        // Free space that cannot be read does not refuse.
        let mut unknown = facts(&settings, &folder, &table);
        unknown.free = None;
        assert!(plan(&unknown, |_| false).is_ok());
    }

    // Screens and windows.

    #[test]
    fn a_screen_records_at_its_native_size_and_refresh() {
        let video = screen_video(2560, 1440, 144, InputMemory::D3d12);
        assert_eq!((video.width, video.height, video.fps), (2560, 1440, 144));
        assert_eq!(video.format, capture::PixelFormat::Nv12);
        assert_eq!(video.range, capture::Range::Limited);
        assert_eq!(video.memory, InputMemory::D3d12);
    }

    #[test]
    fn a_window_size_is_rounded_down_to_even() {
        let video = screen_video(1001, 667, 60, InputMemory::System);
        assert_eq!((video.width, video.height), (1000, 666));
        let tiny = screen_video(1, 0, 60, InputMemory::System);
        assert_eq!((tiny.width, tiny.height), (2, 2));
    }

    #[test]
    fn a_source_without_a_rate_records_at_the_fallback() {
        assert_eq!(screen_video(1920, 1080, 0, InputMemory::System).fps, FALLBACK_FPS);
    }

    #[test]
    fn the_plan_takes_a_screens_video() {
        let settings = settings::Recording::default();
        let folder = folder_path();
        let table = table();
        let mut facts = facts(&settings, &folder, &table);
        facts.source = Some(screen_video(3841, 2160, 120, InputMemory::D3d12));
        let plan = plan(&facts, |_| false).unwrap();
        assert_eq!((plan.width, plan.height, plan.fps), (3840, 2160, 120));
        assert_eq!(plan.input_memory, InputMemory::D3d12);
        assert_eq!(plan.input_range, capture::Range::Limited);
    }

    fn screen(model: &str, left: i32, top: i32) -> platform::capture::Screen {
        platform::capture::Screen {
            path: format!("{model} at {left},{top}"),
            model: model.into(),
            left,
            top,
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            handle: 0,
        }
    }

    fn given(name: &str) -> ShownName {
        ShownName::Given(name.into())
    }

    #[test]
    fn screens_are_named_by_their_model() {
        let names = screen_names(&[screen("27G2G4", 0, 0), screen("VG248", 1920, 0)]);
        assert_eq!(names, [given("27G2G4"), given("VG248")]);
    }

    #[test]
    fn a_shared_or_missing_model_is_named_by_place() {
        // Listed out of place: N counts every screen left to right, then top to bottom.
        let screens = [
            screen("VG248", 1920, 0),
            screen("", 3840, -1080),
            screen("27G2G4", 0, 0),
            screen("VG248", 3840, 0),
            screen(" ", -1920, 200),
        ];
        assert_eq!(
            screen_names(&screens),
            [
                ShownName::ScreenNumber(3),
                ShownName::ScreenNumber(4),
                given("27G2G4"),
                ShownName::ScreenNumber(5),
                ShownName::ScreenNumber(1),
            ]
        );
        assert!(screen_names(&[]).is_empty());
    }

    #[test]
    fn a_window_is_named_by_its_title() {
        let window = platform::capture::Window {
            handle: 1,
            process_id: 2,
            app: "charmap".into(),
            title: "Character Map".into(),
            icon: None,
            width: 400,
            height: 300,
            minimized: false,
            screen: 0,
        };
        assert_eq!(window_name(&window), given("Character Map"));
    }

    fn window(handle: u64, screen: u64) -> platform::capture::Window {
        platform::capture::Window {
            handle,
            process_id: 2,
            app: "charmap".into(),
            title: "Character Map".into(),
            icon: None,
            width: 400,
            height: 300,
            minimized: false,
            screen,
        }
    }

    fn screen_choice(path: &str) -> settings::Recording {
        settings::Recording {
            source: settings::RecordSource::Screen,
            screen: path.into(),
            ..settings::Recording::default()
        }
    }

    #[test]
    fn resolution_and_fps_offer_native_then_the_lower_steps() {
        assert_eq!(resolution_choices(2160), [None, Some(1440), Some(1080), Some(720)]);
        assert_eq!(resolution_choices(1080), [None, Some(720)]);
        assert_eq!(resolution_choices(1440), [None, Some(1080), Some(720)]);
        assert_eq!(resolution_choices(600), [None]);
        assert_eq!(fps_choices(144), [None, Some(120), Some(60), Some(30)]);
        assert_eq!(fps_choices(60), [None, Some(30)]);
        assert_eq!(fps_choices(30), [None]);
    }

    #[test]
    fn a_screen_narrows_to_the_chosen_height_and_rate_never_above_native() {
        let video = |w, h, fps| screen_video(w, h, fps, InputMemory::D3d12);
        let size = |v: SourceVideo| (v.width, v.height, v.fps);
        // Native: unchanged.
        assert_eq!(size(narrowed(video(2560, 1440, 144), None, None)), (2560, 1440, 144));
        // 1080p of a 1440p 144 Hz screen at 60 FPS: the aspect kept.
        assert_eq!(
            size(narrowed(video(2560, 1440, 144), Some(1080), Some(60))),
            (1920, 1080, 60)
        );
        // An ultrawide 3440 × 1440 at 720p: 1720 × 720.
        assert_eq!(
            size(narrowed(video(3440, 1440, 100), Some(720), None)),
            (1720, 720, 100)
        );
        // A window's odd aspect rounds the width to even.
        assert_eq!(size(narrowed(video(1001, 1500, 60), Some(720), None)), (480, 720, 60));
        // A choice at or above native changes nothing.
        assert_eq!(
            size(narrowed(video(1920, 1080, 60), Some(1440), Some(120))),
            (1920, 1080, 60)
        );
        assert_eq!(
            size(narrowed(video(1920, 1080, 60), Some(1080), Some(60))),
            (1920, 1080, 60)
        );
        // The rest of the video stays.
        let out = narrowed(video(2560, 1440, 144), Some(720), Some(30));
        assert_eq!(
            (out.format, out.range, out.memory),
            (capture::PixelFormat::Nv12, capture::Range::Limited, InputMemory::D3d12)
        );
    }

    #[test]
    fn a_device_opens_for_the_recording_in_its_record_choices() {
        use settings::{ColorRange, DeviceChoices};
        let choices = DeviceChoices {
            mode: "auto-max-fps".into(),
            color_range: ColorRange::Full,
            record_mode: "1280x720@60".into(),
            record_range: ColorRange::Limited,
            ..DeviceChoices::default()
        };
        // The preview's device: what showing it would open.
        assert_eq!(
            device_open_choice(Some(&choices), true),
            (Some("auto-max-fps"), ColorRange::Full)
        );
        // Another device: its recording choices.
        assert_eq!(
            device_open_choice(Some(&choices), false),
            (Some("1280x720@60"), ColorRange::Limited)
        );
        // No recording mode chosen: the preview's default mode, not the preview's choice.
        let unset = DeviceChoices {
            record_mode: String::new(),
            ..choices
        };
        assert_eq!(device_open_choice(Some(&unset), false), (None, ColorRange::Limited));
        assert_eq!(device_open_choice(None, false), (None, ColorRange::Auto));
        assert_eq!(device_open_choice(None, true), (None, ColorRange::Auto));
    }

    #[test]
    fn the_saved_screen_records_when_listed() {
        let screens = [screen("27G2G4", 0, 0), screen("VG248", 1920, 0)];
        let settings = screen_choice("VG248 at 1920,0");
        assert_eq!(
            video_choice(&settings, &screens, None, &[], false),
            Some(VideoChoice::Screen(screens[1].clone()))
        );
    }

    #[test]
    fn a_saved_screen_not_listed_falls_back_to_the_device() {
        let screens = [screen("27G2G4", 0, 0)];
        let settings = screen_choice("VG248 at 1920,0");
        assert_eq!(
            video_choice(&settings, &screens, None, &[], false),
            Some(VideoChoice::Device)
        );
        // A device choice is the device's, whatever the saved screen.
        let device = settings::Recording {
            source: settings::RecordSource::Device,
            ..screen_choice("27G2G4 at 0,0")
        };
        assert_eq!(
            video_choice(&device, &screens, None, &[], false),
            Some(VideoChoice::Device)
        );
    }

    #[test]
    fn on_linux_a_saved_screen_is_the_portal_source() {
        let settings = screen_choice("");
        assert_eq!(video_choice(&settings, &[], None, &[], true), Some(VideoChoice::Portal));
        // Without a portal (FR-010), Devices still records.
        assert_eq!(
            video_choice(&settings, &[], None, &[], false),
            Some(VideoChoice::Device)
        );
    }

    #[test]
    fn the_picked_window_comes_first_and_none_when_it_is_gone() {
        let windows = [window(7, 0), window(9, 0)];
        let settings = screen_choice("27G2G4 at 0,0");
        let screens = [screen("27G2G4", 0, 0)];
        assert_eq!(
            video_choice(&settings, &screens, Some(9), &windows, false),
            Some(VideoChoice::Window(windows[1].clone()))
        );
        assert_eq!(video_choice(&settings, &screens, Some(8), &windows, false), None);
    }

    #[test]
    fn a_window_records_at_its_screens_refresh() {
        let mut fast = screen("27G2G4", 0, 0);
        (fast.handle, fast.refresh_hz) = (11, 144);
        let mut slow = screen("VG248", 1920, 0);
        slow.handle = 12;
        let screens = [fast, slow];
        assert_eq!(window_fps(&window(1, 11), &screens), 144);
        assert_eq!(window_fps(&window(1, 12), &screens), 60);
        // On no listed screen: the fallback rate.
        let unknown = window_fps(&window(1, 13), &screens);
        assert_eq!(unknown, 0);
        assert_eq!(screen_video(400, 300, unknown, InputMemory::D3d12).fps, FALLBACK_FPS);
    }

    #[test]
    fn a_portal_source_is_named_by_the_portal_else_by_its_kind() {
        use platform::screencast::CastKind;
        assert_eq!(cast_name(CastKind::Monitor, "DP-1"), given("DP-1"));
        assert_eq!(cast_name(CastKind::Window, "mpv"), given("mpv"));
        assert_eq!(cast_name(CastKind::Monitor, ""), ShownName::Screen);
        assert_eq!(cast_name(CastKind::Window, " "), ShownName::Window);
    }

    // State machine.

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn kinds(commands: &[Step]) -> Vec<&'static str> {
        commands
            .iter()
            .map(|c| match c {
                Step::Refuse(_) => "refuse",
                Step::BuildPipeline(_) => "build",
                Step::OpenSources => "open",
                Step::ShowStatus => "status",
                Step::SendEos => "eos",
                Step::Discard { .. } => "discard",
                Step::Release => "release",
                Step::StartFailed(_) => "start-failed",
                Step::EncoderFailed(_) => "encoder-failed",
                Step::SkipOnce(_) => "skip-once",
                Step::Copy { .. } => "copy",
                Step::ShowSaved(_) => "saved",
                Step::OpenPanel => "panel",
                Step::ClosePanel => "close-panel",
                Step::PlaySound(Sound::RecordStart) => "sound-start",
                Step::PlaySound(Sound::RecordStop) => "sound-stop",
                Step::PlaySound(
                    Sound::Screenshot | Sound::LiveStart | Sound::LiveStop | Sound::ViewerIn | Sound::ViewerOut,
                ) => "sound-other",
                Step::Quit => "quit",
            })
            .collect()
    }

    /// A machine recording since `at`.
    fn recording(at: Instant) -> Machine {
        let mut machine = Machine::new();
        machine.handle(Event::Start(Ok(a_plan())), at);
        machine.handle(Event::Started, at);
        assert!(matches!(machine.state(), State::Recording(_)));
        machine
    }

    fn copied(commands: &[Step]) -> Saved {
        commands
            .iter()
            .find_map(|c| match c {
                Step::Copy { path, saved } => {
                    assert_eq!(path, &saved.path);
                    Some(saved.clone())
                }
                _ => None,
            })
            .expect("a copy")
    }

    #[test]
    fn start_refused_stays_idle() {
        let mut machine = Machine::new();
        let commands = machine.handle(Event::Start(Err(Refusal::NoEncoder)), Instant::now());
        assert!(matches!(commands.as_slice(), [Step::Refuse(Refusal::NoEncoder)]));
        assert!(matches!(machine.state(), State::Idle));
    }

    #[test]
    fn start_builds_and_started_records() {
        let at = Instant::now();
        let mut machine = Machine::new();
        let commands = machine.handle(Event::Start(Ok(a_plan())), at);
        assert_eq!(kinds(&commands), ["build", "open", "status"]);
        assert!(matches!(&commands[0], Step::BuildPipeline(plan) if file(plan).ends_with(NAME)));
        assert!(matches!(machine.state(), State::Starting { .. }));
        assert!(!machine.is_recording());
        assert_eq!(machine.status(at), None);
        // A second Start is ignored.
        assert!(machine.handle(Event::Start(Ok(a_plan())), at).is_empty());

        assert_eq!(
            kinds(&machine.handle(Event::Started, at + secs(1))),
            ["sound-start", "close-panel", "status"]
        );
        assert!(machine.is_recording());
        assert_eq!(
            machine.status(at + secs(3)),
            Some(Status {
                elapsed: secs(2),
                size: 0
            })
        );
        assert!(machine.handle(Event::Start(Ok(a_plan())), at).is_empty());
    }

    #[test]
    fn a_failed_encoder_gives_its_format_to_the_next_one_or_to_h264() {
        use record::encoders::{Vendor, mark_failed, order};
        let entry = |codec, element, vendor| Encoder::new(codec, element, vendor);
        let mut validated = vec![
            entry(Codec::H264, "nvh264enc", Vendor::Nvidia),
            entry(Codec::H264, "x264enc", Vendor::Software),
            entry(Codec::Hevc, "nvh265enc", Vendor::Nvidia),
            entry(Codec::Hevc, "amfh265enc", Vendor::Amd),
        ];
        let hevc = |validated: &[Encoder]| encoder(RecordCodec::Hevc, &order(validated, Some(Vendor::Nvidia)));
        assert_eq!(hevc(&validated).map(|e| e.element), Some("nvh265enc".into()));
        // NVENC's HEVC failed at Start: AMD's takes its place in Codec.
        mark_failed(&mut validated, "nvh265enc");
        assert_eq!(hevc(&validated).map(|e| e.element), Some("amfh265enc".into()));
        // No HEVC left: the format leaves the table, and a saved HEVC records H.264.
        mark_failed(&mut validated, "amfh265enc");
        let table = order(&validated, Some(Vendor::Nvidia));
        assert!(table.iter().all(|e| e.codec != Codec::Hevc));
        assert_eq!(hevc(&validated).map(|e| e.element), Some("nvh264enc".into()));
        // The hardware H.264 failed: the software one.
        mark_failed(&mut validated, "nvh264enc");
        assert_eq!(
            encoder(RecordCodec::H264, &order(&validated, None)).map(|e| e.element),
            Some("x264enc".into())
        );
    }

    #[test]
    fn a_start_that_fails_goes_back_idle() {
        let at = Instant::now();
        let mut machine = Machine::new();
        machine.handle(Event::Start(Ok(a_plan())), at);
        let commands = machine.handle(
            Event::Failed(RecordError::EncoderFailed(record::encoders::Failure::Repeats)),
            at,
        );
        assert_eq!(
            kinds(&commands),
            ["discard", "encoder-failed", "start-failed", "status"]
        );
        assert!(matches!(&commands[0], Step::Discard { path } if path.ends_with(NAME)));
        assert!(matches!(&commands[1], Step::EncoderFailed(element) if element == "nvh264enc"));
        assert!(matches!(
            commands[2],
            Step::StartFailed(RecordError::EncoderFailed(record::encoders::Failure::Repeats))
        ));
        assert!(matches!(machine.state(), State::Idle));

        // A failure that may pass keeps the encoder in the table.
        machine.handle(Event::Start(Ok(a_plan())), at);
        let commands = machine.handle(Event::Failed(RecordError::EncoderFailed(Failure::Passing)), at);
        assert_eq!(kinds(&commands), ["discard", "skip-once", "start-failed", "status"]);
        assert!(matches!(&commands[1], Step::SkipOnce(element) if element == "nvh264enc"));

        // Another error does not mark the encoder.
        machine.handle(Event::Start(Ok(a_plan())), at);
        let commands = machine.handle(Event::Failed(RecordError::NotWritable), at);
        assert_eq!(kinds(&commands), ["discard", "start-failed", "status"]);
    }

    #[test]
    fn a_start_without_a_frame_fails_at_its_limit() {
        let at = Instant::now();
        let mut machine = Machine::new();
        machine.handle(Event::Start(Ok(a_plan())), at);
        assert_eq!(machine.start_by(), Some(at + START_LIMIT));
        assert!(machine.handle(Event::Tick, at + secs(4)).is_empty());
        assert!(matches!(machine.state(), State::Starting { .. }));
        let commands = machine.handle(Event::Tick, at + START_LIMIT);
        assert_eq!(kinds(&commands), ["discard", "start-failed", "status"]);
        assert!(matches!(&commands[0], Step::Discard { path } if path.ends_with(NAME)));
        assert!(matches!(machine.state(), State::Idle));
        assert_eq!(machine.start_by(), None);

        // A frame in time: recording, no limit any more.
        machine.handle(Event::Start(Ok(a_plan())), at);
        machine.handle(Event::Started, at + secs(1));
        assert_eq!(machine.start_by(), None);
    }

    #[test]
    fn a_start_is_cancelled_by_stop_and_source_ends() {
        for event in [
            Event::Stop(StopFrom::Button),
            Event::Stop(StopFrom::Hotkey),
            Event::WindowClosed,
            Event::SharingStopped,
        ] {
            let mut machine = Machine::new();
            machine.handle(Event::Start(Ok(a_plan())), Instant::now());
            assert_eq!(kinds(&machine.handle(event, Instant::now())), ["discard", "status"]);
            assert!(matches!(machine.state(), State::Idle));
        }
    }

    #[test]
    fn stop_when_idle_opens_the_panel_from_the_tray_only() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(kinds(&machine.handle(Event::Stop(StopFrom::Tray), at)), ["panel"]);
        assert!(machine.handle(Event::Stop(StopFrom::Hotkey), at).is_empty());
        assert!(machine.handle(Event::Stop(StopFrom::Button), at).is_empty());
        assert!(matches!(machine.state(), State::Idle));
    }

    #[test]
    fn a_start_from_the_hotkey_records_and_stops() {
        let at = Instant::now();
        let mut machine = Machine::new();
        let commands = machine.handle(Event::Start(Ok(a_plan())), at);
        assert_eq!(kinds(&commands), ["build", "open", "status"]);
        assert_eq!(
            kinds(&machine.handle(Event::Started, at)),
            ["sound-start", "close-panel", "status"]
        );
        assert_eq!(
            kinds(&machine.handle(Event::Stop(StopFrom::Hotkey), at)),
            ["sound-stop", "eos", "status"]
        );
    }

    #[test]
    fn a_start_that_does_not_record_never_opens_the_panel() {
        let at = Instant::now();
        let mut machine = Machine::new();
        for refusal in [
            Refusal::FolderNotCreatable(folder_path()),
            Refusal::LowSpace(folder_path()),
            Refusal::NoSource,
            Refusal::NoEncoder,
        ] {
            assert_eq!(kinds(&machine.handle(Event::Start(Err(refusal)), at)), ["refuse"]);
            assert!(matches!(machine.state(), State::Idle));
        }

        machine.handle(Event::Start(Ok(a_plan())), at);
        let commands = machine.handle(Event::Failed(RecordError::NotWritable), at);
        assert_eq!(kinds(&commands), ["discard", "start-failed", "status"]);

        // Cancelled by the hotkey while starting: nothing to explain.
        machine.handle(Event::Start(Ok(a_plan())), at);
        assert_eq!(
            kinds(&machine.handle(Event::Stop(StopFrom::Hotkey), at)),
            ["discard", "status"]
        );
    }

    #[test]
    fn stop_finishes_then_copies() {
        let at = Instant::now();
        let mut machine = recording(at);
        machine.handle(Event::Size(812_000_000), at + secs(5));
        let commands = machine.handle(Event::Stop(StopFrom::Button), at + secs(10));
        assert_eq!(kinds(&commands), ["sound-stop", "eos", "status"]);
        assert!(matches!(
            machine.state(),
            State::Finishing {
                reason: Reason::User,
                ..
            }
        ));
        assert!(machine.is_recording());
        // The elapsed time stops at the stop; sizes still come.
        machine.handle(Event::Size(813_000_000), at + secs(11));
        assert_eq!(
            machine.status(at + secs(20)),
            Some(Status {
                elapsed: secs(10),
                size: 813_000_000
            })
        );
        // Stop again, ticks and source events are ignored while finishing.
        for event in [Event::Stop(StopFrom::Hotkey), Event::Tick, Event::SourceMissing(at)] {
            assert!(machine.handle(event, at + secs(11)).is_empty());
        }

        let commands = machine.handle(Event::Finished, at + secs(11));
        assert_eq!(kinds(&commands), ["release", "status", "copy"]);
        let saved = copied(&commands);
        assert!(saved.path.ends_with(NAME));
        assert_eq!(saved.reason, None);
        assert_eq!(saved.missing, Duration::ZERO);
        assert!(matches!(machine.state(), State::Idle));
        assert!(!machine.is_recording());
    }

    #[test]
    fn a_source_that_ends_names_the_reason() {
        for (event, reason) in [
            (Event::WindowClosed, Reason::WindowClosed),
            (Event::SharingStopped, Reason::SharingStopped),
        ] {
            let at = Instant::now();
            let mut machine = recording(at);
            assert_eq!(kinds(&machine.handle(event, at)), ["sound-stop", "eos", "status"]);
            let saved = copied(&machine.handle(Event::Finished, at));
            assert_eq!(saved.reason, Some(reason));
        }
    }

    #[test]
    fn a_failure_while_recording_finishes_at_once() {
        for (error, reason) in [
            (RecordError::DiskFull, Reason::DiskFull),
            (RecordError::NotWritable, Reason::NotWritable),
            (
                RecordError::EncoderFailed(record::encoders::Failure::Repeats),
                Reason::Error,
            ),
            (RecordError::Other("x".into()), Reason::Error),
        ] {
            let at = Instant::now();
            let mut machine = recording(at);
            let commands = machine.handle(Event::Failed(error), at);
            // No end of stream and no `Finished`: the file keeps what was written.
            assert_eq!(kinds(&commands), ["sound-stop", "release", "status", "copy"]);
            assert_eq!(copied(&commands).reason, Some(reason));
            assert!(matches!(machine.state(), State::Idle));
        }
    }

    #[test]
    fn the_sounds_play_only_entering_and_leaving_recording() {
        let at = Instant::now();
        let sounds = |commands: &[Step]| {
            kinds(commands)
                .into_iter()
                .filter(|kind| kind.starts_with("sound"))
                .collect::<Vec<_>>()
        };
        let mut machine = Machine::new();
        // A refused, failed or cancelled start: no sound.
        let commands = machine.handle(Event::Start(Err(Refusal::NoSource)), at);
        assert!(sounds(&commands).is_empty());
        assert!(sounds(&machine.handle(Event::Start(Ok(a_plan())), at)).is_empty());
        assert!(sounds(&machine.handle(Event::Failed(RecordError::NotWritable), at)).is_empty());
        machine.handle(Event::Start(Ok(a_plan())), at);
        assert!(sounds(&machine.handle(Event::Stop(StopFrom::Hotkey), at)).is_empty());

        // Stopped: the stop sound once, none while finishing.
        let mut machine = recording(at);
        assert_eq!(
            sounds(&machine.handle(Event::Stop(StopFrom::Button), at)),
            ["sound-stop"]
        );
        assert!(sounds(&machine.handle(Event::Stop(StopFrom::Hotkey), at)).is_empty());
        assert!(sounds(&machine.handle(Event::Quit, at)).is_empty());
        assert!(sounds(&machine.handle(Event::Finished, at)).is_empty());

        // A `Finished` while recording (the pipeline ended by itself) also stops.
        let mut machine = recording(at);
        assert_eq!(sounds(&machine.handle(Event::Finished, at)), ["sound-stop"]);
        let mut machine = recording(at);
        machine.handle(Event::Stop(StopFrom::Button), at);
        assert!(sounds(&machine.handle(Event::Failed(RecordError::DiskFull), at)).is_empty());
    }

    #[test]
    fn a_failure_while_finishing_ends_it() {
        let at = Instant::now();
        let mut machine = recording(at);
        machine.handle(Event::Stop(StopFrom::Button), at);
        let commands = machine.handle(Event::Failed(RecordError::DiskFull), at);
        assert_eq!(copied(&commands).reason, Some(Reason::DiskFull));

        // A reason already given is kept.
        let mut machine = recording(at);
        machine.handle(Event::WindowClosed, at);
        let commands = machine.handle(Event::Failed(RecordError::Other("eos".into())), at);
        assert_eq!(copied(&commands).reason, Some(Reason::WindowClosed));
    }

    #[test]
    fn missing_spans_add_up_in_the_notice() {
        let at = Instant::now();
        let mut machine = recording(at);
        machine.handle(Event::SourceMissing(at + secs(10)), at + secs(10));
        // A second notice of the same span does not restart it.
        machine.handle(Event::SourceMissing(at + secs(20)), at + secs(20));
        machine.handle(Event::SourceBack, at + secs(70));
        machine.handle(Event::SourceBack, at + secs(80));
        // A span still open at the stop counts up to the stop.
        machine.handle(Event::SourceMissing(at + secs(100)), at + secs(100));
        machine.handle(Event::Stop(StopFrom::Button), at + secs(170));
        let saved = copied(&machine.handle(Event::Finished, at + secs(500)));
        assert_eq!(saved.missing, secs(130));
        assert_eq!(missing_text(saved.missing), "2 min 10 s");
    }

    #[test]
    fn a_device_tried_for_long_is_held_and_its_whole_time_is_counted() {
        // Reliability FR-003: the tries have no limit, so neither has the wait for them.
        let at = Instant::now();
        let mut recording = feature_recording(at);
        // The failure is reported up to 1 s after it happened: the count is from the failure.
        let failed = at + secs(10);
        let missing = Event::HeldDevice(DeviceChange::Missing(failed));
        let outs = on(&mut recording, missing, failed + Duration::from_millis(900));
        assert!(matches!(
            outs.as_slice(),
            [Out::Tell(Note::SourceChanged(Consumer::Recording))]
        ));
        for second in 11..610 {
            let outs = on(&mut recording, Event::Tick, at + secs(second));
            assert!(
                outs.iter().all(|out| matches!(out, Out::Do(Command::Show(_)))),
                "{second} s"
            );
        }
        assert!(matches!(recording.machine().state(), State::Recording(_)));
        let outs = on(&mut recording, Event::HeldDevice(DeviceChange::Back), at + secs(610));
        assert!(matches!(
            outs.as_slice(),
            [Out::Tell(Note::SourceChanged(Consumer::Recording))]
        ));
        assert!(matches!(recording.machine().state(), State::Recording(_)));
        on(&mut recording, Event::Stop(StopFrom::Button), at + secs(700));
        on(&mut recording, Event::Released, at + secs(700));
        on(&mut recording, recorder(RecordEvent::Finished), at + secs(701));
        let outs = on(&mut recording, Event::Released, at + secs(701));
        let saved = outs.iter().find_map(|out| match out {
            Out::Do(Command::Copy { saved, .. }) => Some(saved),
            _ => None,
        });
        assert_eq!(
            saved.map(|saved| (saved.missing, saved.reason)),
            Some((secs(600), None))
        );
    }

    #[test]
    fn a_failure_from_before_the_recording_counts_from_its_start() {
        let at = Instant::now() + secs(5);
        let mut machine = recording(at);
        machine.handle(Event::SourceMissing(at - secs(1)), at);
        machine.handle(Event::SourceBack, at + secs(3));
        machine.handle(Event::Stop(StopFrom::Button), at + secs(9));
        let saved = copied(&machine.handle(Event::Finished, at + secs(9)));
        assert_eq!(saved.missing, secs(3));
    }

    #[test]
    fn ticks_show_the_status_while_recording() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert!(machine.handle(Event::Tick, at).is_empty());
        machine.handle(Event::Start(Ok(a_plan())), at);
        assert!(machine.handle(Event::Tick, at).is_empty());
        machine.handle(Event::Started, at);
        assert_eq!(kinds(&machine.handle(Event::Tick, at)), ["status"]);
    }

    #[test]
    fn copied_shows_the_notice_in_any_state() {
        let at = Instant::now();
        let saved = Saved {
            path: folder_path().join(NAME),
            reason: None,
            missing: Duration::ZERO,
        };
        let mut machine = Machine::new();
        let commands = machine.handle(Event::Copied(saved.clone()), at);
        assert!(matches!(commands.as_slice(), [Step::ShowSaved(shown)] if *shown == saved));
        // A new recording may run meanwhile (FR-028).
        let mut machine = recording(at);
        assert_eq!(kinds(&machine.handle(Event::Copied(saved), at)), ["saved"]);
        assert!(matches!(machine.state(), State::Recording(_)));
    }

    #[test]
    fn quit_when_idle_or_starting_is_at_once() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(kinds(&machine.handle(Event::Quit, at)), ["quit"]);
        machine.handle(Event::Start(Ok(a_plan())), at);
        assert_eq!(kinds(&machine.handle(Event::Quit, at)), ["discard", "status", "quit"]);
        assert!(matches!(machine.state(), State::Idle));
    }

    #[test]
    fn quit_while_recording_waits_for_the_file() {
        let at = Instant::now();
        let mut machine = recording(at);
        assert_eq!(kinds(&machine.handle(Event::Quit, at)), ["sound-stop", "eos", "status"]);
        assert!(matches!(
            machine.state(),
            State::Finishing {
                reason: Reason::Quit,
                ..
            }
        ));
        assert_eq!(machine.quit_by(), Some(at + QUIT_LIMIT));
        // No copy: it would be cancelled at quit.
        assert_eq!(
            kinds(&machine.handle(Event::Finished, at + secs(1))),
            ["release", "status", "quit"]
        );
        assert_eq!(machine.quit_by(), None);
    }

    #[test]
    fn quit_while_finishing_keeps_the_stop_and_waits() {
        let at = Instant::now();
        let mut machine = recording(at);
        machine.handle(Event::Stop(StopFrom::Button), at);
        assert!(machine.handle(Event::Quit, at + secs(1)).is_empty());
        assert!(matches!(
            machine.state(),
            State::Finishing {
                reason: Reason::User,
                ..
            }
        ));
        assert_eq!(machine.quit_by(), Some(at + secs(1) + QUIT_LIMIT));
        let commands = machine.handle(Event::Failed(RecordError::DiskFull), at + secs(2));
        assert_eq!(kinds(&commands), ["release", "status", "quit"]);
    }

    #[test]
    fn quit_gives_up_after_the_limit() {
        let at = Instant::now();
        let mut machine = recording(at);
        machine.handle(Event::Quit, at);
        assert!(machine.handle(Event::Tick, at + secs(4)).is_empty());
        assert_eq!(
            kinds(&machine.handle(Event::Tick, at + QUIT_LIMIT)),
            ["release", "quit"]
        );
        assert!(matches!(machine.state(), State::Idle));
        assert_eq!(machine.quit_by(), None);
    }

    // Texts.

    #[test]
    fn bubble_text_per_display() {
        let status = Status {
            elapsed: secs(12 * 60 + 34),
            size: 1_420_000_000,
        };
        assert_eq!(bubble_text(RecordingDisplay::Time, status), "00:12:34");
        assert_eq!(bubble_text(RecordingDisplay::Size, status), "1.4 GB");
        assert_eq!(bubble_text(RecordingDisplay::TimeSize, status), "00:12:34 · 1.4 GB");
        assert_eq!(bubble_text(RecordingDisplay::Rec, status), "00:12:34");
        let start = Status {
            elapsed: Duration::ZERO,
            size: 0,
        };
        assert_eq!(bubble_text(RecordingDisplay::TimeSize, start), "00:00:00 · 0 MB");
    }

    #[test]
    fn bubble_display_follows_the_menu() {
        for display in [
            RecordingDisplay::Time,
            RecordingDisplay::Size,
            RecordingDisplay::TimeSize,
            RecordingDisplay::Rec,
        ] {
            assert_eq!(bubble_display(bubble_index(display)), display);
        }
        assert_eq!(bubble_display(3), RecordingDisplay::Rec);
        assert_eq!(bubble_display(-1), RecordingDisplay::TimeSize);
        assert_eq!(bubble_display(7), RecordingDisplay::TimeSize);
    }

    #[test]
    fn elapsed_is_hours_minutes_seconds() {
        assert_eq!(elapsed_text(Duration::ZERO), "00:00:00");
        assert_eq!(elapsed_text(Duration::from_millis(59_999)), "00:00:59");
        assert_eq!(elapsed_text(secs(3 * 3600 + 25 * 60 + 7)), "03:25:07");
        assert_eq!(elapsed_text(secs(100 * 3600)), "100:00:00");
    }

    #[test]
    fn sizes_are_megabytes_then_gigabytes() {
        assert_eq!(size_text(0), "0 MB");
        assert_eq!(size_text(812_400_000), "812 MB");
        assert_eq!(size_text(999_400_000), "999 MB");
        assert_eq!(size_text(999_600_000), "1.0 GB");
        assert_eq!(size_text(1_420_000_000), "1.4 GB");
        assert_eq!(size_text(25_960_000_000), "26.0 GB");
    }

    #[test]
    fn missing_times_leave_zero_parts_out() {
        assert_eq!(missing_text(secs(130)), "2 min 10 s");
        assert_eq!(missing_text(secs(45)), "45 s");
        assert_eq!(missing_text(secs(180)), "3 min");
        assert_eq!(missing_text(secs(3780)), "1 h 3 min");
        assert_eq!(missing_text(secs(3601)), "1 h 1 s");
        assert_eq!(missing_text(Duration::from_millis(200)), "1 s");
        assert_eq!(missing_text(Duration::from_millis(1600)), "2 s");
    }

    // The feature around the machine (code structure T036).

    type Outs = Vec<Out<Command, Edit>>;

    /// The outs without "Starting…" and the `[record]` line's asks, which have their own tests.
    fn quiet(outs: Outs) -> Outs {
        outs.into_iter()
            .filter(|out| !matches!(out, Out::Do(Command::ShowStarting(_) | Command::Stats(_))))
            .collect()
    }

    #[test]
    fn start_reads_starting_while_its_source_waits_or_the_machine_starts() {
        use crate::features::device_source::logic::Hold as DeviceHold;
        let settings = settings::Settings::default();
        let mut recording = Recording::default();
        let handle = |recording: &mut Recording, event: Event, facts: &Facts| {
            let ctx = Ctx {
                now: Instant::now(),
                wall: std::time::SystemTime::UNIX_EPOCH,
                settings: &settings,
                facts,
                os: crate::core::Os::Windows,
            };
            recording
                .handle(
                    Input {
                        event,
                        found: None,
                        tapdrop: None,
                    },
                    &ctx,
                )
                .into_iter()
                .filter_map(|out| match out {
                    Out::Do(Command::ShowStarting(starting)) => Some(starting),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // Its device waits to play: "Starting…", once.
        let mut waiting = Facts::default();
        waiting.device_source.recording = Some(DeviceHold {
            id: "card".into(),
            waiting: Some(Instant::now()),
            missing: false,
            native: crate::features::live::logic::Native { height: 0, fps: 0 },
        });
        assert_eq!(handle(&mut recording, Event::SourceWaiting, &waiting), [true]);
        assert!(handle(&mut recording, Event::SourceWaiting, &waiting).is_empty());
        // It plays: no more.
        assert_eq!(handle(&mut recording, Event::SourceWaiting, &Facts::default()), [false]);
    }

    fn on(recording: &mut Recording, event: Event, now: Instant) -> Outs {
        let settings = settings::Settings::default();
        let facts = Facts::default();
        let ctx = Ctx {
            now,
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        quiet(recording.handle(
            Input {
                event,
                found: None,
                tapdrop: None,
            },
            &ctx,
        ))
    }

    fn said(outs: &Outs) -> Vec<&'static str> {
        outs.iter()
            .map(|out| match out {
                Out::Do(Command::Measure { .. }) => "measure",
                Out::Do(Command::Build { .. }) => "build",
                Out::Do(Command::Stop) => "eos",
                Out::Do(Command::Discard { .. }) => "discard",
                Out::Do(Command::Drop) => "drop",
                Out::Do(Command::Copy { .. }) => "copy",
                Out::Do(Command::Show(_)) => "show",
                Out::Do(Command::OpenPanel) => "open-panel",
                Out::Do(Command::ClosePanel) => "close-panel",
                Out::Do(Command::Probe(_)) => "probe",
                Out::Do(Command::Exit) => "exit",
                Out::Save(_) => "save",
                Out::Tell(Note::PipelineBuilt { .. }) => "built",
                Out::Tell(Note::RecordingStopping) => "stopping",
                Out::Tell(Note::RecordingReleasing) => "releasing",
                Out::Tell(Note::RecordingChanged(true)) => "began",
                Out::Tell(Note::RecordingChanged(false)) => "ended",
                Out::Do(Command::ListScreens { .. }) => "list-screens",
                Out::Do(_) => "panel",
                Out::Tell(Note::WindowAsked) => "window",
                Out::Tell(Note::PlaySound(Sound::RecordStart)) => "sound-start",
                Out::Tell(Note::PlaySound(Sound::RecordStop)) => "sound-stop",
                Out::Tell(Note::ShowNotice(EventNotice::RecordingRefused(_))) => "refused",
                Out::Tell(Note::ShowNotice(EventNotice::RecordingNotStarted(_))) => "not-started",
                Out::Tell(Note::ShowNotice(EventNotice::RecordingSaved(_))) => "saved",
                Out::Tell(_) => "other",
            })
            .collect()
    }

    fn measures(taken: &[&str]) -> Measures {
        Measures {
            folder: folder_path(),
            folder_ready: true,
            free: Some(MIN_FREE),
            now: NOW,
            taken: taken.iter().map(|name| name.to_string()).collect(),
        }
    }

    /// Start goes on with `source`, as after its choice.
    fn begin(recording: &mut Recording, source: Option<SourceVideo>) -> Outs {
        recording.begin(source, Box::default())
    }

    fn recorder(event: RecordEvent) -> Event {
        Event::Recorder { serial: 1, event }
    }

    /// A feature recording since `at`, the encoders validated.
    pub(crate) fn feature_recording(at: Instant) -> Recording {
        let mut recording = Recording::default();
        on(&mut recording, Event::Encoders(table()), at);
        begin(&mut recording, Some(VIDEO));
        on(&mut recording, Event::Measured(measures(&[])), at);
        on(&mut recording, recorder(RecordEvent::Started), at);
        assert!(recording.machine().is_recording());
        recording
    }

    #[test]
    fn begin_measures_then_plans_with_a_free_name_and_builds() {
        let at = Instant::now();
        let mut recording = Recording::default();
        let outs = begin(&mut recording, Some(VIDEO));
        assert!(
            matches!(outs.as_slice(), [Out::Do(Command::Measure { setting })] if setting == settings::DEFAULT_FOLDER)
        );
        let outs = on(&mut recording, Event::Measured(measures(&[NAME])), at);
        assert_eq!(said(&outs), ["build", "built", "show"]);
        assert!(matches!(
            &outs[0],
            Out::Do(Command::Build { plan, kind: "device" })
                if file(plan).ends_with("CapturaX 2026-12-01 09-05-07 (2).mp4")
        ));
        assert!(recording.machine().is_starting());
        // Not idle: another Start measures nothing; measures with no Start under way do nothing.
        assert!(begin(&mut recording, Some(VIDEO)).is_empty());
        assert!(on(&mut recording, Event::Measured(measures(&[])), at).is_empty());
    }

    #[test]
    fn a_refused_start_tells_why_once_the_sources_are_let_go() {
        let at = Instant::now();
        let mut recording = Recording::default();
        begin(&mut recording, None);
        let outs = on(&mut recording, Event::Measured(measures(&[])), at);
        assert_eq!(said(&outs), ["releasing"]);
        assert!(matches!(
            on(&mut recording, Event::Released, at).as_slice(),
            [Out::Tell(Note::ShowNotice(EventNotice::RecordingRefused(
                Refusal::NoSource
            )))]
        ));
        // `App`'s own refusal: the source did not open.
        let outs = on(&mut recording, Event::Start(Err(Refusal::NoSource)), at);
        assert_eq!(said(&outs), ["releasing"]);
        assert_eq!(said(&on(&mut recording, Event::Released, at)), ["refused"]);
        // A release nobody waited for does nothing.
        assert!(on(&mut recording, Event::Released, at).is_empty());
    }

    #[test]
    fn the_recorder_s_events_reach_the_machine_and_the_footer_change_is_told() {
        let at = Instant::now();
        let mut recording = Recording::default();
        begin(&mut recording, Some(VIDEO));
        on(&mut recording, Event::Measured(measures(&[])), at);
        let outs = on(&mut recording, recorder(RecordEvent::Started), at);
        assert_eq!(said(&outs), ["sound-start", "close-panel", "show", "began"]);
        assert!(on(&mut recording, recorder(RecordEvent::Size(5_000_000)), at).is_empty());
        let shown = on(&mut recording, Event::Tick, at + secs(1));
        assert!(matches!(
            shown.as_slice(),
            [Out::Do(Command::Show(Shown { recording: true, footer: Some((elapsed, size)), bubble }))]
                if elapsed == "00:00:01" && size == "5 MB" && bubble == "00:00:01 · 5 MB"
        ));
        // A failure finishes at once: the stop sound, then what follows the release.
        let outs = on(
            &mut recording,
            recorder(RecordEvent::Failed(RecordError::DiskFull)),
            at + secs(2),
        );
        assert_eq!(said(&outs), ["sound-stop", "releasing"]);
        assert_eq!(
            said(&on(&mut recording, Event::Released, at + secs(2))),
            ["drop", "show", "ended", "copy"]
        );
    }

    #[test]
    fn a_stop_lets_the_sound_go_then_ends_the_stream_and_releases_the_source_once_finished() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let outs = on(&mut recording, Event::Stop(StopFrom::Button), at + secs(3));
        assert_eq!(said(&outs), ["sound-stop", "stopping"]);
        // What comes meanwhile waits behind it (a size while finishing changes nothing shown).
        assert!(on(&mut recording, recorder(RecordEvent::Size(1)), at + secs(3)).is_empty());
        assert_eq!(
            said(&on(&mut recording, Event::Released, at + secs(3))),
            ["eos", "show"]
        );
        let outs = on(&mut recording, recorder(RecordEvent::Finished), at + secs(4));
        assert_eq!(said(&outs), ["releasing"]);
        let outs = on(&mut recording, Event::Released, at + secs(4));
        assert_eq!(said(&outs), ["drop", "show", "ended", "copy"]);
        let Some(Out::Do(Command::Copy { saved, .. })) = outs.last() else {
            panic!("a copy");
        };
        let saved = saved.clone();
        let outs = on(
            &mut recording,
            Event::CopyEnded {
                serial: 2,
                saved: saved.clone(),
                result: Ok(()),
            },
            at + secs(5),
        );
        assert!(
            matches!(outs.as_slice(), [Out::Tell(Note::ShowNotice(EventNotice::RecordingSaved(shown)))] if *shown == saved)
        );
        // A copy that failed still tells the saved file.
        let outs = on(
            &mut recording,
            Event::CopyEnded {
                serial: 3,
                saved,
                result: Err(RecordError::DiskFull),
            },
            at + secs(5),
        );
        assert_eq!(said(&outs), ["saved"]);
    }

    #[test]
    fn the_tray_s_record_when_idle_opens_the_panel_and_asks_for_the_window() {
        let mut recording = Recording::default();
        let outs = on(&mut recording, Event::Stop(StopFrom::Tray), Instant::now());
        assert_eq!(said(&outs), ["open-panel", "window"]);
    }

    #[test]
    fn the_encoder_table_follows_the_probe_and_the_failures() {
        let at = Instant::now();
        let mut recording = Recording::default();
        let published = |recording: &Recording| {
            let mut facts = Facts::default();
            recording.publish(&mut facts);
            facts.recording
        };
        assert_eq!(published(&recording).table, [probing()]);
        assert_eq!(published(&recording).live_encoder, Some(probing()));
        assert!(matches!(
            on(&mut recording, Event::Probe(0x10de), at).as_slice(),
            [Out::Do(Command::Probe(Some(Vendor::Nvidia)))]
        ));
        // Once per run.
        assert!(on(&mut recording, Event::Probe(0x10de), at).is_empty());
        // The panel does not wait for the check: Quality shows H.264 Software meanwhile.
        assert_eq!(
            said(&on(&mut recording, Event::Show(Part::Quality), at)),
            ["list-screens"]
        );
        assert_eq!(published(&recording).table, [probing()]);
        assert_eq!(
            said(&on(&mut recording, Event::Encoders(table()), at)),
            ["list-screens"]
        );
        assert_eq!(published(&recording).table, table());
        // The live's failed encoder leaves the table for the recording too.
        assert_eq!(
            said(&on(&mut recording, Event::EncoderFailed("nvh264enc".into()), at)),
            ["list-screens"]
        );
        assert_eq!(published(&recording).table, [table()[1].clone()]);
        assert_eq!(published(&recording).live_encoder, None);
        // The recording's own: the start fails and the table loses it.
        begin(&mut recording, Some(VIDEO));
        let settings = settings::Recording {
            codec: RecordCodec::Hevc,
            ..Default::default()
        };
        recording.begin(Some(VIDEO), Box::new(settings));
        on(&mut recording, Event::Measured(measures(&[])), at);
        let outs = on(
            &mut recording,
            recorder(RecordEvent::Failed(RecordError::EncoderFailed(
                record::encoders::Failure::Repeats,
            ))),
            at,
        );
        assert_eq!(said(&outs), ["releasing"]);
        assert_eq!(
            said(&on(&mut recording, Event::Released, at)),
            ["discard", "list-screens", "not-started", "show"]
        );
        assert!(published(&recording).table.is_empty());
    }

    /// Asks for a start with `ask` and gives the encoder it builds with; the start then fails with
    /// `failure`.
    fn built_then_failed(recording: &mut Recording, ask: Event, failure: Failure) -> String {
        let at = Instant::now();
        let screen = screen("27G2G4", 0, 0);
        let settings = screen_settings(&screen);
        let held = screen_held(&screen, crate::features::screen_source::logic::Stage::Ready);
        let found = Found {
            screens: vec![screen],
            ..Found::default()
        };
        // The screen is asked for first, then ready: the start comes back by another event.
        on_found(recording, ask, Some(&found), &settings, &Facts::default());
        let ready = Event::HeldScreen(ScreenChange::Ready);
        on_found(recording, ready, Some(&found), &settings, &held);
        let outs = on(recording, Event::Measured(measures(&[])), at);
        let Some(Out::Do(Command::Build { plan, .. })) = outs.first() else {
            panic!("nothing built: {:?}", said(&outs));
        };
        let element = plan.encoder.element.clone();
        on(
            recording,
            recorder(RecordEvent::Failed(RecordError::EncoderFailed(failure))),
            at,
        );
        // The notice comes, and nothing is tried again by itself.
        let outs = on(recording, Event::Released, at);
        assert!(said(&outs).contains(&"not-started") && !said(&outs).contains(&"build"));
        assert!(recording.machine().is_idle());
        element
    }

    /// The reduced size `outs` tell.
    fn told_reduced(outs: &Outs) -> Option<Reduced> {
        outs.iter().find_map(|out| match out {
            Out::Tell(Note::ShowNotice(EventNotice::RecordingReduced(reduced))) => Some(*reduced),
            _ => None,
        })
    }

    #[test]
    fn a_reduced_recording_is_told_once_it_records_unless_the_panel_warned_of_it() {
        let at = Instant::now();
        let mut wide = screen("Wide", 0, 0);
        (wide.width, wide.height) = (5120, 1440);
        let settings = screen_settings(&wide);
        let mut held = screen_held(&wide, crate::features::screen_source::logic::Stage::Ready);
        if let Some(hold) = &mut held.screen_source.recording {
            (hold.width, hold.height) = (5120, 1440);
        }
        let found = Found {
            screens: vec![wide],
            ..Found::default()
        };
        let want = Reduced {
            size: (4096, 1152),
            codec: Codec::H264,
        };
        let old = Reduced {
            size: (4096, 1714),
            ..want
        };
        for (ask, warned, told) in [
            (Event::KeyPressed, Some(want), Some(want)),
            (Event::RetryAsked, Some(want), Some(want)),
            (Event::StartAsked, Some(want), None),
            // Its warning was out of date, or there was none.
            (Event::StartAsked, Some(old), Some(want)),
            (Event::StartAsked, None, Some(want)),
        ] {
            let mut recording = Recording::default();
            if let Some(warned) = warned {
                recording.panel.warns(warned);
            }
            on(&mut recording, Event::Encoders(table()), at);
            // The screen opens first: the start comes back by another event.
            on_found(&mut recording, ask, Some(&found), &settings, &Facts::default());
            let ready = Event::HeldScreen(ScreenChange::Ready);
            on_found(&mut recording, ready, Some(&found), &settings, &held);
            let outs = on(&mut recording, Event::Measured(measures(&[])), at);
            assert_eq!(told_reduced(&outs), None, "not recording yet");
            let outs = on(&mut recording, recorder(RecordEvent::Started), at);
            assert_eq!(told_reduced(&outs), told);
            assert_eq!(
                told_reduced(&on(&mut recording, recorder(RecordEvent::Size(1)), at)),
                None
            );
        }
    }

    #[test]
    fn a_capture_held_at_about_60_is_told_once_it_records() {
        use crate::features::screen_source::logic::{Stage, Target};
        let at = Instant::now();
        let told = |outs: &Outs| {
            outs.iter()
                .any(|out| matches!(out, Out::Tell(Note::ShowNotice(EventNotice::RecordingCapped))))
        };
        let fast = screen("Fast", 0, 0);
        let settings = screen_settings(&fast);
        let found = Found {
            screens: vec![fast.clone()],
            ..Found::default()
        };
        let window = Target::Screen(crate::services::screens::Source::Window {
            handle: 7,
            title_bar: false,
        });
        // The window's warning was seen in the panel; a screen's could not be.
        for (ask, a_window, warned, fps, want) in [
            (Event::StartAsked, false, true, 144, true),
            (Event::KeyPressed, false, true, 144, true),
            (Event::KeyPressed, false, true, 60, false),
            (Event::StartAsked, true, true, 144, false),
            (Event::StartAsked, true, false, 144, true),
            (Event::KeyPressed, true, true, 144, true),
        ] {
            let case = format!("{ask:?} window {a_window} warned {warned} {fps}");
            let mut held = screen_held(&fast, Stage::Ready);
            let mut recording = Recording::default();
            let listed = Listed {
                capped: warned,
                ..Listed::default()
            };
            on(&mut recording, Event::Screens(Some(listed)), at);
            on(&mut recording, Event::Encoders(table()), at);
            on_found(&mut recording, ask, Some(&found), &settings, &Facts::default());
            let ready = Event::HeldScreen(ScreenChange::Ready);
            on_found(&mut recording, ready, Some(&found), &settings, &held);
            on(&mut recording, Event::Measured(measures(&[])), at);
            let hold = held.screen_source.recording.as_mut().unwrap();
            hold.fps = fps;
            if a_window {
                hold.target = window.clone();
            }
            let started = recorder(RecordEvent::Started);
            assert!(
                !told(&on_found(&mut recording, started, None, &settings, &held)),
                "{case}"
            );
            // The capture turns to its other way.
            held.screen_source.recording.as_mut().unwrap().capped = true;
            let reopened = || Event::HeldScreen(ScreenChange::Reopened);
            let outs = on_found(&mut recording, reopened(), None, &settings, &held);
            assert_eq!(told(&outs), want, "{case}");
            let outs = on_found(&mut recording, reopened(), None, &settings, &held);
            assert!(!told(&outs), "once: {case}");
        }
    }

    #[test]
    fn an_overloaded_encoder_is_told_and_the_recording_goes_on() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let outs = on(&mut recording, recorder(RecordEvent::Overloaded), at + secs(12));
        let notice =
            |out: &Out<Command, Edit>| matches!(out, Out::Tell(Note::ShowNotice(EventNotice::RecordingOverloaded)));
        assert_eq!(outs.iter().filter(|out| notice(out)).count(), 1);
        assert!(recording.machine().is_recording());
    }

    /// NVENC, AMD's and the software H.264.
    fn three_h264() -> Vec<Encoder> {
        vec![
            entry(Codec::H264, "nvh264enc", Vendor::Nvidia),
            entry(Codec::H264, "amfh264enc", Vendor::Amd),
            entry(Codec::H264, "x264enc", Vendor::Software),
        ]
    }

    #[test]
    fn try_again_skips_a_passing_failure_once_and_start_begins_with_the_first() {
        let mut recording = Recording::default();
        on(&mut recording, Event::Encoders(three_h264()), Instant::now());
        let mut run = |ask, failure| built_then_failed(&mut recording, ask, failure);
        assert_eq!(run(Event::StartAsked, Failure::Passing), "nvh264enc");
        assert_eq!(run(Event::RetryAsked, Failure::Passing), "amfh264enc");
        // At most one is skipped: the last that failed.
        assert_eq!(run(Event::RetryAsked, Failure::Passing), "nvh264enc");
        // Start and the key begin with the first one again.
        assert_eq!(run(Event::StartAsked, Failure::Passing), "nvh264enc");
        assert_eq!(run(Event::KeyPressed, Failure::Passing), "nvh264enc");
        // A failure that repeats leaves it out of every start.
        assert_eq!(run(Event::StartAsked, Failure::Repeats), "nvh264enc");
        assert_eq!(run(Event::StartAsked, Failure::Repeats), "amfh264enc");
        // The only one left is tried again: there is no next.
        assert_eq!(run(Event::StartAsked, Failure::Passing), "x264enc");
        assert_eq!(run(Event::RetryAsked, Failure::Passing), "x264enc");
    }

    #[test]
    fn the_live_s_next_encoder_is_published() {
        let mut recording = Recording::default();
        let next = |recording: &Recording| {
            let mut facts = Facts::default();
            recording.publish(&mut facts);
            facts.recording.live_next.map(|e| e.element)
        };
        assert_eq!(next(&recording), None);
        on(&mut recording, Event::Encoders(three_h264()), Instant::now());
        assert_eq!(next(&recording), Some("amfh264enc".into()));
        on(
            &mut recording,
            Event::EncoderFailed("amfh264enc".into()),
            Instant::now(),
        );
        assert_eq!(next(&recording), Some("x264enc".into()));
        on(&mut recording, Event::EncoderFailed("nvh264enc".into()), Instant::now());
        assert_eq!(next(&recording), None);
    }

    #[test]
    fn the_bubble_s_display_is_saved_and_shown_at_once() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let outs = on(&mut recording, Event::Display(RecordingDisplay::Size), at + secs(2));
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Save(Edit::Display(RecordingDisplay::Size)),
                Out::Do(Command::Show(Shown { bubble, .. }))
            ] if bubble == "0 MB"
        ));
        let mut settings = settings::Settings::default();
        Edit::Display(RecordingDisplay::Rec).apply(&mut settings);
        assert_eq!(settings.overlay.recording, RecordingDisplay::Rec);
    }

    #[test]
    fn exiting_lets_the_sources_go_then_drops_the_recorder_and_the_copies() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        assert_eq!(said(&on(&mut recording, Event::Exiting, at)), ["releasing"]);
        assert_eq!(said(&on(&mut recording, Event::Released, at)), ["exit"]);
        // While it stops, the source still held goes before the exit.
        let mut recording = feature_recording(at);
        on(&mut recording, Event::Stop(StopFrom::Button), at);
        assert!(on(&mut recording, Event::Exiting, at).is_empty());
        assert_eq!(
            said(&on(&mut recording, Event::Released, at)),
            ["eos", "show", "releasing"]
        );
        assert_eq!(said(&on(&mut recording, Event::Released, at)), ["exit"]);
        // Idle too.
        let mut recording = Recording::default();
        assert_eq!(said(&on(&mut recording, Event::Exiting, at)), ["releasing"]);
        assert_eq!(said(&on(&mut recording, Event::Released, at)), ["exit"]);
    }

    #[test]
    fn the_record_line_is_asked_at_its_wake_with_the_tap_s_drops() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let settings = settings::Settings::default();
        let facts = Facts::default();
        let asks = |recording: &mut Recording, event: Event, now: Instant, tapdrop: Option<u64>| {
            let ctx = Ctx {
                now,
                wall: std::time::SystemTime::UNIX_EPOCH,
                settings: &settings,
                facts: &facts,
                os: crate::core::Os::Windows,
            };
            recording
                .handle(
                    Input {
                        event,
                        found: None,
                        tapdrop,
                    },
                    &ctx,
                )
                .into_iter()
                .filter_map(|out| match out {
                    Out::Do(Command::Stats(ask)) => Some(ask),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // The executor's answer sets the wake; the tick then asks, with the tap's drops.
        let due = at + secs(5);
        assert!(asks(&mut recording, Event::StatsDue(Some(due)), at, None).is_empty());
        assert!(recording.next_wake().is_some_and(|wake| wake <= due));
        let asked = asks(&mut recording, Event::Tick, due, Some(3));
        assert_eq!(
            asked,
            [StatsAsk {
                now: due,
                elapsed: Some(secs(5)),
                tapdrop: 3
            }]
        );
        // No `--stats`: no more asks.
        assert!(asks(&mut recording, Event::StatsDue(None), due, None).is_empty());
        assert!(asks(&mut recording, Event::Tick, due + secs(5), Some(3)).is_empty());
    }

    #[test]
    fn the_wake_is_the_footer_s_next_second_or_a_limit_and_the_phase_is_published() {
        let at = Instant::now();
        let mut recording = Recording::default();
        assert_eq!(recording.next_wake(), None);
        begin(&mut recording, Some(VIDEO));
        on(&mut recording, Event::Measured(measures(&[])), at);
        assert_eq!(recording.next_wake(), Some(at + START_LIMIT));
        let mut facts = Facts::default();
        recording.publish(&mut facts);
        assert_eq!(facts.recording.phase, Phase::Starting);
        on(&mut recording, recorder(RecordEvent::Started), at);
        assert_eq!(recording.next_wake(), Some(at + secs(1)));
        on(&mut recording, Event::Tick, at + Duration::from_millis(1200));
        assert_eq!(recording.next_wake(), Some(at + secs(2)));
        recording.publish(&mut facts);
        assert!(facts.recording.is_recording() && !facts.recording.is_idle());
        assert_eq!(
            recording.machine.status(at + secs(4)),
            Some(Status {
                elapsed: secs(4),
                size: 0
            })
        );
        // Quitting while recording: the quit's limit, then the app may exit.
        on(&mut recording, Event::Quit, at + secs(5));
        assert_eq!(recording.next_wake(), Some(at + secs(5) + QUIT_LIMIT));
        assert!(!recording.quit_ready());
        on(&mut recording, Event::Released, at + secs(5));
        recording.publish(&mut facts);
        assert_eq!(recording.machine.status(at + secs(9)).map(|s| s.elapsed), Some(secs(5)));
        on(&mut recording, Event::Tick, at + secs(5) + QUIT_LIMIT);
        on(&mut recording, Event::Released, at + secs(5) + QUIT_LIMIT);
        assert!(recording.quit_ready());
        recording.publish(&mut facts);
        assert!(facts.recording.is_idle());
    }

    // The Record panel (code structure T036, second commit).

    /// Hands `event` to the feature with `settings`, applying what it saves, as the router does.
    fn on_panel(recording: &mut Recording, event: Event, settings: &mut settings::Settings) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        let outs = quiet(recording.handle(
            Input {
                event,
                found: None,
                tapdrop: None,
            },
            &ctx,
        ));
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(settings);
            }
        }
        outs
    }

    #[test]
    fn the_app_watcher_runs_while_a_panel_shows_and_its_playing_apps_are_remembered() {
        use platform::apps::{App, AppState};
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        let playing = || {
            vec![App {
                key: "game".into(),
                name: "Game".into(),
                icon: None,
                state: AppState::Playing,
            }]
        };
        // No list while no panel shows.
        assert!(on_panel(&mut recording, Event::Apps(playing()), &mut settings).is_empty());
        let viewed = |record, stream| Event::PanelsViewed { record, stream };
        assert!(matches!(
            on_panel(&mut recording, viewed(false, true), &mut settings).as_slice(),
            [Out::Do(Command::CloseSheet), Out::Do(Command::WatchApps)]
        ));
        assert!(on_panel(&mut recording, viewed(true, false), &mut settings).is_empty());
        // A playing app is remembered once; the rows follow each list.
        let outs = on_panel(&mut recording, Event::Apps(playing()), &mut settings);
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Save(Edit::Recording(_)),
                Out::Do(Command::SeenApps(_)),
                Out::Tell(Note::AppsChanged)
            ]
        ));
        assert_eq!(settings.recording.apps.len(), 1);
        let outs = on_panel(&mut recording, Event::Apps(playing()), &mut settings);
        assert!(matches!(
            outs.as_slice(),
            [Out::Do(Command::SeenApps(_)), Out::Tell(Note::AppsChanged)]
        ));
        // Both panels closed: the watcher stops and the lists show again.
        assert!(matches!(
            on_panel(&mut recording, viewed(false, false), &mut settings).as_slice(),
            [
                Out::Do(Command::CloseSheet),
                Out::Do(Command::StopApps),
                Out::Tell(Note::AppsChanged)
            ]
        ));
        assert!(on_panel(&mut recording, Event::Apps(playing()), &mut settings).is_empty());
    }

    #[test]
    fn a_notice_s_source_opens_the_panel_on_source_and_escape_closes_the_sheet() {
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        settings.recording.category = settings::RecordCategory::Audio;
        let outs = on_panel(&mut recording, Event::SourceAsked, &mut settings);
        assert_eq!(settings.recording.category, settings::RecordCategory::Source);
        assert!(matches!(outs.last(), Some(Out::Do(Command::ShowSource))));
        assert!(matches!(
            on_panel(&mut recording, Event::CloseSheet, &mut settings).as_slice(),
            [Out::Do(Command::CloseSheet)]
        ));
    }

    fn listed_audio(outs: &Outs) -> Option<&settings::Recording> {
        outs.iter().find_map(|out| match out {
            Out::Do(Command::ListAudio(r)) => Some(&**r),
            _ => None,
        })
    }

    fn app_choice(key: &str, name: &str) -> AppChoice {
        AppChoice {
            key: key.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_panel_shows_each_part_when_it_changed_and_again_after_a_reset() {
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        let outs = on_panel(&mut recording, Event::Show(Part::Devices), &mut settings);
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Do(Command::ShowDevices(rows)),
                Out::Do(Command::ListScreens {
                    windows: false,
                    portal: false
                })
            ] if rows.is_empty()
        ));
        // Unchanged: only Quality is listed again.
        let outs = on_panel(&mut recording, Event::Show(Part::Devices), &mut settings);
        assert_eq!(said(&outs), ["list-screens"]);
        assert!(listed_audio(&on_panel(&mut recording, Event::Show(Part::Audio), &mut settings)).is_some());
        assert_eq!(
            said(&on_panel(&mut recording, Event::Show(Part::Quality), &mut settings)),
            ["list-screens"]
        );
        // Quality while it does not show: nothing; while it shows, its rows when they changed.
        assert!(on_panel(&mut recording, Event::Screens(None), &mut settings).is_empty());
        let listed = || Event::Screens(Some(Listed::default()));
        let outs = on_panel(&mut recording, listed(), &mut settings);
        assert!(
            matches!(outs.as_slice(), [Out::Do(Command::ShowQuality(rows))] if rows.source == crate::panels::quality::QualitySource::None)
        );
        assert!(on_panel(&mut recording, listed(), &mut settings).is_empty());
        // The Audio list's rows when they changed, again when an icon changed.
        let known = || Event::KnownApps {
            known: Vec::new(),
            stale: false,
            app_sound: true,
        };
        let outs = on_panel(&mut recording, known(), &mut settings);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowAudio(rows))] if rows.system));
        assert!(on_panel(&mut recording, known(), &mut settings).is_empty());
        let stale = Event::KnownApps {
            known: Vec::new(),
            stale: true,
            app_sound: true,
        };
        assert_eq!(on_panel(&mut recording, stale, &mut settings).len(), 1);
        // System and apps became unavailable: the rows say so, System still on as saved.
        let refused = Event::KnownApps {
            known: Vec::new(),
            stale: false,
            app_sound: false,
        };
        let outs = on_panel(&mut recording, refused, &mut settings);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowAudio(rows))] if !rows.app_sound && rows.system));
        // So does a PipeWire without sound, whatever the system can capture (compatibility FR-026).
        let facts = Facts {
            preview_audio: std::sync::Arc::new(crate::features::preview_audio::logic::Published::without_sound()),
            ..Facts::default()
        };
        recording.panel.forget();
        let outs = recording.panel.known_apps(&[], false, true, &settings, &facts);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowAudio(rows))] if !rows.app_sound));
        // A reset shows every part again even if unchanged.
        assert!(on_panel(&mut recording, Event::MenusReset, &mut settings).is_empty());
        assert_eq!(
            said(&on_panel(&mut recording, Event::Show(Part::Devices), &mut settings)),
            ["panel", "list-screens"]
        );
        assert_eq!(on_panel(&mut recording, listed(), &mut settings).len(), 1);
        assert_eq!(on_panel(&mut recording, known(), &mut settings).len(), 1);
    }

    #[test]
    fn a_window_picked_has_its_own_audio_list_until_another_source_is_chosen() {
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        settings.recording.source = settings::RecordSource::Screen;
        let pick = Pick::Window {
            handle: 7,
            app: "discord".into(),
        };
        let outs = on_panel(
            &mut recording,
            Event::Picked {
                pick: pick.clone(),
                name: Some("Discord".into()),
            },
            &mut settings,
        );
        assert!(
            outs.iter()
                .any(|out| matches!(out, Out::Tell(Note::RecordSourceChosen)))
        );
        assert!(outs.iter().any(|out| matches!(
            out,
            Out::Do(Command::ListScreens {
                windows: true,
                portal: false
            })
        )));
        // The saved choice becomes the device; the list in effect is the window's app alone.
        assert_eq!(settings.recording.source, settings::RecordSource::Device);
        let window_list = listed_audio(&outs).expect("the Audio list shown again");
        assert!(!window_list.system);
        assert_eq!(window_list.sources.len(), 1);
        assert_eq!(window_list.sources[0].name, "Discord");
        let mut facts = Facts::default();
        recording.publish(&mut facts);
        assert_eq!(facts.recording.window, Some(7));
        assert!(facts.recording.window_audio.is_some());
        // An edit goes to the window's list, not to the saved one.
        let outs = on_panel(&mut recording, Event::Audio(AudioUi::System(true)), &mut settings);
        assert!(listed_audio(&outs).is_some_and(|r| r.system && r.sources.len() == 1));
        assert!(settings.recording.sources.is_empty());
        // The same window again keeps its list.
        let outs = on_panel(&mut recording, Event::Picked { pick, name: None }, &mut settings);
        assert!(listed_audio(&outs).is_none());
        // A screen: saved, the window and its list dropped, the saved list shown again.
        let outs = on_panel(
            &mut recording,
            Event::Picked {
                pick: Pick::Screen("DISPLAY2".into()),
                name: None,
            },
            &mut settings,
        );
        assert!(listed_audio(&outs).is_some_and(|r| r.sources.is_empty() && r.system));
        assert_eq!(settings.recording.source, settings::RecordSource::Screen);
        assert_eq!(settings.recording.screen, "DISPLAY2");
        recording.publish(&mut facts);
        assert_eq!(
            (facts.recording.window, facts.recording.window_audio.as_ref()),
            (None, None)
        );
        // The portal's cast: saved as a screen.
        settings.recording.source = settings::RecordSource::Device;
        let cast = Event::Picked {
            pick: Pick::Cast,
            name: None,
        };
        on_panel(&mut recording, cast, &mut settings);
        assert_eq!(settings.recording.source, settings::RecordSource::Screen);
    }

    #[test]
    fn while_recording_the_panel_keeps_its_choices_but_the_volumes() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let mut settings = settings::Settings::default();
        let before = settings.clone();
        let pick = Event::Picked {
            pick: Pick::Screen("DISPLAY2".into()),
            name: None,
        };
        assert!(on_panel(&mut recording, pick, &mut settings).is_empty());
        assert!(on_panel(&mut recording, Event::Device(0), &mut settings).is_empty());
        let outs = on_panel(&mut recording, Event::TitleBar(false), &mut settings);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowTitleBar(on))] if *on == before.recording.title_bar));
        on_panel(&mut recording, Event::Audio(AudioUi::System(false)), &mut settings);
        on_panel(&mut recording, Event::Audio(AudioUi::Remove(0)), &mut settings);
        let resolved = Event::AppResolved {
            app: Some(app_choice("obs", "OBS")),
            exclude: false,
        };
        on_panel(&mut recording, resolved, &mut settings);
        assert_eq!(settings, before);
        // System's volume reaches the recorder (System is its first track) and is saved.
        let outs = on_panel(&mut recording, Event::Audio(AudioUi::SystemVolume(150)), &mut settings);
        assert!(
            outs.iter()
                .any(|out| matches!(out, Out::Do(Command::Volume { track: 0, volume: 100 })))
        );
        assert_eq!(settings.recording.system_volume, 100);
        // A moved row moves in the shown list (the callback only tells it), and stays saved as was.
        let outs = on_panel(&mut recording, Event::Audio(AudioUi::Move(0, 1)), &mut settings);
        assert!(matches!(outs[0], Out::Do(Command::MoveShown { from: 0, to: 1 })));
        assert!(!outs.iter().any(|out| matches!(out, Out::Save(_))));
    }

    #[test]
    fn typed_and_picked_apps_are_named_by_the_executor_then_added_or_excluded() {
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        let outs = on_panel(
            &mut recording,
            Event::Audio(AudioUi::TypedApp("obs".into())),
            &mut settings,
        );
        assert!(
            outs.iter().any(
                |out| matches!(out, Out::Do(Command::ResolveApp { text, target: AppTarget::Add }) if text == "obs")
            )
        );
        let outs = on_panel(
            &mut recording,
            Event::Audio(AudioUi::ExcludedApp("discord".into())),
            &mut settings,
        );
        assert!(outs.iter().any(
            |out| matches!(out, Out::Do(Command::ResolveApp { text, target: AppTarget::Exclude }) if text == "discord")
        ));
        assert!(
            on_panel(&mut recording, Event::Audio(AudioUi::Browse), &mut settings)
                .iter()
                .any(|out| matches!(out, Out::Do(Command::Browse)))
        );
        let picked = Event::Audio(AudioUi::Picked(platform::PathAnswer::Path("C:/Apps/obs64.exe".into())));
        let outs = on_panel(&mut recording, picked, &mut settings);
        assert!(matches!(outs[0], Out::Do(Command::DialogClosed)));
        assert!(matches!(
            &outs[1],
            Out::Do(Command::ResolveApp {
                target: AppTarget::Sheet,
                ..
            })
        ));
        // No dialog on this desktop: said; a cancel is not.
        for (answer, missing) in [
            (platform::PathAnswer::NoPicker, true),
            (platform::PathAnswer::Cancelled, false),
        ] {
            let outs = on_panel(&mut recording, Event::Audio(AudioUi::Picked(answer)), &mut settings);
            assert!(matches!(outs[0], Out::Do(Command::DialogClosed)));
            let said = outs
                .iter()
                .any(|out| matches!(out, Out::Do(Command::ShowPickerMissing)));
            assert_eq!(said, missing);
        }
        let resolved = Event::AppResolved {
            app: Some(app_choice("obs", "OBS")),
            exclude: false,
        };
        on_panel(&mut recording, resolved, &mut settings);
        assert!(settings.recording.sources.iter().any(|s| s.id == "obs"));
        let excluded = Event::AppResolved {
            app: Some(app_choice("discord", "Discord")),
            exclude: true,
        };
        on_panel(&mut recording, excluded, &mut settings);
        assert!(settings.recording.exclude.contains(&"discord".to_string()));
        // Not an executable: nothing changes, the list shows again.
        let before = settings.clone();
        let none = Event::AppResolved {
            app: None,
            exclude: false,
        };
        assert!(listed_audio(&on_panel(&mut recording, none, &mut settings)).is_some());
        assert_eq!(settings, before);
    }

    #[test]
    fn quality_choices_title_bar_and_category_are_saved() {
        let mut recording = Recording::default();
        let mut settings = settings::Settings::default();
        // Without rows shown, a choice does nothing.
        assert!(on_panel(&mut recording, Event::Quality(QualityUi::Auto(false)), &mut settings).is_empty());
        on_panel(&mut recording, Event::Screens(Some(Listed::default())), &mut settings);
        let outs = on_panel(&mut recording, Event::Quality(QualityUi::Auto(false)), &mut settings);
        assert!(settings.recording.bitrate.is_some());
        // Quality and the Devices tab show again.
        assert_eq!(said(&outs), ["save", "list-screens", "panel", "list-screens"]);
        let outs = on_panel(&mut recording, Event::TitleBar(false), &mut settings);
        assert!(!settings.recording.title_bar);
        assert!(matches!(outs.last(), Some(Out::Do(Command::ShowTitleBar(false)))));
        let outs = on_panel(
            &mut recording,
            Event::Category(settings::RecordCategory::Quality),
            &mut settings,
        );
        assert_eq!(settings.recording.category, settings::RecordCategory::Quality);
        assert_eq!(said(&outs), ["save", "list-screens"]);
        // A device row not shown: nothing.
        assert!(on_panel(&mut recording, Event::Device(3), &mut settings).is_empty());
    }

    #[test]
    fn the_device_edits_touch_the_device_s_record_choices() {
        let mut settings = settings::Settings::default();
        Edit::RecordMode {
            id: "v4l2:1".into(),
            name: "Cam".into(),
            mode: "1280x720@60".into(),
        }
        .apply(&mut settings);
        Edit::RecordRange {
            id: "v4l2:1".into(),
            name: "Cam".into(),
            range: settings::ColorRange::Full,
        }
        .apply(&mut settings);
        let device = settings.device("v4l2:1").expect("the device's choices");
        assert_eq!(device.record_mode, "1280x720@60");
        assert_eq!(device.record_range, settings::ColorRange::Full);
    }

    // The source's choice (code structure T038, 3b).

    /// Hands `event` with `found` to the feature, with `settings` and `facts`.
    fn on_found(
        recording: &mut Recording,
        event: Event,
        found: Option<&Found>,
        settings: &settings::Settings,
        facts: &Facts,
    ) -> Outs {
        let ctx = Ctx {
            now: Instant::now(),
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings,
            facts,
            os: crate::core::Os::Windows,
        };
        let found = found.cloned().map(Box::new);
        quiet(recording.handle(
            Input {
                event,
                found,
                tapdrop: None,
            },
            &ctx,
        ))
    }

    /// The settings that record `screen`.
    fn screen_settings(screen: &platform::capture::Screen) -> settings::Settings {
        let mut settings = settings::Settings::default();
        settings.recording.source = settings::RecordSource::Screen;
        settings.recording.screen.clone_from(&screen.path);
        settings
    }

    /// `screen` held for the recording, at `stage`.
    fn screen_held(screen: &platform::capture::Screen, stage: crate::features::screen_source::logic::Stage) -> Facts {
        use crate::features::screen_source::logic::{Hold, Target};
        let target = Target::Screen(crate::services::screens::Source::Monitor {
            path: screen.path.clone(),
            handle: screen.handle,
        });
        let mut hold = Hold::new(
            target,
            ShownName::Screen,
            (1920, 1080, 60),
            InputMemory::D3d12,
            (None, None),
        );
        hold.stage = stage;
        let mut facts = Facts::default();
        facts.screen_source.recording = Some(hold);
        facts
    }

    /// The device `id` held for the recording.
    fn device_held(id: &str) -> Facts {
        let mut facts = Facts::default();
        facts.device_source.recording = Some(crate::features::device_source::logic::Hold {
            id: id.into(),
            waiting: None,
            missing: false,
            native: crate::features::live::logic::Native { height: 1080, fps: 60 },
        });
        facts
    }

    #[test]
    fn a_screen_is_captured_on_the_card_of_the_encoder_that_will_record_it() {
        use record::encoders::Card;
        let screen = screen("27G2G4", 0, 0);
        let mut settings = screen_settings(&screen);
        let found = Found {
            screens: vec![screen],
            ..Found::default()
        };
        let on_card = |codec, element, vendor, card| Encoder {
            card: Some(card),
            ..entry(codec, element, vendor)
        };
        let table = vec![
            on_card(Codec::H264, "nvh264enc", Vendor::Nvidia, Card::Luid(1)),
            on_card(Codec::H264, "amfh264enc", Vendor::Amd, Card::Luid(2)),
            on_card(Codec::Hevc, "amfh265enc", Vendor::Amd, Card::Luid(2)),
            // Linux: no card for the capture.
            on_card(
                Codec::Av1,
                "vaav1enc",
                Vendor::Amd,
                Card::Node("/dev/dri/renderD128".into()),
            ),
        ];
        let mut asked = |codec, validated, skip: Option<&str>| {
            settings.recording.codec = codec;
            let mut recording = Recording::default();
            recording.encoders.validated = validated;
            recording.skip_once = skip.map(str::to_owned);
            let ask = if skip.is_some() {
                Event::RetryAsked
            } else {
                Event::StartAsked
            };
            let outs = on_found(&mut recording, ask, Some(&found), &settings, &Facts::default());
            match outs.as_slice() {
                [Out::Tell(Note::HoldScreen(Consumer::Recording, hold))] => hold.card,
                _ => panic!("{outs:?}"),
            }
        };
        let ready = || Some(Some(table.clone()));
        assert_eq!(asked(RecordCodec::H264, ready(), None), Some(1));
        assert_eq!(asked(RecordCodec::Hevc, ready(), None), Some(2));
        assert_eq!(asked(RecordCodec::Av1, ready(), None), None);
        // Try again skips the encoder that failed.
        assert_eq!(asked(RecordCodec::H264, ready(), Some("nvh264enc")), Some(2));
        // Still probed: in software, on the default card.
        assert_eq!(asked(RecordCodec::H264, None, None), None);
    }

    #[test]
    fn start_holds_the_chosen_screen_and_goes_on_once_it_is_ready() {
        use crate::features::screen_source::logic::Stage;
        let screen = screen("27G2G4", 0, 0);
        let settings = screen_settings(&screen);
        let found = Found {
            screens: vec![screen.clone()],
            ..Found::default()
        };
        let mut recording = Recording::default();
        assert_eq!(recording.wants_found(&Event::StartAsked), Some(false));
        assert_eq!(recording.wants_found(&Event::Tick), None);
        // Another kind held before is let go first.
        let outs = on_found(
            &mut recording,
            Event::StartAsked,
            Some(&found),
            &settings,
            &device_held("v4l2:1"),
        );
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Tell(Note::ReleaseDevice(Consumer::Recording)),
                Out::Tell(Note::HoldScreen(Consumer::Recording, hold))
            ] if hold.target.key().is_some() && hold.name == ShownName::Given("27G2G4".into())
        ));
        // While it opens, Start waits and the hotkey cancels it.
        let opening = screen_held(&screen, Stage::Opening(Instant::now()));
        assert!(on_found(&mut recording, Event::StartAsked, Some(&found), &settings, &opening).is_empty());
        assert!(matches!(
            on_found(&mut recording, Event::KeyPressed, Some(&found), &settings, &opening).as_slice(),
            [Out::Tell(Note::ReleaseSources(Consumer::Recording))]
        ));
        // Ready: Start goes on with its video.
        let ready = screen_held(&screen, Stage::Ready);
        let change = Event::HeldScreen(ScreenChange::Ready);
        assert_eq!(recording.wants_found(&change), Some(false));
        let outs = on_found(&mut recording, change, Some(&found), &settings, &ready);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::Measure { .. })]));
        // No hold: a change of nobody's source does nothing.
        let outs = on_found(
            &mut recording,
            Event::HeldScreen(ScreenChange::Closed),
            None,
            &settings,
            &Facts::default(),
        );
        assert!(outs.is_empty());
    }

    #[test]
    fn a_held_screen_that_closes_or_stops_is_let_go_while_idle_and_shown_in_the_view() {
        use crate::features::screen_source::logic::Stage;
        let screen = screen("27G2G4", 0, 0);
        let settings = screen_settings(&screen);
        let held = screen_held(&screen, Stage::Ready);
        let mut recording = Recording::default();
        for change in [ScreenChange::Closed, ScreenChange::Stopped, ScreenChange::Cancelled] {
            assert!(matches!(
                on_found(&mut recording, Event::HeldScreen(change), None, &settings, &held).as_slice(),
                [Out::Tell(Note::ReleaseScreen {
                    consumer: Consumer::Recording,
                    hand_back: true
                })]
            ));
        }
        for change in [
            ScreenChange::Minimized(true),
            ScreenChange::Reopened,
            ScreenChange::Back,
        ] {
            assert!(matches!(
                on_found(&mut recording, Event::HeldScreen(change), None, &settings, &held).as_slice(),
                [Out::Tell(Note::SourceChanged(Consumer::Recording))]
            ));
        }
        // It cannot be had: let go, then "No source to record" once the sources are let go.
        let outs = on_found(
            &mut recording,
            Event::HeldScreen(ScreenChange::Failed),
            None,
            &settings,
            &held,
        );
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Tell(Note::ReleaseScreen { .. }),
                Out::Tell(Note::RecordingReleasing)
            ]
        ));
    }

    #[test]
    fn a_held_device_starts_when_it_plays_is_refused_when_it_fails_and_gives_its_range() {
        use crate::features::device_source::logic::Playing;
        let settings = settings::Settings::default();
        let held = device_held("v4l2:1");
        let mut recording = Recording::default();
        let playing = Playing {
            mode: capture::Mode {
                width: 1920,
                height: 1080,
                fps: (60, 1),
                format: capture::mode::Format::Nv12,
                manual_only: false,
            },
            format: capture::PixelFormat::Nv12,
            matrix: capture::Matrix::Bt709,
            range: capture::Range::Limited,
        };
        let plays = Event::HeldDevice(DeviceChange::Plays(Box::new(playing)));
        assert_eq!(recording.wants_found(&plays), None);
        assert!(matches!(
            on_found(&mut recording, plays, None, &settings, &held).as_slice(),
            [Out::Do(Command::Measure { .. })]
        ));
        let mut recording = Recording::default();
        assert!(matches!(
            on_found(
                &mut recording,
                Event::HeldDevice(DeviceChange::Failed),
                None,
                &settings,
                &held
            )
            .as_slice(),
            [
                Out::Tell(Note::ReleaseDevice(Consumer::Recording)),
                Out::Tell(Note::RecordingReleasing)
            ]
        ));
        let range = Event::HeldDevice(DeviceChange::Color(capture::Matrix::Bt601, capture::Range::Full));
        assert!(matches!(
            on_found(&mut recording, range, None, &settings, &held).as_slice(),
            [Out::Do(Command::InputColor { id, matrix: capture::Matrix::Bt601, range: capture::Range::Full })] if id == "v4l2:1"
        ));
        assert!(matches!(
            on_found(
                &mut recording,
                Event::HeldDevice(DeviceChange::Missing(Instant::now())),
                None,
                &settings,
                &held
            )
            .last(),
            Some(Out::Tell(Note::SourceChanged(Consumer::Recording)))
        ));
    }

    #[test]
    fn the_hotkey_stops_a_recording_and_a_gone_window_lets_the_sources_go() {
        let at = Instant::now();
        let mut recording = feature_recording(at);
        let settings = settings::Settings::default();
        let outs = on_found(
            &mut recording,
            Event::KeyPressed,
            Some(&Found::default()),
            &settings,
            &Facts::default(),
        );
        assert_eq!(said(&outs), ["sound-stop", "stopping"]);
        // The window picked in this run is gone: nothing to record, the sources let go.
        let mut recording = Recording::default();
        recording.panel.window = Some(7);
        assert_eq!(recording.wants_found(&Event::StartAsked), Some(true));
        let outs = on_found(
            &mut recording,
            Event::StartAsked,
            Some(&Found::default()),
            &settings,
            &Facts::default(),
        );
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Tell(Note::ReleaseSources(Consumer::Recording)),
                Out::Do(Command::Measure { .. })
            ]
        ));
    }
}
