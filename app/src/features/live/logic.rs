//! The live (spec 20261210-141616-direct-link; code structure T038): the live's state machine
//! (data-model.md "Live", research R16) and the feature around it: the port and the password the
//! server has, the parts still stopping, the sources the running mix holds, the sleep check, what
//! the footer and the bubble show, and the order of what the machine asks. Pure: what the server,
//! the pipeline, the router and the user reported go in, commands for the executor and notes for
//! the others come out. No socket, no GStreamer call, no settings write but through [`Edit`].
//!
//! Go live (FR-019): the server is bound first ([`Step::StartServer`], answered by
//! [`Event::Bound`]); a refused bind ends the start with no sound. Then the sources, the pipeline
//! and the router openings start together, and the live begins at the server's first key chunk
//! ([`Event::Serving`]), whatever the router does. A live that ends goes through `Ending`: the
//! server stops, the openings are removed, the pipeline and the sources released, and
//! [`Event::Ended`] follows once every part has stopped.
//!
//! Apply (FR-006) restarts a live with the saved choices: the server restarts and the old pipeline
//! goes at once, the changed sources are swapped ([`Step::SwapSources`], answered by
//! [`Event::SourcesReady`]), then the new pipeline is built and its first key chunk resumes the
//! live. The machine keeps the [`Choices`] its pipeline was built with; [`Machine::pending`] compares
//! the saved ones with them.
//!
//! The Live key is [`Event::GoLive`] from [`GoFrom::Hotkey`] in every state (FR-032): it starts a
//! live, cancels a start, or stops a live.
//!
//! Go live chooses the source ([`crate::panels::source`], with what the system and the hubs show
//! read as the event is handled, [`Input`]) and asks the source features to hold it, as the
//! recording does; a source that opens comes back as [`Event::HeldDevice`] or
//! [`Event::HeldScreen`] (the sources' features feed the pipeline, an Apply stops their feeding
//! through the routing table). The pipeline just built is told as [`Note::PipelineBuilt`], an
//! Apply's source is asked as [`Note::LiveSwap`] and chosen again ([`Event::Swap`]), and what
//! must follow the sources' release (the pipeline dropped) waits for [`Event::Released`] after
//! [`Note::LiveReleasing`], in the machine's order.
//!
//! The Stream panel's decisions are in [`panel`]: its rows, the window picked in this run and its
//! Audio list, every choice saved at once.

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use ::live::server::{self as server, BindError, Look, ServerEvent};
use audio::sound::Sound;
use record::encoders::{Encoder, Failure};
use record::pipeline::{LIVE_AUDIO_KBPS, OnBytes, Output, Plan, RecordError, RecordEvent, Track, Tracks};

use super::router;
use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::device_source::logic::Change as DeviceChange;
use crate::features::inputs::logic::Tapped;
use crate::features::notices::EventNotice;
use crate::features::recording::logic::{AppTarget, VideoChoice, video_choice};
use crate::features::screen_source::logic::Change as ScreenChange;
use crate::features::source_tabs::logic::Pick;
use crate::panels::DeviceRow;
use crate::panels::audio::{AppChoice, AudioRows, AudioUi, KnownApp, WindowAudio};
use crate::panels::quality::{QualityRows, QualityUi, Reduced};
use crate::panels::running::{StatsAsk, StatsWake};
use crate::panels::source::{self, Found, NoToken, Prepared, Session};
use crate::services::screens::Consumer;

pub mod panel;

pub use panel::{Listed, Part};

/// A start without the first key chunk served fails at [`START_LIMIT`] with **Try again**
/// (FR-033); a pipeline built by an Apply that serves none by then ends the live.
pub use crate::features::recording::logic::START_LIMIT;
use crate::features::recording::logic::{Recorded, STATUS_EVERY, SourceVideo};

/// Tray **Quit** or the window closed while live: the app quits when the live has ended, or at
/// this limit (FR-020). Shorter than [`crate::features::recording::logic::QUIT_LIMIT`] on purpose: a file must be
/// finished, a live only ended.
pub const QUIT_LIMIT: Duration = Duration::from_secs(3);
/// After an Apply the viewers reconnect: no viewer sound until this long after the live resumes
/// (FR-025a).
pub const QUIET_AFTER_APPLY: Duration = Duration::from_secs(10);
/// A sleep of the PC longer than this ends the live (spec edge case).
const SLEEP_LIMIT: Duration = Duration::from_secs(5);

/// Where Go live was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GoFrom {
    #[default]
    Panel,
    Popover,
    /// The Live key: also cancels a start and stops a live (FR-032).
    Hotkey,
}

/// Who asked to stop (the key stops through [`Event::GoLive`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopFrom {
    Button,
    Popover,
    /// The tray's **Stop live**; until the live runs its **Live** opens the panel (FR-037).
    Tray,
}

/// Why Go live did not start a live (FR-033), each with its notice's button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// "Port <n> unavailable." with **Settings** (Streaming, the Port row lit).
    PortInUse,
    /// As [`Refusal::PortInUse`]: the system refused the port (Hyper-V's reserved ranges).
    PortRefused,
    /// "No source to stream" with **Choose source** (the Stream panel on Source).
    NoSource,
    /// "The encoder failed to start" with **Try again**.
    EncoderFailed,
    /// "Live not started: <reason>", no button.
    Other(String),
}

impl Refusal {
    /// The notice's button.
    pub fn action(&self) -> Option<Action> {
        match self {
            Self::PortInUse | Self::PortRefused => Some(Action::Settings),
            Self::NoSource => Some(Action::ChooseSource),
            Self::EncoderFailed => Some(Action::TryAgain),
            Self::Other(_) => None,
        }
    }
}

impl From<BindError> for Refusal {
    fn from(error: BindError) -> Self {
        match error {
            BindError::InUse => Self::PortInUse,
            BindError::Refused(_) => Self::PortRefused,
        }
    }
}

/// A refusal notice's button (FR-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The settings on Streaming with the Port row lit.
    Settings,
    /// The Stream panel on Source.
    ChooseSource,
    /// Go live again with the same choices.
    TryAgain,
}

/// Why a live ended by itself: "Live ended" names it (FR-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    WindowClosed,
    SourceError,
    EncoderFailed,
    Sleep,
    SharingStopped,
}

/// What goes into [`Machine::handle`].
#[derive(Debug, Clone)]
pub enum Event {
    /// **Go live**, the popover's Go live, the Live key or a notice's **Try again**; `source` is
    /// whether the chosen source is available.
    GoLive {
        from: GoFrom,
        source: bool,
    },
    /// [`Step::StartServer`]'s answer: the port bound and the server started, or why not.
    Bound(Result<(), Refusal>),
    /// The server's `Serving`: the first key chunk of a run is served.
    Serving,
    /// The server's `Viewers`.
    Viewers(u32),
    Stop(StopFrom),
    /// **Apply** (FR-006): `changed` is whether a category is pending ([`Machine::pending`]), `source`
    /// whether the chosen source is available.
    Apply {
        changed: bool,
        source: bool,
    },
    /// [`Step::SwapSources`]'s answer: the chosen video source gives frames. One that fails to
    /// open is a [`Event::SourceError`].
    SourcesReady,
    /// The streamed window was closed.
    WindowClosed,
    /// The Linux portal's sharing was stopped.
    SharingStopped,
    /// The source failed (a device error), with its message.
    SourceError(String),
    /// The pipeline failed: the encoder stopped working or never started.
    EncoderFailed,
    /// The PC slept more than [`SLEEP_LIMIT`]: handed in before whatever else the sleep brought.
    Sleep,
    /// The streamer finished the end: server stopped, openings removed, pipeline and sources
    /// released.
    Ended,
    /// Every second.
    Tick,
    /// Tray **Quit**, or the window closed to quit.
    Quit,

    // The feature's own events, around the machine's (code structure T038).
    /// **Go live**, the popover's or the Live key (FR-019): the source is chosen now, with the
    /// saved choices, and held; a start or a live under way takes it as is (the key cancels or
    /// stops it).
    GoAsked(GoFrom),
    /// A notice's **Try again** (FR-033): as the panel's Go live, less the encoder whose passing
    /// failure the notice tells (reliability FR-014).
    RetryAsked,
    /// **Apply** (FR-006): the machine's [`Event::Apply`] with what is pending and whether the
    /// chosen source is available.
    ApplyAsked,
    /// An Apply asks for the chosen source ([`Note::LiveSwap`]): opened, then [`Event::Swapped`].
    Swap,
    /// What changed for the held device (the device source's `HeldDeviceChanged`).
    HeldDevice(crate::features::device_source::logic::Change),
    /// What changed for the held screen, window or cast (the screen source's `HeldScreenChanged`).
    HeldScreen(crate::features::screen_source::logic::Change),
    /// Go live with the source chosen and ready (None: the chosen one is not available); while a
    /// live starts or runs, the key's cancel or stop.
    Go {
        from: GoFrom,
        source: Option<Box<Source>>,
    },
    /// The chosen source for an Apply gives frames: the machine's [`Event::SourcesReady`].
    Swapped(Box<Source>),
    /// The live's sources were let go, or their feeding stopped (an Apply), as
    /// [`Note::LiveReleasing`] asked.
    Released,
    /// Whether its held source waits to play or give frames changed ([`Note::SourceWaiting`]):
    /// "Starting…" and the port's lock follow.
    SourceWaiting,
    /// The executor's answer to [`Command::Stats`]: the next `[live]` line is due then.
    StatsDue(Option<Instant>),
    /// A choice was saved ([`Note::LiveChoicesChanged`]) or the footer shown ([`Note::LiveShown`],
    /// each second during a live): the pending changes are shown when they changed (FR-006).
    ShowPending,
    /// An event of the server numbered `serial`.
    Server {
        serial: u64,
        event: ServerEvent,
    },
    /// An event of the live pipeline numbered `serial`.
    Recorder {
        serial: u64,
        event: RecordEvent,
    },
    /// The pipeline was not built.
    BuildFailed(RecordError),
    /// A server finished stopping on its own thread (`thread`), or in place for want of one.
    ServerStopped {
        thread: bool,
    },
    /// The router openings are kept for this live (`true`), or not (UPnP off, no thread).
    RouterStarted(bool),
    /// The PC's addresses, read every 30 s ([`Note::PcAddresses`]): the openings follow them (FR-020).
    PcAddresses(router::Addresses),
    /// What the router keeper or the cleanup said.
    Router(router::Event),
    /// A volume reached the running mix (FR-009).
    VolumeApplied {
        mixed: Mixed,
        volume: u8,
    },
    /// The live bubble's display menu (FR-038).
    Display(settings::LiveDisplay),
    /// The app starts: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016), even with UPnP now off: the app made them.
    Clean,
    /// The app exits: whatever still runs is stopped in place.
    Exiting,
    /// The pages show "Window minimized" over the last frame, or the live again (FR-007): the
    /// window the live streams was minimized or restored, or another source feeds it.
    Minimized(bool),
    /// A **Viewer limit** was picked: a running live takes it at once, 0 unlimited (FR-017).
    ViewerLimit(u32),
    // The Stream panel (direct link FR-003, FR-007 to FR-010; code structure T038).
    /// A part of the panel shown again when it changed (the preview's devices or inputs, the panel
    /// opened, a recording began or ended).
    Show(Part),
    /// Escape over the panel's sheet: the sheet closes, not the panel.
    CloseSheet,
    /// A notice's button for the source (FR-033): the panel opens on Source.
    SourceAsked,
    /// The panel's rows are shown again even if unchanged (a toolbar pick, the language).
    MenusReset,
    /// The panel's category, opened next time (FR-003).
    Category(settings::LiveCategory),
    /// A device picked in the Source category's Devices tab (FR-007), by its row.
    Device(usize),
    /// A change in the Audio category (FR-009).
    Audio(AudioUi),
    /// A choice in the Quality category (FR-010).
    Quality(QualityUi),
    /// The Screens and Windows tabs' Title bar switch (FR-007).
    TitleBar(bool),
    /// A pick in the panel's source tab, with the name the app watcher gives a picked window's app,
    /// read as it is handled.
    Picked {
        pick: Pick,
        name: Option<String>,
    },
    /// What Quality needs, listed by the executor (None: Quality does not show).
    Screens(Option<Listed>),
    /// The known apps of the list in effect; `stale`: an icon changed since the panel last showed.
    KnownApps {
        known: Vec<KnownApp>,
        stale: bool,
        /// Whether this system captures System and apps (`platform::audio::app_sound`).
        app_sound: bool,
    },
    /// A typed or picked executable named (None: not an executable), to exclude or to add.
    AppResolved {
        app: Option<AppChoice>,
        exclude: bool,
    },
}

/// What the machine asks for the live; the feature turns each into commands for its executor and
/// notes for the others ([`Live`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Tell why Go live did not start a live; the window and the panel stay as they are.
    Refuse(Refusal),
    /// `platform::net::listen` on the port, then `Server::start`; answer with [`Event::Bound`].
    StartServer,
    /// Attach the chosen sources (each story's source-attach hook).
    OpenSources,
    /// Build the live `Recorder` on `server.input()`.
    BuildPipeline,
    /// Make the router openings and record each for the crash cleanup; never awaited (FR-019).
    OpenRouter,
    /// Apply: `Server::restart` with the saved password and the look; the pages reconnect.
    RestartServer,
    /// Apply: the old live `Recorder` gets its end of stream and is dropped without waiting.
    DropPipeline,
    /// Apply: release the sources not used any more and open the new ones; answer with
    /// [`Event::SourcesReady`].
    SwapSources,
    /// `Server::stop`: `ended` to the pages (FR-020).
    StopServer,
    /// Delete the router openings and their cleanup records.
    RemoveOpenings,
    /// Drop the live `Recorder` and release the sources.
    Release,
    /// The state changed, a second passed or the viewers changed: show [`Machine::status`]
    /// (footer, dock, tray, taskbar, bubble).
    ShowStatus,
    /// "Live ended" with the reason (FR-033).
    ShowEnded(Reason),
    /// Show the main window with the Stream panel open: the tray's **Live** when idle (FR-037).
    OpenPanel,
    /// Close the Stream panel: the live began (FR-005).
    ClosePanel,
    /// The start sound when the live begins, the stop sound when it ends (FR-035).
    PlaySound(Sound),
    /// Quit the app.
    Quit,
}

/// A live under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// When Live was first reached; Apply does not reset it.
    pub started: Instant,
    pub viewers: u32,
    /// Set when an Apply's run resumes: the count changes silently until then (FR-025a).
    pub quiet_until: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Idle,
    /// Go live was asked at `since`; `bound` once the server listens. Fails at `since` +
    /// [`START_LIMIT`].
    Starting {
        from: GoFrom,
        since: Instant,
        bound: bool,
    },
    Live(Run),
    /// Apply: the server keeps listening, the new run has not served its first key chunk. `built`
    /// is when its pipeline was asked for, the sources ready: the live ends at `built` +
    /// [`START_LIMIT`].
    Applying {
        run: Run,
        built: Option<Instant>,
    },
    /// The streamer is stopping everything; `Ended` follows.
    Ending,
}

/// The footer's and the bubble's values (FR-004, FR-038).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub elapsed: Duration,
    pub viewers: u32,
}

/// The video a live streams, as chosen (FR-006, FR-007).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Streamed {
    /// A device's id, the preview's when the live follows it; None while there is no such device.
    Device(Option<String>),
    /// Windows: a monitor device path, listed or not.
    Screen(String),
    Window {
        handle: u64,
        title_bar: bool,
    },
    /// Linux: the portal's restore token, the only thing that tells one pick from another.
    Portal(String),
}

impl Streamed {
    /// The choice of `live`: the window picked in this run first, then the saved kind (as
    /// `recording::video_choice`, without its fallback: a screen unplugged during the live is
    /// still the same choice). `preview` is the preview's device, `portal` whether a screen is the
    /// portal's.
    pub fn chosen(live: &settings::Live, window: Option<u64>, preview: Option<&str>, portal: bool) -> Self {
        if let Some(handle) = window {
            return Self::Window {
                handle,
                title_bar: live.title_bar,
            };
        }
        match live.source {
            settings::RecordSource::Screen if portal => Self::Portal(live.portal_token.clone()),
            settings::RecordSource::Screen => Self::Screen(live.screen.clone()),
            _ if live.device.is_empty() => Self::Device(preview.map(str::to_owned)),
            _ => Self::Device(Some(live.device.clone())),
        }
    }

    /// Another source than `other`. No device at all (the preview's unplugged) is no new choice.
    fn differs(&self, other: &Self) -> bool {
        !matches!((self, other), (Self::Device(None), Self::Device(_))) && self != other
    }
}

/// A source's own height and rate, what Resolution and FPS start from (FR-010); 0 when not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Native {
    pub height: u32,
    pub fps: u32,
}

/// What a live runs with, or would after Apply (data-model.md "Live", `applied`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    /// The settings in effect (`panel::live_in_effect`: a picked window's Audio list).
    pub live: settings::Live,
    pub streamed: Streamed,
    pub native: Native,
}

/// The choices a live would run with now: the live settings in effect (`window_audio`: the window
/// picked in this run, `window`, has its own Audio list), what it streams (`portal`: the portal is
/// there), and what Resolution and FPS start from: the held screen's, else the held device's
/// (`sessions`: the source hub's).
fn choices_now(
    settings: &settings::Settings,
    window: Option<u64>,
    window_audio: Option<&WindowAudio>,
    facts: &Facts,
    portal: bool,
    sessions: &[Session],
) -> Choices {
    let live = panel::live_in_effect(&settings.live, window_audio);
    let portal = live.source == settings::RecordSource::Screen && portal;
    let preview = facts
        .preview
        .device()
        .or_else(|| facts.preview.resting_device())
        .map(|device| device.id.as_str());
    let native = facts
        .screen_source
        .get(Consumer::Live)
        .map(crate::features::screen_source::logic::Hold::native)
        .or_else(|| source::live_device_native(facts, sessions))
        .unwrap_or(Native { height: 0, fps: 0 });
    Choices {
        streamed: Streamed::chosen(&live, window, preview, portal),
        native,
        live,
    }
}

/// The notes as the feature's outs.
fn told(notes: Vec<Note>) -> Vec<Out<Command, Edit>> {
    notes.into_iter().map(Out::Tell).collect()
}

/// The categories with pending changes: Source, Audio, Quality, Access (the panel's order).
pub type Pending = [bool; 4];

/// The categories of `saved` that differ from the running live's `applied` (FR-006). Only what
/// would change the stream counts:
/// - Source: the video streamed; a choice of another kind kept in the settings does not.
/// - Audio: System, the apps it leaves out while on, and the sources. Not the volumes (they apply
///   at once), nor the order (the live has one mix).
/// - Quality: the output's height, rate or bitrate, both seen from the running source: 1080p and
///   the native size of a 1080p source are the same, and a new source alone lights only Source.
/// - Access: the password; the viewer limit and the link apply at once.
pub fn pending(saved: &Choices, applied: &Choices) -> Pending {
    [
        saved.streamed.differs(&applied.streamed),
        audio(&saved.live) != audio(&applied.live),
        quality(&saved.live, applied.native) != quality(&applied.live, applied.native),
        saved.live.password != applied.live.password,
    ]
}

/// What the Audio list puts in the mix, order left out: System's excluded apps (None when off),
/// and the sources.
fn audio(live: &settings::Live) -> (Option<BTreeSet<String>>, BTreeSet<(&'static str, &str)>) {
    (
        live.system.then(|| live_exclude(live).into_iter().collect()),
        live.sources.iter().map(|s| (s.kind.as_str(), s.id.as_str())).collect(),
    )
}

/// The output of `live` from a source of `native` size and rate: the height and the rate chosen
/// below it (None is the source's own), and the bitrate in kbit/s.
fn quality(live: &settings::Live, native: Native) -> (Option<u32>, Option<u32>, u32) {
    let below = |choice: Option<u32>, native: u32| choice.filter(|&c| native == 0 || c < native);
    let known = |value: u32, fallback: u32| if value == 0 { fallback } else { value };
    let height = below(live.resolution, native.height);
    let fps = below(live.fps, native.fps);
    let kbps = match live.bitrate {
        Some(mbps) => mbps.saturating_mul(1000),
        // Not known yet: counted as 1080p60, as the Quality rows do.
        None => record::bitrate::live_auto_kbps(
            height.unwrap_or(known(native.height, 1080)),
            fps.unwrap_or(known(native.fps, 60)),
        ),
    };
    (height, fps, kbps)
}

/// The live's state machine (data-model.md "Live").
#[derive(Debug, Clone, PartialEq)]
pub struct Machine {
    state: State,
    /// What the pipeline was built with, at Go live and at each Apply, until the live ends.
    applied: Option<Choices>,
    /// Set by [`Event::Quit`] while ending: the app quits at `Ended` or at this time.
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
            applied: None,
            quit_by: None,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Go live can be pressed.
    pub fn is_idle(&self) -> bool {
        matches!(self.state, State::Idle)
    }

    /// Go live is grayed with "Starting…".
    pub fn is_starting(&self) -> bool {
        matches!(self.state, State::Starting { .. })
    }

    /// A live runs (Apply included): the dock's button is red, the footer shows LIVE.
    pub fn is_live(&self) -> bool {
        matches!(self.state, State::Live(_) | State::Applying { .. })
    }

    /// The pipeline is built with `choices` (Go live and each Apply): no category is pending.
    pub fn set_applied(&mut self, choices: Choices) {
        self.applied = Some(choices);
    }

    /// The categories whose `saved` choices wait for Apply; none without a live, nor while an Apply
    /// runs: what changes meanwhile shows once the live is back, when it can be applied.
    pub fn pending(&self, saved: &Choices) -> Pending {
        match &self.applied {
            Some(applied) if matches!(self.state, State::Live(_)) => pending(saved, applied),
            _ => Pending::default(),
        }
    }

    /// Whether the running live streams the screen at `path`, listed or not.
    pub fn streams_screen(&self, path: &str) -> bool {
        self.applied
            .as_ref()
            .is_some_and(|applied| matches!(&applied.streamed, Streamed::Screen(screen) if screen == path))
    }

    /// A volume reached the running mix (FR-009): it is applied. A source not in it waits.
    pub fn volume_applied(&mut self, mixed: &Mixed, volume: u8) {
        let Some(applied) = &mut self.applied else {
            return;
        };
        match mixed {
            Mixed::System => applied.live.system_volume = volume,
            Mixed::Source(kind, id) => {
                let source = applied.live.sources.iter_mut().find(|s| s.kind == *kind && s.id == *id);
                if let Some(source) = source {
                    source.volume = volume;
                }
            }
        }
    }

    /// The elapsed time and the viewers while live.
    pub fn status(&self, now: Instant) -> Option<Status> {
        match &self.state {
            State::Live(run) | State::Applying { run, .. } => Some(Status {
                elapsed: now.saturating_duration_since(run.started),
                viewers: run.viewers,
            }),
            State::Idle | State::Starting { .. } | State::Ending => None,
        }
    }

    /// When the app quits even if the live has not ended.
    pub fn quit_by(&self) -> Option<Instant> {
        self.quit_by
    }

    /// When a start without its first key chunk served fails ([`START_LIMIT`]): the main loop
    /// wakes then to hand in a `Tick`.
    pub fn start_by(&self) -> Option<Instant> {
        match self.state {
            State::Starting { since, .. } => Some(since + START_LIMIT),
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
            // Go live.
            (State::Idle, Event::GoLive { source: false, .. }) => (State::Idle, vec![C::Refuse(Refusal::NoSource)]),
            (State::Idle, Event::GoLive { from, source: true }) => (
                State::Starting {
                    from,
                    since: now,
                    bound: false,
                },
                vec![C::StartServer, C::ShowStatus],
            ),
            (
                State::Starting {
                    from,
                    since,
                    bound: false,
                },
                Event::Bound(Ok(())),
            ) => (
                State::Starting {
                    from,
                    since,
                    bound: true,
                },
                vec![C::BuildPipeline, C::OpenSources, C::OpenRouter],
            ),
            // Nothing else started yet: no sound, nothing to release.
            (State::Starting { bound: false, .. }, Event::Bound(Err(refusal))) => {
                log::warn!("live: not started: {refusal:?}");
                (State::Idle, vec![C::Refuse(refusal), C::ShowStatus])
            }
            (State::Starting { .. }, Event::Serving) => (
                State::Live(Run {
                    started: now,
                    viewers: 0,
                    quiet_until: None,
                }),
                vec![C::PlaySound(Sound::LiveStart), C::ClosePanel, C::ShowStatus],
            ),
            (State::Starting { since, bound, .. }, Event::Tick) if now >= since + START_LIMIT => {
                log::warn!("live: no key chunk served within {START_LIMIT:?}; not started");
                (State::Idle, refused(bound, Some(Refusal::EncoderFailed)))
            }
            (State::Starting { bound, .. }, Event::EncoderFailed) => {
                (State::Idle, refused(bound, Some(Refusal::EncoderFailed)))
            }
            (State::Starting { bound, .. }, Event::WindowClosed) => {
                (State::Idle, refused(bound, Some(Refusal::NoSource)))
            }
            (State::Starting { bound, .. }, Event::SourceError(message)) => {
                (State::Idle, refused(bound, Some(Refusal::Other(message))))
            }
            // The tray still reads Live: it shows the panel, where the start can be cancelled.
            (state @ State::Starting { .. }, Event::Stop(StopFrom::Tray)) => (state, vec![C::OpenPanel]),
            // The user's own acts: cancelled without a notice.
            (
                State::Starting { bound, .. },
                Event::GoLive {
                    from: GoFrom::Hotkey, ..
                }
                | Event::Stop(_)
                | Event::SharingStopped
                | Event::Sleep,
            ) => (State::Idle, refused(bound, None)),

            // Live.
            (State::Idle, Event::Stop(StopFrom::Tray)) => (State::Idle, vec![C::OpenPanel]),
            // Changed and changed back: no restart.
            (state @ State::Live(_), Event::Apply { changed: false, .. }) => (state, vec![]),
            // The chosen window closed, say: the live goes on as it is.
            (state @ State::Live(_), Event::Apply { source: false, .. }) => (state, vec![C::Refuse(Refusal::NoSource)]),
            (State::Live(run), Event::Apply { .. }) => (
                State::Applying { run, built: None },
                vec![C::RestartServer, C::DropPipeline, C::SwapSources, C::ShowStatus],
            ),
            (State::Applying { run, built: None }, Event::SourcesReady) => (
                State::Applying { run, built: Some(now) },
                vec![C::BuildPipeline, C::OpenSources],
            ),
            (State::Applying { built: Some(built), .. }, Event::Tick) if now >= built + START_LIMIT => {
                log::warn!("live: no key chunk served within {START_LIMIT:?} of an Apply; ended");
                end(Some(Reason::EncoderFailed))
            }
            (State::Applying { mut run, .. }, Event::Serving) => {
                run.quiet_until = Some(now + QUIET_AFTER_APPLY);
                (State::Live(run), vec![C::ShowStatus])
            }
            (State::Live(mut run), Event::Viewers(viewers)) => {
                let mut commands = Vec::new();
                if run.quiet_until.is_some_and(|until| now < until) {
                    log::debug!("live: {} → {viewers} viewers after Apply; no sound", run.viewers);
                } else {
                    run.quiet_until = None;
                    commands.extend(viewer_sounds(run.viewers, viewers));
                }
                run.viewers = viewers;
                commands.push(C::ShowStatus);
                (State::Live(run), commands)
            }
            (State::Applying { mut run, built }, Event::Viewers(viewers)) => {
                run.viewers = viewers;
                (State::Applying { run, built }, vec![C::ShowStatus])
            }
            (state @ (State::Live(_) | State::Applying { .. }), Event::Tick) => (state, vec![C::ShowStatus]),

            // The end.
            (
                State::Live(_) | State::Applying { .. },
                Event::GoLive {
                    from: GoFrom::Hotkey, ..
                }
                | Event::Stop(_),
            ) => end(None),
            (State::Live(_) | State::Applying { .. }, Event::WindowClosed) => end(Some(Reason::WindowClosed)),
            (State::Live(_) | State::Applying { .. }, Event::SharingStopped) => end(Some(Reason::SharingStopped)),
            (State::Live(_) | State::Applying { .. }, Event::SourceError(message)) => {
                log::warn!("live: source error: {message}");
                end(Some(Reason::SourceError))
            }
            (State::Live(_) | State::Applying { .. }, Event::EncoderFailed) => end(Some(Reason::EncoderFailed)),
            (State::Live(_) | State::Applying { .. }, Event::Sleep) => end(Some(Reason::Sleep)),
            (State::Ending, Event::Ended) => {
                let mut commands = vec![C::ShowStatus];
                if self.quit_by.is_some() {
                    commands.push(C::Quit);
                }
                (State::Idle, commands)
            }
            (State::Ending, Event::Tick) if self.quit_by.is_some_and(|limit| now >= limit) => {
                log::warn!("live: not ended {QUIT_LIMIT:?} after quit; quitting");
                (State::Idle, vec![C::Quit])
            }

            (state, event) => {
                log::debug!("live: {event:?} ignored in {}", name(&state));
                (state, vec![])
            }
        };
        if commands.contains(&C::Quit) {
            self.quit_by = None;
        }
        if matches!(state, State::Idle | State::Ending) {
            self.applied = None;
        }
        self.state = state;
        commands
    }

    /// `Quit`: at once when idle; else the live ends first and the app quits at `Ended` or after
    /// [`QUIT_LIMIT`] (checked on `Tick`).
    fn quit(&mut self, now: Instant) -> Vec<Step> {
        use Step as C;
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => vec![C::Quit],
            State::Starting { bound: false, .. } => vec![C::ShowStatus, C::Quit],
            State::Starting { bound: true, .. } => {
                self.quit_by = Some(now + QUIT_LIMIT);
                self.state = State::Ending;
                vec![C::StopServer, C::RemoveOpenings, C::Release, C::ShowStatus]
            }
            State::Live(_) | State::Applying { .. } => {
                self.quit_by = Some(now + QUIT_LIMIT);
                let (state, commands) = end(None);
                self.state = state;
                commands
            }
            ending @ State::Ending => {
                self.quit_by.get_or_insert(now + QUIT_LIMIT);
                self.state = ending;
                vec![]
            }
        }
    }
}

/// The video a live streams, as its choice prepared it (code structure T038): the held source's size,
/// rate, format and range, the output below it the Quality asks for, and the choices it was
/// prepared with (the settings in effect, the held cast's pick).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub video: SourceVideo,
    pub lower: Option<Lower>,
    pub choices: Choices,
}

/// What the routing table lets go of for the live ([`Note::LiveReleasing`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// An Apply: the taps and the video feeding stop, the sources stay held.
    Feeding,
    /// The sources are let go: the end, or a start that did not become a live.
    All,
}

/// What the live's executor does.
#[derive(Debug)]
pub enum Command {
    /// `platform::net::listen` on `port`, then `Server::start`; answered by [`Event::Bound`].
    StartServer {
        port: u16,
        password: String,
        viewer_limit: u32,
        look: Look,
    },
    /// The live `Recorder` on the server's input ([`plan`]); a failure is answered by
    /// [`Event::BuildFailed`]. `kind` is the `[live]` line's `src`.
    Build {
        video: SourceVideo,
        lower: Option<Lower>,
        encoder: Encoder,
        bitrate: Option<u32>,
        tracks: Vec<Track>,
        kind: &'static str,
    },
    /// The live `Recorder` gets its end of stream and is dropped without waiting (research R16).
    Drop,
    /// The router keeper for `port` (FR-016); answered by [`Event::RouterStarted`].
    OpenRouter {
        port: u16,
    },
    /// The keeper moves the openings whose address changed.
    FollowAddresses(router::Addresses),
    /// The keeper deletes the openings; [`router::Event::Ended`] follows.
    RemoveOpenings,
    /// Apply: `Server::restart` with the saved password and the look; the pages reconnect.
    Restart {
        password: String,
        look: Look,
    },
    /// `Server::stop` on a thread of its own (up to 1 s); [`Event::ServerStopped`] follows.
    StopServer,
    /// The footer, the dock and the live bubble.
    Show(Shown),
    OpenPanel,
    ClosePanel,
    /// The openings an earlier run left are closed.
    Clean {
        openings: Vec<settings::Opening>,
    },
    /// Close the panel's sheet.
    CloseSheet,
    /// Open the panel on Source with the devices lit (FR-033).
    ShowSource,
    /// At the app's exit: the pipeline, the server and the router openings stopped in place.
    Exit,
    /// The pages show "Window minimized", or the live again.
    SetMinimized(bool),
    /// The server takes a new viewer limit, while it runs.
    SetViewerLimit(u32),
    /// The Devices tab's rows (FR-007).
    ShowDevices(Vec<DeviceRow>),
    /// List the known apps of this list in effect, answered with [`Event::KnownApps`].
    ListAudio(Box<settings::Recording>),
    /// The Audio category's rows and sheets (FR-009).
    ShowAudio(AudioRows),
    /// List what Quality needs while it shows (`windows`: a window is picked; `portal`: the source
    /// is a screen; `device`: the live's device, whose session is read); answered with
    /// [`Event::Screens`].
    ListScreens {
        windows: bool,
        portal: bool,
        device: Option<String>,
    },
    /// The Quality category's rows (FR-010).
    ShowQuality(QualityRows),
    /// The Title bar switch (FR-007).
    ShowTitleBar(bool),
    /// Move a row of the shown Audio list (the callback only tells it).
    MoveShown {
        from: usize,
        to: usize,
    },
    /// A source's volume reaches the running live's mix at `index` (FR-009); answered with
    /// [`Event::VolumeApplied`] when a live pipeline runs.
    Volume {
        mixed: Mixed,
        index: usize,
        volume: u8,
    },
    /// Open the system's dialog for an executable (FR-009, recording FR-017).
    Browse,
    /// The dialog closed.
    DialogClosed,
    /// The sheet says that the desktop has no file dialog (source fixes FR-015).
    ShowPickerMissing,
    /// Name a typed or picked executable, answered with [`Event::AppResolved`].
    ResolveApp {
        text: String,
        target: AppTarget,
    },
    /// The matrix and range in use of the held device `id` reach the live's pipeline that runs
    /// (compatibility FR-013).
    InputColor {
        id: String,
        matrix: capture::Matrix,
        range: capture::Range,
    },
    /// **Go live** reads "Starting…" (FR-004), and the port is locked (FR-030), or not.
    ShowStarting {
        starting: bool,
        locked: bool,
    },
    /// The panel's orange dots and the footer's **Apply** (FR-006).
    ShowPending(Pending),
    /// The `[live]` line, printed when due (`--stats`); answered with [`Event::StatsDue`].
    Stats(StatsAsk),
}

/// What the footer, the dock and the live bubble show (FR-001, FR-004, FR-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub live: bool,
    /// The elapsed time and the viewers while live.
    pub footer: Option<(String, u32)>,
    /// The bubble's text, empty when not live.
    pub bubble: String,
    /// The bubble's viewers, empty when not live.
    pub viewers: String,
}

/// The live's settings edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// The live bubble's display (FR-038).
    Display(settings::LiveDisplay),
    /// An opening made or closed: the list kept for the cleanup after a crash (FR-016).
    Openings(router::Event),
    /// The Stream panel's choices (FR-003, FR-007 to FR-010): the live settings as changed.
    Live(Box<settings::Live>),
    /// The apps both panels' Audio lists know, as the Stream panel changed them (FR-009).
    KnownApps(Vec<settings::KnownApp>),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut settings::Settings) {
        match self {
            Self::Display(display) => settings.overlay.live = *display,
            Self::Openings(event) => router::record(&mut settings.live.openings, event),
            Self::Live(live) => settings.live.clone_from(live),
            Self::KnownApps(apps) => settings.recording.apps.clone_from(apps),
        }
    }
}

/// What the live publishes: its machine (where it is, its status, the choices applied), the
/// sources the running mix holds, and the window picked in this run with its Audio list (read by
/// the source tabs for the cards).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Published {
    pub machine: Machine,
    pub mixed: Vec<Mixed>,
    /// The window picked in this run (FR-007) and its Audio list (FR-009).
    pub window: Option<u64>,
    pub window_audio: Option<WindowAudio>,
}

/// A live event with how long the PC has slept since the app started, read as it is handled
/// (`platform::suspended`, reliability research R11); and, for a choice of the source, what the system
/// and the hubs show.
#[derive(Debug)]
pub struct Input {
    pub event: Event,
    pub suspended: Duration,
    /// What the choice of the source reads of the system and the hubs, for the events that
    /// choose ([`Live::wants_found`]).
    pub found: Option<Box<Found>>,
    /// The video tap's drops, read on a tick for the `[live]` line (`--stats`).
    pub tapdrop: Option<u64>,
}

/// The live feature: the machine and what waits around it.
#[derive(Debug, Default)]
pub struct Live {
    machine: Machine,
    /// The source prepared and held for the live, for the next pipeline.
    source: Option<Box<Source>>,
    /// Sources are held for the live: they are let go once it is idle again.
    holds: bool,
    /// The port of the last start, for "Port <n> unavailable." (FR-033).
    port: u16,
    /// The password the server has: the applied one, whatever the settings hold when the pipeline
    /// is built.
    password: String,
    /// The encoder of the last pipeline built, left out of the table when its failure repeats.
    encoder: Option<String>,
    /// The encoder of the last start's passing failure: the next **Try again** takes it, once; Go
    /// live clears it (reliability FR-014).
    skip_once: Option<String>,
    /// The encoder this live leaves out, from its **Try again** to its end: an Apply does not go
    /// back to the one that failed.
    skipping: Option<String>,
    /// A pipeline was built and runs.
    built: bool,
    /// The audio sources of the pipeline built, by their number in its plan: the audio inputs
    /// tap them.
    tapped: Vec<(usize, Tapped)>,
    /// A server holds the port.
    server: bool,
    /// The router openings are kept for this live.
    router: bool,
    /// Servers and router openings closing on their own threads: the live has ended when none is
    /// left.
    stopping: usize,
    /// The sources the running pipeline mixes, in mix order: a volume reaches its source through
    /// it (FR-009); a source added since waits for Apply.
    mixed: Vec<Mixed>,
    /// How long the PC had slept at the last event, to notice a sleep.
    suspended: Duration,
    /// The sources are being let go: the machine's steps wait for [`Event::Released`], in order.
    releasing: Option<Release>,
    held: VecDeque<Step>,
    /// The events a step gives back (a pipeline that did not start), handled after the steps.
    later: VecDeque<Event>,
    /// The footer's next second, and the next sleep check, while not idle.
    status_at: Option<Instant>,
    /// The machine asked to quit.
    quit: bool,
    /// **Go live** reads "Starting…" and the port is locked, as last shown.
    starting: (bool, bool),
    /// The pending changes the panel shows.
    pending: Pending,
    /// The `[live]` line's wake (`--stats`).
    stats: StatsWake,
    /// The output below the source's, when the Quality asks for one (FR-010): set each time the
    /// source is ready, before [`Live::prepared`] reads it.
    lower: Option<Lower>,
    /// Where the last Go live was asked: a start that waits for its source comes back with it.
    from: GoFrom,
    /// The last Go live did not come from the panel: its warning was not seen, a notice tells of a
    /// reduced size.
    unseen: bool,
    /// The smaller size the panel warned of when its **Go live** was pressed.
    warned: Option<Reduced>,
    /// The reduced size to tell once the live runs.
    reduced: Option<Reduced>,
    /// The rate the pipeline takes its frames at, and whether the panel's warnings were not seen for its
    /// source: an Apply comes from the panel.
    runs: (u32, bool),
    /// This live's capped capture was told (compatibility FR-005a).
    capped_told: bool,
    /// This live's overloaded encoder was told (compatibility FR-008).
    overloaded: bool,
    /// The Stream panel.
    panel: panel::Panel,
}

/// The step that waits for the routing table to let go of the live's sources first, and what it lets go of:
/// the taps push nothing after the end of stream, nor into a pipeline dropped.
fn waits_for(step: &Step) -> Option<Release> {
    match step {
        Step::DropPipeline => Some(Release::Feeding),
        Step::Release => Some(Release::All),
        _ => None,
    }
}

impl Live {
    /// The machine, for tests.
    #[cfg(test)]
    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    /// The machine's steps for `event`.
    fn machine_event(&mut self, event: Event, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let steps = self.machine.handle(event, ctx.now);
        self.steps(steps, ctx)
    }

    /// Runs the machine's steps in order; at the first that waits for the sources' release, the
    /// sources are asked to go and it and the rest wait for [`Event::Released`].
    fn steps(&mut self, steps: Vec<Step>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.releasing.is_some() {
            self.held.extend(steps);
            return Vec::new();
        }
        let mut steps: VecDeque<Step> = steps.into();
        let mut outs = Vec::new();
        while let Some(step) = steps.pop_front() {
            if let Some(release) = waits_for(&step) {
                self.releasing = Some(release);
                self.held.push_back(step);
                self.held.extend(steps);
                outs.push(Out::Tell(Note::LiveReleasing(release)));
                return outs;
            }
            outs.extend(self.step(step, ctx));
        }
        outs
    }

    /// The sources were let go: the step that waited for it runs, then the rest in order.
    fn released(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Some(release) = self.releasing.take() else {
            return Vec::new();
        };
        if release == Release::All {
            self.holds = false;
        }
        let mut held = std::mem::take(&mut self.held);
        let mut outs = held.pop_front().map(|first| self.step(first, ctx)).unwrap_or_default();
        outs.extend(self.steps(held.into(), ctx));
        outs
    }

    /// What one machine step becomes.
    fn step(&mut self, step: Step, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match step {
            Step::Refuse(refusal) => {
                log::info!("live: not started: {refusal:?}");
                vec![Out::Tell(Note::ShowNotice(EventNotice::LiveRefused {
                    refusal,
                    port: self.port,
                }))]
            }
            Step::StartServer => {
                self.port = ctx.settings.streaming.port;
                self.password.clone_from(&ctx.settings.live.password);
                vec![
                    Out::Tell(Note::LiveStarting),
                    Out::Do(Command::StartServer {
                        port: self.port,
                        password: self.password.clone(),
                        viewer_limit: ctx.settings.live.viewer_limit,
                        look: look(&ctx.settings.preview),
                    }),
                ]
            }
            Step::OpenSources if self.built => vec![Out::Tell(Note::PipelineBuilt {
                consumer: Consumer::Live,
                audio: self.tapped.clone(),
            })],
            Step::OpenSources => Vec::new(),
            Step::BuildPipeline => self.build(ctx),
            // Nothing waits for the router (FR-019) but Access.
            Step::OpenRouter if ctx.settings.streaming.upnp => vec![Out::Do(Command::OpenRouter { port: self.port })],
            Step::OpenRouter => self.router_started(false),
            Step::RemoveOpenings if std::mem::take(&mut self.router) => {
                self.stopping += 1;
                vec![Out::Do(Command::RemoveOpenings)]
            }
            Step::RemoveOpenings => Vec::new(),
            Step::RestartServer if self.server => {
                self.password.clone_from(&ctx.settings.live.password);
                vec![Out::Do(Command::Restart {
                    password: self.password.clone(),
                    look: look(&ctx.settings.preview),
                })]
            }
            Step::RestartServer => Vec::new(),
            Step::DropPipeline => {
                self.built = false;
                vec![Out::Do(Command::Drop)]
            }
            Step::SwapSources => vec![Out::Tell(Note::LiveSwap)],
            Step::StopServer if std::mem::take(&mut self.server) => {
                self.stopping += 1;
                vec![Out::Do(Command::StopServer)]
            }
            Step::StopServer => Vec::new(),
            Step::Release => {
                self.built = false;
                self.source = None;
                vec![Out::Do(Command::Drop)]
            }
            Step::ShowStatus => self.show(ctx.settings.overlay.live, ctx.now),
            Step::ShowEnded(reason) => vec![Out::Tell(Note::LiveEnded(reason))],
            // The tray's Live when idle (FR-037): the window with the panel.
            Step::OpenPanel => vec![Out::Do(Command::OpenPanel), Out::Tell(Note::WindowAsked)],
            Step::ClosePanel => vec![Out::Do(Command::ClosePanel)],
            Step::PlaySound(sound) => vec![Out::Tell(Note::PlaySound(sound))],
            Step::Quit => {
                self.quit = true;
                Vec::new()
            }
        }
    }

    /// The encoder of the next pipeline: the shared table's for the live, or the one after it when
    /// that one is skipped; with no other, the one that failed is tried again.
    fn encoder_to_use<'a>(&self, facts: &'a Facts) -> Option<&'a Encoder> {
        let shared = &facts.recording;
        let first = shared.live_encoder.as_ref();
        let skipped = first.is_some_and(|e| Some(&e.element) == self.skipping.as_ref());
        shared.live_next.as_ref().filter(|_| skipped).or(first)
    }

    /// `BuildPipeline`: the live `Recorder` on the server's input, with the live's encoder from
    /// the shared table; what runs is applied (no category pending).
    fn build(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Some(source) = self.source.as_deref().filter(|_| self.server) else {
            self.later.push_back(Event::SourceError("no source".into()));
            return Vec::new();
        };
        let Some(encoder) = self.encoder_to_use(ctx.facts).cloned() else {
            log::warn!("live: no H.264 encoder");
            self.later.push_back(Event::EncoderFailed);
            return Vec::new();
        };
        let (video, lower) = (source.video, source.lower);
        // An Apply comes from the panel, and its live goes on.
        let starting = self.machine.is_starting();
        // The panel's warning may be out of date (a window that grew, a recording that ended).
        self.reduced = reduced(&video, lower, &encoder).filter(|made| starting && self.warned != Some(*made));
        self.runs = (lower.map_or(video.fps, |lower| lower.fps), self.unseen && starting);
        self.capped_told &= !starting;
        self.overloaded &= !starting;
        let mut applied = source.choices.clone();
        // What really runs: the server's password.
        applied.live.password.clone_from(&self.password);
        let in_effect = applied.live.clone();
        self.machine.set_applied(applied);
        self.mixed = mixed(&in_effect);
        self.tapped = Tapped::all(live_sources(&in_effect), || live_exclude(&in_effect));
        let kind = ctx
            .facts
            .screen_source
            .get(Consumer::Live)
            .map_or("device", |held| held.target.kind());
        self.encoder = Some(encoder.element.clone());
        self.built = true;
        vec![Out::Do(Command::Build {
            video,
            lower,
            encoder,
            bitrate: in_effect.bitrate,
            tracks: live_tracks(&in_effect),
            kind,
        })]
    }

    /// A pipeline error as the machine's event, handled after the steps; an encoder whose failure
    /// repeats leaves the table for this run (shared with the recording, recording research R4),
    /// and one that failed a start in passing is skipped by its **Try again** (reliability FR-014).
    fn failure(&mut self, error: RecordError) -> Vec<Out<Command, Edit>> {
        self.built = false;
        match error {
            RecordError::EncoderFailed(Failure::Passing) => {
                self.skip_once = self.encoder.clone().filter(|_| self.machine.is_starting());
                self.later.push_back(Event::EncoderFailed);
                Vec::new()
            }
            RecordError::EncoderFailed(Failure::Repeats) => {
                let element = self.encoder.clone().unwrap_or_default();
                log::warn!("live: {element} left out for this run");
                self.later.push_back(Event::EncoderFailed);
                // The Record panel's Codec shows the format's next encoder.
                vec![Out::Tell(Note::LiveEncoderFailed(element))]
            }
            other => {
                self.later.push_back(Event::SourceError(other.to_string()));
                Vec::new()
            }
        }
    }

    /// The router openings are kept, or not: Access looks the address up only when no router
    /// gives it (FR-013).
    fn router_started(&mut self, started: bool) -> Vec<Out<Command, Edit>> {
        self.router = started;
        vec![Out::Tell(Note::LiveRouterStarted(started))]
    }

    /// The footer, the dock and the live bubble (FR-001, FR-004, FR-038), with the bubble's
    /// `display`; what follows them outside (the tray, the taskbar, **View in preview**, the
    /// pending changes) is told.
    fn show(&self, display: settings::LiveDisplay, now: Instant) -> Vec<Out<Command, Edit>> {
        let status = self.machine.status(now);
        let shown = Shown {
            live: self.machine.is_live(),
            footer: status.map(|status| {
                (
                    crate::features::recording::logic::elapsed_text(status.elapsed),
                    status.viewers,
                )
            }),
            // The bubble shows only during a live (FR-038).
            bubble: status.map(|status| bubble_text(display, status)).unwrap_or_default(),
            viewers: status.map(|status| status.viewers.to_string()).unwrap_or_default(),
        };
        vec![Out::Do(Command::Show(shown)), Out::Tell(Note::LiveShown)]
    }

    /// The end is done: ending, the sources let go, and no server or router opening left closing.
    fn settled(&self) -> bool {
        matches!(self.machine.state(), State::Ending) && self.stopping == 0 && self.releasing.is_none()
    }

    /// One event: the feature's own, or the machine's; `found`: what the choice of the source
    /// reads, for the events that choose.
    fn event(&mut self, event: Event, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match event {
            Event::GoAsked(from) => self.go_asked(from, false, found, ctx),
            Event::RetryAsked => self.go_asked(GoFrom::Panel, true, found, ctx),
            Event::ApplyAsked => found.map(|found| self.apply_asked(found, ctx)).unwrap_or_default(),
            Event::Swap => found.map(|found| self.swap(found, ctx)).unwrap_or_default(),
            Event::HeldDevice(change) => self.held_device(change, found, ctx),
            Event::HeldScreen(change) => self.held_screen(change, found, ctx),
            Event::Go { from, source } => {
                let available = if self.machine.is_idle() {
                    let available = source.is_some();
                    if available {
                        self.source = source;
                        self.holds = true;
                    }
                    available
                } else {
                    true
                };
                self.machine_event(
                    Event::GoLive {
                        from,
                        source: available,
                    },
                    ctx,
                )
            }
            Event::Swapped(source) => {
                self.source = Some(source);
                self.holds = true;
                self.machine_event(Event::SourcesReady, ctx)
            }
            Event::SourceWaiting => Vec::new(),
            Event::StatsDue(at) => {
                self.stats.answered(at);
                Vec::new()
            }
            Event::ShowPending => found.map(|found| self.show_pending(found, ctx)).unwrap_or_default(),
            Event::Released => self.released(ctx),
            // Access shows the port closed on a refusal, gathers on a bind (FR-013).
            Event::Bound(result) => {
                self.server = result.is_ok();
                let mut outs = vec![Out::Tell(Note::LiveBound(result.is_ok()))];
                outs.extend(self.machine_event(Event::Bound(result), ctx));
                outs
            }
            Event::Server { event, .. } => match event {
                ServerEvent::Serving => {
                    log::info!("live: first key chunk served");
                    self.machine_event(Event::Serving, ctx)
                }
                ServerEvent::Viewers(viewers) => {
                    log::info!("live: {viewers} viewer(s)");
                    self.machine_event(Event::Viewers(viewers), ctx)
                }
            },
            Event::Recorder { event, .. } => match event {
                RecordEvent::Failed(error) => {
                    log::warn!("live: pipeline failed: {error}");
                    self.failure(error)
                }
                RecordEvent::Started => {
                    log::info!("live: first bytes muxed");
                    Vec::new()
                }
                // An Apply builds another pipeline: still once per live.
                RecordEvent::Overloaded if !std::mem::replace(&mut self.overloaded, true) => {
                    vec![Out::Tell(Note::ShowNotice(EventNotice::LiveOverloaded))]
                }
                RecordEvent::Overloaded | RecordEvent::Size(_) | RecordEvent::Finished => Vec::new(),
            },
            Event::BuildFailed(error) => {
                log::warn!("live: pipeline not started: {error}");
                self.failure(error)
            }
            Event::ServerStopped { thread } => {
                self.stopping = self.stopping.saturating_sub(1);
                if thread && !self.server {
                    log::info!("live: server stopped");
                    vec![Out::Tell(Note::LiveServerClosed)]
                } else {
                    Vec::new()
                }
            }
            Event::RouterStarted(started) => self.router_started(started),
            Event::PcAddresses(pc) if self.router => vec![Out::Do(Command::FollowAddresses(pc))],
            Event::PcAddresses(_) => Vec::new(),
            Event::Router(event) => match event {
                router::Event::Ended => {
                    log::info!("live: router openings closed");
                    self.stopping = self.stopping.saturating_sub(1);
                    Vec::new()
                }
                router::Event::Found(state) if self.router => vec![Out::Tell(Note::LiveRouterFound(state))],
                router::Event::Found(_) => Vec::new(),
                // Saved at once, for the cleanup after a crash.
                router::Event::Opened(_) | router::Event::Closed(_) => {
                    vec![Out::Save(Edit::Openings(event)), Out::Tell(Note::OpeningsSaved)]
                }
            },
            Event::VolumeApplied { mixed, volume } => {
                self.machine.volume_applied(&mixed, volume);
                Vec::new()
            }
            Event::Display(display) => {
                let mut outs = vec![Out::Save(Edit::Display(display))];
                outs.extend(self.show(display, ctx.now));
                outs
            }
            Event::Clean => vec![Out::Do(Command::Clean {
                openings: ctx.settings.live.openings.clone(),
            })],
            Event::Exiting => {
                if !self.machine.is_idle() {
                    log::warn!("live: quit before the live had ended");
                }
                vec![Out::Do(Command::Exit)]
            }
            Event::Minimized(minimized) => vec![Out::Do(Command::SetMinimized(minimized))],
            Event::ViewerLimit(limit) => vec![Out::Do(Command::SetViewerLimit(limit))],
            Event::Show(part) => self.panel.show(part, &mut ctx.settings.clone(), ctx.facts),
            Event::MenusReset => {
                self.panel.forget();
                Vec::new()
            }
            Event::Category(category) => self.panel.category(category, &mut ctx.settings.clone(), ctx.facts),
            Event::CloseSheet => vec![Out::Do(Command::CloseSheet)],
            Event::SourceAsked => self.panel.source_asked(&mut ctx.settings.clone()),
            Event::Screens(listed) => self.panel.screens(listed.as_ref(), ctx.settings, ctx.facts),
            Event::KnownApps {
                known,
                stale,
                app_sound,
            } => self.panel.known_apps(&known, stale, app_sound, ctx.settings, ctx.facts),
            // A choice: the pending changes follow (FR-006).
            Event::Device(_)
            | Event::Audio(_)
            | Event::Quality(_)
            | Event::TitleBar(_)
            | Event::Picked { .. }
            | Event::AppResolved { .. } => {
                let mut outs = self.choice(event, ctx);
                outs.push(Out::Tell(Note::LiveChoicesChanged));
                outs
            }
            event => self.machine_event(event, ctx),
        }
    }

    /// A choice in the Stream panel, saved at once whatever the live does (FR-006).
    fn choice(&mut self, event: Event, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let settings = &mut ctx.settings.clone();
        match event {
            Event::Device(index) => self.panel.pick_device(index, settings, ctx.facts),
            Event::Audio(ui) => self.panel.audio(ui, &self.mixed, settings, ctx.facts),
            Event::Quality(ui) => self.panel.quality(ui, settings, ctx.facts),
            Event::TitleBar(on) => self.panel.title_bar(on, settings),
            Event::Picked { pick, name } => self.panel.picked(pick, name.as_deref(), settings, ctx.facts),
            Event::AppResolved { app, exclude } => self.panel.app_resolved(app.as_ref(), exclude, settings, ctx.facts),
            _ => Vec::new(),
        }
    }

    /// The pending changes against the running live's (none without a live), shown when they
    /// changed (FR-006).
    fn show_pending(&mut self, found: &Found, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let pending = if self.machine.is_live() {
            self.machine.pending(&self.choices(found, ctx))
        } else {
            Pending::default()
        };
        if pending == self.pending {
            return Vec::new();
        }
        self.pending = pending;
        vec![Out::Do(Command::ShowPending(pending))]
    }

    /// **Go live** reads "Starting…" while a start is under way: the source opening, or the server
    /// waiting for its first key chunk (FR-004); the port is the live's until its server has
    /// closed (FR-030). Shown when it changed, as each event leaves the machine and the source's
    /// wait.
    fn show_starting(&mut self, ctx: &Ctx) -> Option<Out<Command, Edit>> {
        let machine = &self.machine;
        let starting = machine.is_starting() || (machine.is_idle() && source::waiting(ctx.facts, Consumer::Live));
        let locked = starting || !machine.is_idle();
        if (starting, locked) == self.starting {
            return None;
        }
        self.starting = (starting, locked);
        Some(Out::Do(Command::ShowStarting { starting, locked }))
    }

    /// Whether `event` reads the source hub's sessions and the portal (the pending changes), and
    /// not the rest of what the choice reads ([`Live::wants_found`]).
    pub fn wants_sessions(event: &Event) -> bool {
        matches!(event, Event::ShowPending)
    }

    /// What the system and the hubs must show for `event`, read as it is handled (in
    /// `features::Bound::handle`): for Go live, an Apply, its swap, a device that plays and a
    /// screen ready, the choice of the source; `Some(window)`: the open windows are listed too, a
    /// window being picked.
    pub fn wants_found(&self, event: &Event) -> Option<bool> {
        matches!(
            event,
            Event::GoAsked(_)
                | Event::RetryAsked
                | Event::ApplyAsked
                | Event::Swap
                | Event::HeldDevice(DeviceChange::Plays(_))
                | Event::HeldScreen(ScreenChange::Ready)
        )
        .then_some(self.panel.window.is_some())
    }

    /// The choices a live would run with now.
    fn choices(&self, found: &Found, ctx: &Ctx) -> Choices {
        choices_now(
            ctx.settings,
            self.panel.window,
            self.panel.window_audio.as_ref(),
            ctx.facts,
            found.portal,
            &found.sessions,
        )
    }

    /// The source as the pipeline gets it: `video`, the lower output, and the choices it runs with.
    fn prepared(&self, video: SourceVideo, found: &Found, ctx: &Ctx) -> Box<Source> {
        let mut choices = self.choices(found, ctx);
        // What really runs: the held cast's pick.
        if let Some(token) = ctx
            .facts
            .screen_source
            .get(Consumer::Live)
            .and_then(|held| held.portal_token())
        {
            choices.streamed = Streamed::Portal(token.to_owned());
        }
        Box::new(Source {
            video,
            lower: self.lower,
            choices,
        })
    }

    /// A live asked by the user: only a `retry` skips the encoder that failed. One under way, or
    /// that waits for its source, is left as it is.
    fn go_asked(&mut self, from: GoFrom, retry: bool, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.machine.is_idle() && !source::waiting(ctx.facts, Consumer::Live) {
            self.skipping = self.skip_once.take().filter(|_| retry);
            self.unseen = retry || from != GoFrom::Panel;
            self.warned = self.panel.warned().filter(|_| !self.unseen);
        }
        self.go(from, found, ctx)
    }

    /// **Go live**, the Live key or a notice's **Try again** (FR-019, FR-033): the source is chosen
    /// now, with the saved choices; a start or a live under way takes the event as is (the key
    /// cancels or stops it). A source that opens for the live (a device, a screen, a window, a cast)
    /// comes back once it gives frames; meanwhile the Live key cancels and the other buttons are
    /// ignored.
    fn go(&mut self, from: GoFrom, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if !self.machine.is_idle() {
            return self.event(Event::Go { from, source: None }, None, ctx);
        }
        if source::waiting(ctx.facts, Consumer::Live) {
            return if from == GoFrom::Hotkey {
                self.cancel_wait(ctx)
            } else {
                Vec::new()
            };
        }
        let Some(found) = found else {
            return Vec::new();
        };
        self.from = from;
        let mut notes = Vec::new();
        let source = match self.choose(found, ctx, &mut notes) {
            Prepared::Ready(video) => Some(self.prepared(video, found, ctx)),
            Prepared::Waiting => return told(notes),
            Prepared::None => None,
        };
        let mut outs = told(notes);
        outs.extend(self.event(Event::Go { from, source }, None, ctx));
        outs
    }

    /// The source to stream: the window picked in this run first, else the saved kind
    /// (`recording::video_choice`, FR-007), held for the live (another kind held before released);
    /// `Waiting` while it opens.
    fn choose(&mut self, found: &Found, ctx: &Ctx, notes: &mut Vec<Note>) -> Prepared {
        let (settings, facts) = (ctx.settings, ctx.facts);
        match self.video_choice(found, ctx) {
            None => {
                log::info!("live: the chosen window is gone");
                notes.push(Note::ReleaseSources(Consumer::Live));
                Prepared::None
            }
            Some(VideoChoice::Device) => {
                source::release_screen(facts, Consumer::Live, notes);
                self.prepare_device(found, ctx, notes)
            }
            Some(choice) => {
                source::release_device(facts, Consumer::Live, notes);
                // The key or the popover: the panel shows its tab, where Choose asks (FR-032,
                // FR-034); else nothing is chosen yet: the notice's Choose source opens the panel.
                let no_token = if self.machine.is_idle() && self.from != GoFrom::Panel {
                    NoToken::ShowTab
                } else {
                    NoToken::Nothing
                };
                let encoder = self.encoder_to_use(facts);
                let prepared = source::prepare_screen(Consumer::Live, &choice, found, no_token, encoder, ctx, notes);
                if let Prepared::Ready(video) = &prepared {
                    // The session's size and rate are the live's Native (research R10, R12).
                    self.lower = lower_video(video, settings.live.resolution, settings.live.fps);
                    log::info!(
                        "live: {} in {}x{}@{}, out {:?}",
                        facts
                            .screen_source
                            .get(Consumer::Live)
                            .map_or("device", |held| held.target.kind()),
                        video.width,
                        video.height,
                        video.fps,
                        self.lower
                    );
                }
                prepared
            }
        }
    }

    /// The live's video source as chosen now.
    fn video_choice(&self, found: &Found, ctx: &Ctx) -> Option<VideoChoice> {
        let live = &ctx.settings.live;
        let portal = live.source == settings::RecordSource::Screen && found.portal;
        video_choice(live, &found.screens, self.panel.window, &found.windows, portal)
    }

    /// The device held for the live; its size, rate, format and range in use come with `Plays`,
    /// the lower output with them. Held by the live alone in another mode, it opens again: an
    /// Apply changed the Resolution or the FPS.
    fn prepare_device(&self, found: &Found, ctx: &Ctx, notes: &mut Vec<Note>) -> Prepared {
        let facts = ctx.facts;
        let Some((device, mode, range)) = source::live_device(ctx.settings, facts, found) else {
            source::release_device(facts, Consumer::Live, notes);
            return Prepared::None;
        };
        let again = facts
            .device_source
            .get(Consumer::Live)
            .is_some_and(|held| held.id == device.id)
            && found.live_alone(&device.id)
            && found.opened_in(&device.id).is_some_and(|(open, _)| open != mode);
        if again {
            log::info!("live: {} opens again in {}", device.id, mode.text());
            notes.push(Note::ReleaseDevice(Consumer::Live));
        }
        source::hold_device(facts, Consumer::Live, (device, mode, range), again, notes)
    }

    /// **Apply** (FR-006): the live restarts with the saved choices, its server, its router
    /// openings and its time kept. Nothing pending: nothing happens; the chosen source not
    /// available: a notice, the live goes on.
    fn apply_asked(&mut self, found: &Found, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let changed = self.machine.pending(&self.choices(found, ctx)).contains(&true);
        let source = self.source_available(found, ctx);
        log::info!("live: apply (changed {changed}, source available {source})");
        self.machine_event(Event::Apply { changed, source }, ctx)
    }

    /// Whether the chosen source can be opened for an Apply: not a closed window, nor a device or
    /// a screen that is unplugged (its last frame went with the old pipeline).
    fn source_available(&self, found: &Found, ctx: &Ctx) -> bool {
        let (settings, facts) = (ctx.settings, ctx.facts);
        if self.panel.window.is_none()
            && settings.live.source == settings::RecordSource::Screen
            && found.screen_missing
            && self.machine.streams_screen(&settings.live.screen)
        {
            return false;
        }
        match self.video_choice(found, ctx) {
            None => false,
            Some(VideoChoice::Device) => source::live_device(settings, facts, found).is_some_and(|(device, _, _)| {
                let held = facts.device_source.get(Consumer::Live);
                !held.is_some_and(|held| held.missing && held.id == device.id)
            }),
            Some(VideoChoice::Portal) => {
                !settings.live.portal_token.is_empty() || facts.source_tabs.get(crate::panels::Panel::Stream).open
            }
            Some(VideoChoice::Screen(_) | VideoChoice::Window(_)) => true,
        }
    }

    /// An Apply's swap (`SwapSources`): the sources not used any more released and the chosen one
    /// opened; it comes back as `Plays` or `Ready` while it opens.
    fn swap(&mut self, found: &Found, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let mut notes = Vec::new();
        let prepared = self.choose(found, ctx, &mut notes);
        let mut outs = told(notes);
        match prepared {
            Prepared::Ready(video) => outs.extend(self.swapped(video, found, ctx)),
            Prepared::Waiting => {}
            Prepared::None => {
                outs.extend(self.event(Event::SourceError("the chosen source is gone".into()), None, ctx))
            }
        }
        outs
    }

    /// The Apply's new source gives `video`: **View in preview** follows, then the machine's
    /// `SourcesReady`.
    fn swapped(&mut self, video: SourceVideo, found: &Found, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let source = self.prepared(video, found, ctx);
        let mut outs = vec![Out::Tell(Note::LiveSwapped)];
        outs.extend(self.event(Event::Swapped(source), None, ctx));
        outs
    }

    /// The live's source gives `video`: Go live goes on (with no source when a start is no longer
    /// idle), or the Apply.
    fn video_ready(&mut self, video: SourceVideo, found: &Found, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.machine.is_live() {
            return self.swapped(video, found, ctx);
        }
        let source = self.machine.is_idle().then(|| self.prepared(video, found, ctx));
        self.event(
            Event::Go {
                from: self.from,
                source,
            },
            None,
            ctx,
        )
    }

    /// The Live key while the source opens, or the portal's picker closed: the start is cancelled,
    /// without a notice (FR-032). During an Apply only the picker comes here: nothing is shared any
    /// more, the live ends.
    fn cancel_wait(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.machine.is_live() {
            return self.machine_event(Event::SharingStopped, ctx);
        }
        log::info!("live: start cancelled while the source opens");
        vec![Out::Tell(Note::ReleaseSources(Consumer::Live))]
    }

    /// The wait for the source ran out, or it failed to open: Go live is refused with "No source
    /// to stream" (FR-033); an Apply ends the live (FR-006).
    fn not_playing(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if self.machine.is_live() {
            return self.event(Event::SourceError("the chosen source did not open".into()), None, ctx);
        }
        let mut outs = vec![Out::Tell(Note::ReleaseSources(Consumer::Live))];
        outs.extend(self.event(
            Event::Go {
                from: self.from,
                source: None,
            },
            None,
            ctx,
        ));
        outs
    }

    /// What changed for the held device: Go live or the Apply goes on once it plays, with the
    /// lower output when the live's Resolution or FPS asks for one (FR-010), or is refused; the
    /// color in use goes to the pipeline; a missing or back device shows in **View in preview**.
    fn held_device(&mut self, change: DeviceChange, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match change {
            DeviceChange::Plays(playing) => {
                let Some(found) = found else {
                    return Vec::new();
                };
                let live = &ctx.settings.live;
                self.lower = lower_output(&playing.mode, live.resolution, live.fps);
                log::info!(
                    "live: {} in {}, out {:?}",
                    ctx.facts
                        .device_source
                        .get(Consumer::Live)
                        .map_or("", |held| held.id.as_str()),
                    playing.mode.text(),
                    self.lower
                );
                self.video_ready(playing.video(), found, ctx)
            }
            DeviceChange::Failed => self.not_playing(ctx),
            DeviceChange::Color(matrix, range) => ctx
                .facts
                .device_source
                .get(Consumer::Live)
                .map(|held| {
                    Out::Do(Command::InputColor {
                        id: held.id.clone(),
                        matrix,
                        range,
                    })
                })
                .into_iter()
                .collect(),
            DeviceChange::Missing(_) | DeviceChange::Back => vec![Out::Tell(Note::SourceChanged(Consumer::Live))],
        }
    }

    /// What changed for the held screen, window or cast: Go live or the Apply goes on once it is
    /// ready or is refused; a closed window or the sharing's stop ends the live, a minimized window
    /// reaches its pages, and what shows in **View in preview** follows (FR-007).
    fn held_screen(&mut self, change: ScreenChange, found: Option<&Found>, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        if ctx.facts.screen_source.get(Consumer::Live).is_none() {
            return Vec::new();
        }
        match change {
            ScreenChange::Ready if self.machine.is_live() => {
                found.map(|found| self.swap(found, ctx)).unwrap_or_default()
            }
            ScreenChange::Ready => self.go(self.from, found, ctx),
            ScreenChange::Failed => self.not_playing(ctx),
            ScreenChange::Cancelled => self.cancel_wait(ctx),
            ScreenChange::Closed | ScreenChange::Stopped | ScreenChange::Missing if self.machine.is_idle() => {
                let mut notes = Vec::new();
                source::release_screen(ctx.facts, Consumer::Live, &mut notes);
                told(notes)
            }
            ScreenChange::Closed => self.machine_event(Event::WindowClosed, ctx),
            ScreenChange::Stopped => self.machine_event(Event::SharingStopped, ctx),
            ScreenChange::Minimized(minimized) => {
                let mut outs = self.event(Event::Minimized(minimized), None, ctx);
                outs.push(Out::Tell(Note::SourceChanged(Consumer::Live)));
                outs
            }
            ScreenChange::Missing | ScreenChange::Back | ScreenChange::Reopened => {
                vec![Out::Tell(Note::SourceChanged(Consumer::Live))]
            }
        }
    }

    /// The footer's next second on the live's own clock while live; every second while it starts or
    /// ends, so a sleep is noticed.
    fn next_status(&self, now: Instant) -> Option<Instant> {
        match self.machine.state() {
            State::Idle => None,
            State::Live(run) | State::Applying { run, .. } => {
                let seconds = now.saturating_duration_since(run.started).as_secs() + 1;
                Some(run.started + STATUS_EVERY * u32::try_from(seconds).unwrap_or(u32::MAX))
            }
            State::Starting { .. } | State::Ending => Some(now + STATUS_EVERY),
        }
    }
}

impl Logic for Live {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    /// The event, after a sleep of the PC since the last one; then `Ended` once the end is done;
    /// then, back to idle with nothing built, the sources held are let go.
    fn handle(&mut self, input: Input, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Input {
            event,
            suspended,
            found,
            tapdrop,
        } = input;
        let slept = suspended.saturating_sub(std::mem::replace(&mut self.suspended, suspended));
        if !self.machine.is_idle() && slept > SLEEP_LIMIT {
            log::info!("live: the PC slept {:.1} s", slept.as_secs_f64());
            self.later.push_back(Event::Sleep);
        }
        self.later.push_back(event);
        let mut outs = Vec::new();
        while let Some(event) = self.later.pop_front() {
            outs.extend(self.event(event, found.as_deref(), ctx));
            if self.later.is_empty() && self.settled() {
                self.later.push_back(Event::Ended);
            }
        }
        if self.machine.is_idle() && !self.built && self.holds && self.releasing.is_none() {
            self.releasing = Some(Release::All);
            self.source = None;
            outs.push(Out::Tell(Note::LiveReleasing(Release::All)));
        }
        // Read as it runs: a screen may turn to its other way after the start.
        // Before the reduced size's notice, which takes its place when both come.
        let (fps, unseen) = self.runs;
        // A window Windows limits by itself: the panel did not warn (source fixes FR-009).
        let unseen = unseen || !self.panel.warns_windows();
        if self.machine.is_live() && !self.capped_told && source::tells_cap(ctx.facts, Consumer::Live, fps, unseen) {
            self.capped_told = true;
            outs.push(Out::Tell(Note::ShowNotice(EventNotice::LiveCapped)));
        }
        if self.machine.is_live()
            && let Some(reduced) = self.reduced.take()
        {
            outs.push(Out::Tell(Note::ShowNotice(EventNotice::LiveReduced(reduced))));
        }
        self.status_at = self.next_status(ctx.now);
        outs.extend(self.show_starting(ctx));
        // A pipeline built again during a live (an Apply) starts its line's clock.
        let rebuilt = outs.iter().any(|out| matches!(out, Out::Do(Command::Build { .. })));
        let elapsed = self.machine.status(ctx.now).map(|status| status.elapsed);
        outs.extend(
            self.stats
                .follow(ctx.now, elapsed, tapdrop, rebuilt)
                .map(|ask| Out::Do(Command::Stats(ask))),
        );
        outs
    }

    /// The start's limit, the quit's, the footer's next second and the `[live]` line.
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
        facts.live = Published {
            machine: self.machine.clone(),
            mixed: self.mixed.clone(),
            window: self.panel.window,
            window_audio: self.panel.window_audio.clone(),
        };
    }

    fn quit_ready(&self) -> bool {
        self.quit
    }
}

/// A live output below its source (FR-010, research R10): made in the live's pipeline, the
/// device keeping its mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lower {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// The live's output for a device running in `running` (FR-010): the chosen height when below the
/// running one, the width keeping the device's aspect, both even (the recording's `narrowed`
/// rule); the chosen rate when below the running one. None when it is the running mode itself:
/// the live never scales up.
pub fn lower_output(running: &capture::Mode, resolution: Option<u32>, fps: Option<u32>) -> Option<Lower> {
    let source = crate::features::recording::logic::screen_video(
        running.width,
        running.height,
        panel::whole_fps(running),
        record::pipeline::InputMemory::System,
    );
    lower_video(&source, resolution, fps)
}

/// The live's output for a screen or window whose session hands over `source` (research R10,
/// R12): the same rule as [`lower_output`]. A session the live opened is already at the chosen
/// size (none then); one the recording opened at another size is scaled with borders in the
/// live's pipeline, never up.
pub fn lower_video(source: &SourceVideo, resolution: Option<u32>, fps: Option<u32>) -> Option<Lower> {
    let out = crate::features::recording::logic::narrowed(*source, resolution, fps);
    let lower = Lower {
        width: out.width,
        height: out.height,
        fps: out.fps,
    };
    let same = (lower.width, lower.height, lower.fps) == (source.width, source.height, source.fps);
    (!same).then_some(lower)
}

/// The mode a device outside the preview opens in for the live (FR-010): the smallest of its modes
/// at least as tall as the chosen height and at least as fast as the chosen rate (none chosen: the
/// largest), else its largest. A device that says its format now opens in it, whatever is chosen
/// (compatibility FR-011): the live's pipeline makes it smaller.
pub fn open_mode(device: &capture::Device, resolution: Option<u32>, fps: Option<u32>) -> Option<capture::Mode> {
    if let Some(now) = panel::current_mode(device) {
        return Some(now.clone());
    }
    let largest = panel::largest_mode(device)?;
    let height = resolution.unwrap_or(largest.height);
    let rate = fps.unwrap_or_else(|| panel::whole_fps(largest));
    capture::mode::for_automatic(&device.modes)
        .into_iter()
        .filter(|m| m.height >= height && panel::whole_fps(m) >= rate)
        .min_by(|a, b| {
            (a.height, a.width)
                .cmp(&(b.height, b.width))
                .then(a.fps_f64().total_cmp(&b.fps_f64()))
        })
        .or(Some(largest))
        .cloned()
}

/// The live's audio sources (FR-009), in mix order: System when on (every app but the excluded
/// ones and those with a source of their own), then the list: inputs and apps. `live` is the
/// settings in effect (`panel::live_in_effect`: a picked window's list).
pub fn live_sources(live: &settings::Live) -> impl Iterator<Item = Recorded<'_>> {
    live.system
        .then_some(Recorded::System)
        .into_iter()
        .chain(live.sources.iter().map(Recorded::Source))
}

/// A source of the running mix, as a volume change finds it (FR-009): System, or a list entry by
/// kind and id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mixed {
    System,
    Source(settings::AudioSourceKind, String),
}

/// The sources of [`live_sources`], kept while the pipeline runs: the list may change before
/// Apply, a volume still reaches its source.
pub fn mixed(live: &settings::Live) -> Vec<Mixed> {
    live_sources(live)
        .map(|recorded| match recorded {
            Recorded::System => Mixed::System,
            Recorded::Source(source) => Mixed::Source(source.kind, source.id.clone()),
        })
        .collect()
}

/// The mix's tracks of [`live_sources`], at their volumes; System and the apps summed from parts
/// as the recording's (`Recorded::parts`).
pub fn live_tracks(live: &settings::Live) -> Vec<Track> {
    live_sources(live)
        .map(|recorded| {
            let (title, volume) = match recorded {
                Recorded::System => (
                    crate::features::recording::logic::SYSTEM_TITLE.to_string(),
                    live.system_volume,
                ),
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

/// The apps the live's System leaves out (FR-009): `live.exclude`, then the apps with a source of
/// their own in the live, each once (the recording's rule, its FR-019).
pub fn live_exclude(live: &settings::Live) -> Vec<String> {
    crate::features::recording::logic::exclude_keys(&live.exclude, &live.sources)
}

/// The output `source` and `lower` ask for, when the encoder or the viewers do not take its size
/// (compatibility FR-002).
fn reduced(source: &SourceVideo, lower: Option<Lower>, encoder: &Encoder) -> Option<Reduced> {
    let chosen = lower.map_or((source.width, source.height), |l| (l.width, l.height));
    Reduced::of(chosen, encoder, true)
}

/// The live pipeline's plan (contracts/live.md "crates/record additions"): the source's size and
/// rate, or `lower`'s with the source's size as the input's (scaled with borders, research R10),
/// one mixed AAC track at 128 kb/s, the low-delay encoder settings, and the muxer's bytes into
/// `on_bytes` (the server's input). `bitrate_mbps` is `live.bitrate`: none is automatic for the
/// output's height and rate (research R10). `sources` are the mix's inputs, in order.
pub fn plan(
    source: &SourceVideo,
    lower: Option<Lower>,
    encoder: Encoder,
    bitrate_mbps: Option<u32>,
    sources: Vec<Track>,
    on_bytes: OnBytes,
) -> Plan {
    let (width, height, fps) = lower.map_or((source.width, source.height, source.fps), |l| {
        (l.width, l.height, l.fps)
    });
    let chosen = (width, height);
    let (width, height) = reduced(source, lower, &encoder).map_or(chosen, |reduced| reduced.size);
    if (width, height) != chosen {
        log::info!(
            "live: reduced from {}x{} to {width}x{height}: the limit of {} is {}x{}, a live's 4096x2304 in area",
            chosen.0,
            chosen.1,
            encoder.element,
            encoder.limit.0,
            encoder.limit.1
        );
    }
    let bitrate_kbps = match bitrate_mbps {
        Some(mbps) => mbps.saturating_mul(1000),
        None => record::bitrate::live_auto_kbps(height, fps),
    };
    let input_size = (width, height) != (source.width, source.height);
    Plan {
        output: Output::Stream { on_bytes },
        tracks: Tracks::MixOnly,
        audio_kbps: LIVE_AUDIO_KBPS,
        width,
        height,
        fps,
        input_size: input_size.then_some((source.width, source.height)),
        input_format: source.format,
        input_memory: source.memory,
        input_range: source.range,
        input_matrix: source.matrix,
        encoder,
        bitrate_kbps,
        live: true,
        sources,
    }
}

/// One join sound per viewer added, one leave sound per viewer removed (FR-025a).
fn viewer_sounds(before: u32, after: u32) -> impl Iterator<Item = Step> {
    let (sound, count) = if after >= before {
        (Sound::ViewerIn, after - before)
    } else {
        (Sound::ViewerOut, before - after)
    };
    std::iter::repeat_n(Step::PlaySound(sound), count as usize)
}

/// The app's look as the page shows it at the live's (re)start (FR-026): the preview's video
/// background (F56), watermark (F57) and shadow (F58); the page applies them in the viewer's own
/// theme.
pub fn look(preview: &settings::Preview) -> Look {
    Look {
        background: match preview.background {
            settings::Background::Theme => server::Background::Theme,
            settings::Background::Black => server::Background::Black,
        },
        watermark: preview.watermark,
        shadow: match preview.shadow {
            settings::Shadow::Always => server::Shadow::Always,
            settings::Shadow::Ambient => server::Shadow::Ambient,
            settings::Shadow::Off => server::Shadow::Off,
        },
    }
}

/// The live bubble's main text (FR-038): the time (`00:12:34`), or the viewers (`2`) for Viewers.
/// Time and viewers sends the time here and the viewers apart ([`Status::viewers`]): the bubble
/// draws `00:12:34 · <eye> 2`. With the LIVE tag alone the bubble hides its text, and the time is
/// still sent: the bubble shows while its text is not empty, and the time is its accessible label.
pub fn bubble_text(display: settings::LiveDisplay, status: Status) -> String {
    match display {
        settings::LiveDisplay::Viewers => status.viewers.to_string(),
        _ => crate::features::recording::logic::elapsed_text(status.elapsed),
    }
}

/// The live bubble's display at this row of its menu (after the header): Time 0, Viewers 1,
/// Time and viewers 2, LIVE only 3; another index is the default.
pub fn bubble_display(index: i32) -> settings::LiveDisplay {
    match index {
        0 => settings::LiveDisplay::Time,
        1 => settings::LiveDisplay::Viewers,
        3 => settings::LiveDisplay::Live,
        _ => settings::LiveDisplay::TimeViewers,
    }
}

/// The menu row of a display, as [`bubble_display`] reads it.
pub fn bubble_index(display: settings::LiveDisplay) -> i32 {
    match display {
        settings::LiveDisplay::Time => 0,
        settings::LiveDisplay::Viewers => 1,
        settings::LiveDisplay::TimeViewers => 2,
        settings::LiveDisplay::Live => 3,
    }
}

/// The name of a state, for the log.
fn name(state: &State) -> &'static str {
    match state {
        State::Idle => "idle",
        State::Starting { .. } => "starting",
        State::Live(_) => "live",
        State::Applying { .. } => "applying",
        State::Ending => "ending",
    }
}

/// A start that did not become a live: what it started is stopped (no sound: nothing was live),
/// then its notice, if any.
fn refused(bound: bool, refusal: Option<Refusal>) -> Vec<Step> {
    use Step as C;
    let mut commands = if bound {
        vec![C::StopServer, C::RemoveOpenings, C::Release]
    } else {
        vec![]
    };
    commands.extend(refusal.map(C::Refuse));
    commands.push(C::ShowStatus);
    commands
}

/// The end of a live (FR-020, FR-035): the stop sound, "Live ended" when it ended by itself,
/// then the server, the openings, the pipeline and the sources; `Ended` follows.
fn end(reason: Option<Reason>) -> (State, Vec<Step>) {
    use Step as C;
    let mut commands = vec![C::PlaySound(Sound::LiveStop)];
    commands.extend(reason.map(C::ShowEnded));
    commands.extend([C::StopServer, C::RemoveOpenings, C::Release, C::ShowStatus]);
    (State::Ending, commands)
}

#[cfg(test)]
pub(crate) use tests::feature_live;

#[cfg(test)]
mod tests {
    use super::*;

    use Step as C;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    const TEARDOWN: [Step; 3] = [C::StopServer, C::RemoveOpenings, C::Release];

    const APPLY: Event = Event::Apply {
        changed: true,
        source: true,
    };

    const RESTART: [Step; 4] = [C::RestartServer, C::DropPipeline, C::SwapSources, C::ShowStatus];

    fn go(from: GoFrom) -> Event {
        Event::GoLive { from, source: true }
    }

    /// A machine starting since `at`, the server bound.
    fn starting(at: Instant) -> Machine {
        let mut machine = Machine::new();
        machine.handle(go(GoFrom::Panel), at);
        machine.handle(Event::Bound(Ok(())), at);
        assert!(machine.is_starting());
        machine
    }

    /// A machine live since `at`.
    fn live(at: Instant) -> Machine {
        let mut machine = starting(at);
        machine.handle(Event::Serving, at);
        assert!(machine.is_live());
        machine
    }

    fn ended(reason: Option<Reason>) -> Vec<Step> {
        let mut commands = vec![C::PlaySound(Sound::LiveStop)];
        commands.extend(reason.map(C::ShowEnded));
        commands.extend(TEARDOWN);
        commands.push(C::ShowStatus);
        commands
    }

    #[test]
    fn go_live_without_a_source_is_refused() {
        let mut machine = Machine::new();
        let commands = machine.handle(
            Event::GoLive {
                from: GoFrom::Panel,
                source: false,
            },
            Instant::now(),
        );
        assert_eq!(commands, [C::Refuse(Refusal::NoSource)]);
        assert!(machine.is_idle());
    }

    #[test]
    fn go_live_binds_first_then_starts_the_rest_together() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(machine.handle(go(GoFrom::Popover), at), [C::StartServer, C::ShowStatus]);
        assert_eq!(
            machine.state(),
            &State::Starting {
                from: GoFrom::Popover,
                since: at,
                bound: false
            }
        );
        assert_eq!(
            machine.handle(Event::Bound(Ok(())), at),
            [C::BuildPipeline, C::OpenSources, C::OpenRouter]
        );
        assert!(machine.is_starting());
        assert_eq!(machine.status(at), None);
    }

    #[test]
    fn a_refused_bind_ends_the_start_without_sound() {
        for (error, refusal) in [
            (BindError::InUse, Refusal::PortInUse),
            (BindError::Refused("reserved".into()), Refusal::PortRefused),
        ] {
            let mut machine = Machine::new();
            let at = Instant::now();
            machine.handle(go(GoFrom::Panel), at);
            let commands = machine.handle(Event::Bound(Err(error.into())), at);
            assert_eq!(commands, [C::Refuse(refusal), C::ShowStatus]);
            assert!(machine.is_idle());
        }
    }

    /// US3 #3: a port another program really holds, through the bind the app makes. The holder is on
    /// the loopback and the bind fails, so nothing opens to the network.
    #[test]
    fn a_port_another_program_holds_refuses_go_live() {
        let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = holder.local_addr().unwrap().port();
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(machine.handle(go(GoFrom::Panel), at), [C::StartServer, C::ShowStatus]);
        let error = platform::net::listen(port).unwrap_err();
        let commands = machine.handle(Event::Bound(Err(BindError::from(error).into())), at);
        // No sound, the panel left open and nothing to release; the notice leads to the Port row.
        assert_eq!(commands, [C::Refuse(Refusal::PortInUse), C::ShowStatus]);
        assert_eq!(Refusal::PortInUse.action(), Some(Action::Settings));
        // The next Go live asks for the port again.
        assert!(machine.is_idle());
        assert_eq!(machine.handle(go(GoFrom::Panel), at), [C::StartServer, C::ShowStatus]);
    }

    #[test]
    fn a_server_that_does_not_start_ends_the_start_with_its_reason() {
        let at = Instant::now();
        let mut machine = Machine::new();
        machine.handle(go(GoFrom::Panel), at);
        let refusal = Refusal::Other("no thread".into());
        assert_eq!(
            machine.handle(Event::Bound(Err(refusal.clone())), at),
            [C::Refuse(refusal), C::ShowStatus]
        );
        assert!(machine.is_idle());
    }

    #[test]
    fn the_first_key_chunk_begins_the_live() {
        let at = Instant::now();
        let mut machine = starting(at);
        let commands = machine.handle(Event::Serving, at + secs(1));
        assert_eq!(commands, [C::PlaySound(Sound::LiveStart), C::ClosePanel, C::ShowStatus]);
        assert_eq!(
            machine.state(),
            &State::Live(Run {
                started: at + secs(1),
                viewers: 0,
                quiet_until: None,
            })
        );
    }

    #[test]
    fn a_start_without_a_key_chunk_fails_at_its_limit() {
        let at = Instant::now();
        let mut machine = starting(at);
        assert_eq!(machine.handle(Event::Tick, at + secs(4)), []);
        assert!(machine.is_starting());
        let mut expected = TEARDOWN.to_vec();
        expected.extend([C::Refuse(Refusal::EncoderFailed), C::ShowStatus]);
        assert_eq!(machine.handle(Event::Tick, at + START_LIMIT), expected);
        assert!(machine.is_idle());
    }

    #[test]
    fn failures_while_starting_are_refusals_with_their_notice() {
        let cases = [
            (Event::EncoderFailed, Refusal::EncoderFailed),
            (Event::WindowClosed, Refusal::NoSource),
            (
                Event::SourceError("device lost".into()),
                Refusal::Other("device lost".into()),
            ),
        ];
        for (event, refusal) in cases {
            let at = Instant::now();
            let mut machine = starting(at);
            let mut expected = TEARDOWN.to_vec();
            expected.extend([C::Refuse(refusal), C::ShowStatus]);
            assert_eq!(machine.handle(event, at), expected);
            assert!(machine.is_idle());
        }
    }

    #[test]
    fn the_key_stop_sharing_or_sleep_cancel_a_start_silently() {
        let events = [
            go(GoFrom::Hotkey),
            Event::Stop(StopFrom::Button),
            Event::SharingStopped,
            Event::Sleep,
        ];
        for event in events {
            let at = Instant::now();
            let mut machine = starting(at);
            let mut expected = TEARDOWN.to_vec();
            expected.push(C::ShowStatus);
            assert_eq!(machine.handle(event, at), expected);
            assert!(machine.is_idle());
        }
        // Before the bind's answer nothing was started.
        let mut machine = Machine::new();
        machine.handle(go(GoFrom::Panel), Instant::now());
        assert_eq!(machine.handle(go(GoFrom::Hotkey), Instant::now()), [C::ShowStatus]);
        assert!(machine.is_idle());
    }

    #[test]
    fn go_live_from_the_panel_or_popover_does_nothing_while_starting() {
        let at = Instant::now();
        let mut machine = starting(at);
        assert_eq!(machine.handle(go(GoFrom::Panel), at), []);
        assert_eq!(machine.handle(go(GoFrom::Popover), at), []);
        assert!(machine.is_starting());
    }

    #[test]
    fn viewers_and_ticks_show_the_status() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(Event::Viewers(2), at + secs(3));
        assert_eq!(machine.handle(Event::Tick, at + secs(5)), [C::ShowStatus]);
        assert_eq!(
            machine.status(at + secs(3725)),
            Some(Status {
                elapsed: secs(3725),
                viewers: 2
            })
        );
        assert_eq!(crate::features::recording::logic::elapsed_text(secs(3725)), "01:02:05");
    }

    #[test]
    fn apply_keeps_the_time_and_the_viewers() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(Event::Viewers(3), at);
        assert_eq!(machine.handle(APPLY, at + secs(10)), RESTART);
        assert!(machine.is_live());
        assert_eq!(machine.handle(Event::Viewers(1), at + secs(11)), [C::ShowStatus]);
        assert_eq!(
            machine.handle(Event::SourcesReady, at + secs(11)),
            [C::BuildPipeline, C::OpenSources]
        );
        // The new run's first key chunk: no sound, the panel stays.
        assert_eq!(machine.handle(Event::Serving, at + secs(12)), [C::ShowStatus]);
        assert_eq!(
            machine.state(),
            &State::Live(Run {
                started: at,
                viewers: 1,
                quiet_until: Some(at + secs(12) + QUIET_AFTER_APPLY),
            })
        );
    }

    #[test]
    fn apply_without_a_change_or_a_source_restarts_nothing() {
        let at = Instant::now();
        let mut machine = live(at);
        let before = machine.state().clone();
        let apply = |changed, source| Event::Apply { changed, source };
        assert_eq!(machine.handle(apply(false, true), at), []);
        assert_eq!(machine.handle(apply(false, false), at), []);
        assert_eq!(machine.handle(apply(true, false), at), [C::Refuse(Refusal::NoSource)]);
        assert_eq!(machine.state(), &before);
        // Not live: nothing to apply.
        assert_eq!(Machine::new().handle(APPLY, at), []);
        assert_eq!(starting(at).handle(APPLY, at), []);
        // A second Apply while applying waits for the first.
        machine.handle(APPLY, at);
        assert_eq!(machine.handle(APPLY, at), []);
    }

    #[test]
    fn an_apply_that_serves_nothing_ends_the_live() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(APPLY, at);
        // The sources have their own limit (the streamer's wait).
        assert_eq!(machine.handle(Event::Tick, at + secs(6)), [C::ShowStatus]);
        machine.handle(Event::SourcesReady, at + secs(6));
        assert_eq!(machine.handle(Event::SourcesReady, at + secs(7)), []);
        assert_eq!(machine.handle(Event::Tick, at + secs(10)), [C::ShowStatus]);
        assert_eq!(
            machine.handle(Event::Tick, at + secs(11)),
            ended(Some(Reason::EncoderFailed))
        );
    }

    fn source(kind: settings::AudioSourceKind, id: &str) -> settings::AudioSource {
        settings::AudioSource {
            kind,
            id: id.into(),
            name: id.to_uppercase(),
            volume: 100,
        }
    }

    /// A live of the preview's device "card" at 1080p60, with a microphone, an app and an excluded
    /// app.
    fn choices() -> Choices {
        use settings::AudioSourceKind::{App, Input};
        Choices {
            live: settings::Live {
                exclude: vec!["discord".into()],
                sources: vec![source(Input, "mic"), source(App, "game")],
                ..settings::Live::default()
            },
            streamed: Streamed::Device(Some("card".into())),
            native: Native { height: 1080, fps: 60 },
        }
    }

    const NONE: Pending = [false; 4];
    const SOURCE: Pending = [true, false, false, false];
    const AUDIO: Pending = [false, true, false, false];
    const QUALITY: Pending = [false, false, true, false];
    const ACCESS: Pending = [false, false, false, true];

    /// What is pending once `edit` changed the saved settings of [`choices`].
    fn pending_after(edit: impl FnOnce(&mut settings::Live)) -> Pending {
        let mut saved = choices();
        edit(&mut saved.live);
        pending(&saved, &choices())
    }

    #[test]
    fn another_source_is_pending_until_changed_back() {
        let applied = choices();
        let chosen = |edit: &dyn Fn(&mut settings::Live), window, preview, portal| {
            let mut saved = choices();
            edit(&mut saved.live);
            saved.streamed = Streamed::chosen(&saved.live, window, preview, portal);
            saved
        };
        let screen = |live: &mut settings::Live| {
            live.source = settings::RecordSource::Screen;
            live.screen = "screen-1".into();
            live.portal_token = "token-1".into();
        };
        let card = Some("card");
        assert_eq!(pending(&chosen(&|_| {}, None, card, false), &applied), NONE);
        assert_eq!(pending(&chosen(&screen, None, card, false), &applied), SOURCE);
        assert_eq!(pending(&chosen(&screen, None, card, true), &applied), SOURCE);
        assert_eq!(pending(&chosen(&|_| {}, Some(5), card, false), &applied), SOURCE);
        // The same device by its id; another one; the preview moved to another device.
        assert_eq!(
            pending(
                &chosen(&|l| l.device = "card".into(), None, Some("cam"), false),
                &applied
            ),
            NONE
        );
        assert_eq!(
            pending(&chosen(&|l| l.device = "cam".into(), None, card, false), &applied),
            SOURCE
        );
        assert_eq!(pending(&chosen(&|_| {}, None, Some("cam"), false), &applied), SOURCE);
        // The preview's device unplugged: nothing new was chosen.
        assert_eq!(pending(&chosen(&|_| {}, None, None, false), &applied), NONE);
        // Settings of the other kinds, kept while a device streams.
        let others = |live: &mut settings::Live| {
            live.screen = "screen-2".into();
            live.portal_token = "token-2".into();
            live.title_bar = true;
        };
        assert_eq!(pending(&chosen(&others, None, card, false), &applied), NONE);
        // A running window: its title bar counts, another window too.
        let window = chosen(&|_| {}, Some(5), card, false);
        assert_eq!(
            pending(&chosen(&|l| l.title_bar = true, Some(5), card, false), &window),
            SOURCE
        );
        assert_eq!(pending(&chosen(&|_| {}, Some(6), card, false), &window), SOURCE);
        assert_eq!(pending(&chosen(&|_| {}, Some(5), card, false), &window), NONE);
        // A running cast: another pick is another token.
        let cast = chosen(&screen, None, card, true);
        let repicked = |live: &mut settings::Live| {
            screen(live);
            live.portal_token = "token-2".into();
        };
        assert_eq!(pending(&chosen(&repicked, None, card, true), &cast), SOURCE);
    }

    #[test]
    fn the_audio_list_is_pending_but_not_its_volumes_or_order() {
        use settings::AudioSourceKind::{App, Input};
        assert_eq!(pending_after(|l| l.system = false), AUDIO);
        assert_eq!(pending_after(|l| l.exclude.push("spotify".into())), AUDIO);
        assert_eq!(pending_after(|l| l.sources.push(source(Input, "card"))), AUDIO);
        assert_eq!(pending_after(|l| drop(l.sources.pop())), AUDIO);
        // The same id as another kind of source.
        assert_eq!(pending_after(|l| l.sources[0] = source(App, "mic")), AUDIO);
        assert_eq!(
            pending_after(|l| {
                l.system_volume = 10;
                l.sources[0].volume = 20;
                l.sources[0].name = "renamed".into();
                l.sources.reverse();
            }),
            NONE
        );
        // An app with a source of its own is out of System already.
        assert_eq!(pending_after(|l| l.exclude.push("game".into())), NONE);
        // System off on both sides: its exclusions change nothing.
        let mut applied = choices();
        applied.live.system = false;
        let mut saved = applied.clone();
        saved.live.exclude.clear();
        assert_eq!(pending(&saved, &applied), NONE);
        // Removed and added again.
        assert_eq!(
            pending_after(|l| {
                let removed = l.sources.remove(0);
                l.sources.push(removed);
            }),
            NONE
        );
    }

    #[test]
    fn quality_is_pending_when_the_output_differs() {
        assert_eq!(pending_after(|l| l.resolution = Some(720)), QUALITY);
        assert_eq!(pending_after(|l| l.fps = Some(30)), QUALITY);
        assert_eq!(pending_after(|l| l.bitrate = Some(12)), QUALITY);
        // Not below the source: the same output.
        assert_eq!(pending_after(|l| l.resolution = Some(1080)), NONE);
        assert_eq!(pending_after(|l| l.resolution = Some(1440)), NONE);
        assert_eq!(pending_after(|l| l.fps = Some(60)), NONE);
        // Automatic gives 6 Mbps at 1080p60.
        assert_eq!(pending_after(|l| l.bitrate = Some(6)), NONE);
        // Another source alone lights Source, whatever its size.
        let mut saved = choices();
        saved.streamed = Streamed::Screen("screen-1".into());
        saved.native = Native { height: 2160, fps: 144 };
        assert_eq!(pending(&saved, &choices()), SOURCE);
        // The source's size not known (a cast): each choice counts.
        let mut applied = choices();
        applied.native = Native { height: 0, fps: 0 };
        let mut saved = applied.clone();
        saved.live.resolution = Some(1440);
        assert_eq!(pending(&saved, &applied), QUALITY);
    }

    #[test]
    fn access_is_pending_for_the_password_alone() {
        assert_eq!(pending_after(|l| l.password = "secret".into()), ACCESS);
        assert_eq!(
            pending_after(|l| {
                l.viewer_limit = 2;
                l.link = settings::LiveLink::Local;
                l.category = settings::LiveCategory::Access;
                l.paired_added = true;
            }),
            NONE
        );
    }

    #[test]
    fn pending_changes_last_until_applied_or_the_end() {
        let at = Instant::now();
        let mut saved = choices();
        saved.live.password = "secret".into();
        saved.live.resolution = Some(720);
        let both = [false, false, true, true];

        let mut machine = starting(at);
        machine.set_applied(choices());
        // Still starting: no Apply in the footer yet.
        assert_eq!(machine.pending(&saved), NONE);
        machine.handle(Event::Serving, at);
        assert_eq!(machine.pending(&choices()), NONE);
        assert_eq!(machine.pending(&saved), both);

        machine.handle(APPLY, at);
        assert_eq!(machine.pending(&saved), NONE);
        machine.handle(Event::SourcesReady, at);
        machine.set_applied(saved.clone());
        // Changed again before the live is back: shown once it is.
        assert_eq!(machine.pending(&choices()), NONE);
        machine.handle(Event::Serving, at);
        assert_eq!(machine.pending(&saved), NONE);
        // Back to the first choices: pending again.
        assert_eq!(machine.pending(&choices()), both);

        machine.handle(Event::Stop(StopFrom::Button), at);
        assert_eq!(machine.pending(&choices()), NONE);
        assert_eq!(machine.applied, None);
    }

    #[test]
    fn the_streamed_screen_is_known_by_its_path_until_the_end() {
        let at = Instant::now();
        let mut machine = live(at);
        assert!(!machine.streams_screen("a"));
        let mut screen = choices();
        screen.streamed = Streamed::Screen("a".into());
        machine.set_applied(screen);
        assert!(machine.streams_screen("a"));
        assert!(!machine.streams_screen("b"));
        machine.handle(Event::Stop(StopFrom::Button), at);
        assert!(!machine.streams_screen("a"));
    }

    #[test]
    fn a_volume_is_applied_at_once() {
        use settings::AudioSourceKind::{App, Input};
        let mut machine = live(Instant::now());
        machine.set_applied(choices());
        machine.volume_applied(&Mixed::System, 30);
        machine.volume_applied(&Mixed::Source(Input, "mic".into()), 40);
        // Not in the running mix.
        machine.volume_applied(&Mixed::Source(App, "mic".into()), 50);
        let applied = machine.applied.as_ref().expect("applied");
        assert_eq!(applied.live.system_volume, 30);
        let volumes: Vec<_> = applied.live.sources.iter().map(|s| s.volume).collect();
        assert_eq!(volumes, [40, 100]);
    }

    #[test]
    fn the_page_gets_the_preview_look() {
        let mut preview = settings::Preview::default();
        assert_eq!(look(&preview), Look::default());
        preview.background = settings::Background::Black;
        preview.watermark = false;
        for (shadow, expected) in [
            (settings::Shadow::Always, server::Shadow::Always),
            (settings::Shadow::Ambient, server::Shadow::Ambient),
            (settings::Shadow::Off, server::Shadow::Off),
        ] {
            preview.shadow = shadow;
            assert_eq!(
                look(&preview),
                Look {
                    background: server::Background::Black,
                    watermark: false,
                    shadow: expected,
                }
            );
        }
    }

    #[test]
    fn each_viewer_added_or_removed_plays_its_sound() {
        let at = Instant::now();
        let mut machine = live(at);
        let join = C::PlaySound(Sound::ViewerIn);
        let leave = C::PlaySound(Sound::ViewerOut);
        assert_eq!(machine.handle(Event::Viewers(1), at), [join.clone(), C::ShowStatus]);
        assert_eq!(
            machine.handle(Event::Viewers(3), at),
            [join.clone(), join.clone(), C::ShowStatus]
        );
        assert_eq!(machine.handle(Event::Viewers(3), at), [C::ShowStatus]);
        assert_eq!(
            machine.handle(Event::Viewers(0), at),
            [leave.clone(), leave.clone(), leave, C::ShowStatus]
        );
        assert_eq!(machine.handle(Event::Viewers(1), at), [join, C::ShowStatus]);
    }

    #[test]
    fn no_viewer_sound_during_an_apply_nor_ten_seconds_after_it() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(Event::Viewers(2), at);
        machine.handle(APPLY, at + secs(1));
        // The pages reconnect: the count drops and comes back silently.
        assert_eq!(machine.handle(Event::Viewers(0), at + secs(1)), [C::ShowStatus]);
        machine.handle(Event::Serving, at + secs(2));
        assert_eq!(machine.handle(Event::Viewers(1), at + secs(3)), [C::ShowStatus]);
        assert_eq!(machine.handle(Event::Viewers(2), at + secs(11)), [C::ShowStatus]);
        // From 10 s after the resume, sounds follow the count from where it stands.
        assert_eq!(
            machine.handle(Event::Viewers(3), at + secs(12)),
            [C::PlaySound(Sound::ViewerIn), C::ShowStatus]
        );
        assert_eq!(
            machine.handle(Event::Viewers(2), at + secs(13)),
            [C::PlaySound(Sound::ViewerOut), C::ShowStatus]
        );
    }

    #[test]
    fn stop_from_anywhere_ends_the_live_without_a_notice() {
        let events = [
            Event::Stop(StopFrom::Button),
            Event::Stop(StopFrom::Popover),
            Event::Stop(StopFrom::Tray),
            go(GoFrom::Hotkey),
        ];
        for event in events {
            let at = Instant::now();
            let mut machine = live(at);
            assert_eq!(machine.handle(event, at), ended(None));
            assert_eq!(machine.state(), &State::Ending);
            assert!(!machine.is_live());
            assert_eq!(machine.handle(Event::Ended, at), [C::ShowStatus]);
            assert!(machine.is_idle());
        }
    }

    #[test]
    fn a_live_that_ends_by_itself_names_the_reason() {
        let cases = [
            (Event::WindowClosed, Reason::WindowClosed),
            (Event::SharingStopped, Reason::SharingStopped),
            (Event::SourceError("gone".into()), Reason::SourceError),
            (Event::EncoderFailed, Reason::EncoderFailed),
            (Event::Sleep, Reason::Sleep),
        ];
        for (event, reason) in cases {
            for applying in [false, true] {
                let at = Instant::now();
                let mut machine = live(at);
                if applying {
                    machine.handle(APPLY, at);
                }
                assert_eq!(machine.handle(event.clone(), at), ended(Some(reason)));
                assert_eq!(machine.state(), &State::Ending);
            }
        }
    }

    #[test]
    fn what_a_sleep_broke_does_not_name_the_reason() {
        let at = Instant::now();
        for broken in [
            Event::EncoderFailed,
            Event::SourceError("gone".into()),
            go(GoFrom::Hotkey),
        ] {
            let mut machine = live(at);
            assert_eq!(machine.handle(Event::Sleep, at), ended(Some(Reason::Sleep)));
            assert_eq!(machine.handle(broken, at), []);
            assert_eq!(machine.state(), &State::Ending);
        }
    }

    #[test]
    fn nothing_starts_while_ending() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(Event::Stop(StopFrom::Button), at);
        assert_eq!(machine.handle(go(GoFrom::Panel), at), []);
        assert_eq!(machine.handle(go(GoFrom::Hotkey), at), []);
        assert_eq!(machine.handle(Event::Viewers(1), at), []);
        assert_eq!(machine.state(), &State::Ending);
    }

    #[test]
    fn the_tray_opens_the_panel_until_the_live_runs() {
        let mut machine = Machine::new();
        assert_eq!(
            machine.handle(Event::Stop(StopFrom::Tray), Instant::now()),
            [C::OpenPanel]
        );
        assert_eq!(machine.handle(Event::Stop(StopFrom::Button), Instant::now()), []);
        assert!(machine.is_idle());
        let at = Instant::now();
        let mut machine = starting(at);
        assert_eq!(machine.handle(Event::Stop(StopFrom::Tray), at), [C::OpenPanel]);
        assert!(machine.is_starting());
    }

    #[test]
    fn the_hotkey_starts_cancels_and_stops() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(machine.handle(go(GoFrom::Hotkey), at), [C::StartServer, C::ShowStatus]);
        machine.handle(Event::Bound(Ok(())), at);
        machine.handle(Event::Serving, at);
        assert!(machine.is_live());
        assert_eq!(machine.handle(go(GoFrom::Hotkey), at), ended(None));
    }

    #[test]
    fn quit_when_idle_or_before_the_bind_quits_at_once() {
        let mut machine = Machine::new();
        assert_eq!(machine.handle(Event::Quit, Instant::now()), [C::Quit]);
        let mut machine = Machine::new();
        machine.handle(go(GoFrom::Panel), Instant::now());
        assert_eq!(machine.handle(Event::Quit, Instant::now()), [C::ShowStatus, C::Quit]);
        assert!(machine.is_idle());
    }

    #[test]
    fn quit_while_live_ends_it_then_quits() {
        let at = Instant::now();
        let mut machine = live(at);
        assert_eq!(machine.handle(Event::Quit, at), ended(None));
        assert_eq!(machine.quit_by(), Some(at + QUIT_LIMIT));
        assert_eq!(machine.handle(Event::Ended, at + secs(1)), [C::ShowStatus, C::Quit]);
        assert_eq!(machine.quit_by(), None);
        assert!(machine.is_idle());
    }

    #[test]
    fn quit_while_starting_stops_what_started() {
        let at = Instant::now();
        let mut machine = starting(at);
        let mut expected = TEARDOWN.to_vec();
        expected.push(C::ShowStatus);
        assert_eq!(machine.handle(Event::Quit, at), expected);
        assert_eq!(machine.state(), &State::Ending);
        assert_eq!(machine.handle(Event::Ended, at), [C::ShowStatus, C::Quit]);
    }

    #[test]
    fn quit_does_not_wait_past_its_limit() {
        let at = Instant::now();
        let mut machine = live(at);
        machine.handle(Event::Stop(StopFrom::Button), at);
        // Quit while already ending: the limit starts now.
        assert_eq!(machine.handle(Event::Quit, at + secs(1)), []);
        assert_eq!(machine.handle(Event::Tick, at + secs(3)), []);
        assert_eq!(machine.handle(Event::Tick, at + secs(1) + QUIT_LIMIT), [C::Quit]);
        assert!(machine.is_idle());
        assert_eq!(machine.quit_by(), None);
    }

    #[test]
    fn the_start_limit_is_known_only_while_starting() {
        let at = Instant::now();
        let mut machine = Machine::new();
        assert_eq!(machine.start_by(), None);
        machine.handle(go(GoFrom::Panel), at);
        assert_eq!(machine.start_by(), Some(at + START_LIMIT));
        machine.handle(Event::Bound(Ok(())), at + secs(1));
        assert_eq!(machine.start_by(), Some(at + START_LIMIT));
        machine.handle(Event::Serving, at + secs(2));
        assert_eq!(machine.start_by(), None);
    }

    #[test]
    fn the_plan_streams_one_mix_with_the_live_settings() {
        use record::encoders::{Codec, Vendor};
        let source = SourceVideo {
            width: 1920,
            height: 1080,
            fps: 60,
            format: capture::PixelFormat::Nv12,
            range: capture::Range::Limited,
            matrix: Some(capture::Matrix::Bt601),
            memory: record::pipeline::InputMemory::System,
        };
        let encoder = Encoder::new(Codec::H264, "x264enc", Vendor::Software);
        let on_bytes: OnBytes = std::sync::Arc::new(|_: &[u8]| {});
        let auto = plan(&source, None, encoder.clone(), None, Vec::new(), on_bytes.clone());
        assert!(matches!(auto.output, Output::Stream { .. }));
        assert_eq!(auto.tracks, Tracks::MixOnly);
        assert_eq!(auto.audio_kbps, 128);
        assert!(auto.live);
        assert_eq!((auto.width, auto.height, auto.fps), (1920, 1080, 60));
        assert_eq!(auto.input_size, None);
        assert_eq!(auto.input_matrix, Some(capture::Matrix::Bt601));
        // Automatic: research R10's table, 1080p60 = 6 Mbps.
        assert_eq!(auto.bitrate_kbps, 6000);
        let set = plan(&source, None, encoder.clone(), Some(12), Vec::new(), on_bytes.clone());
        assert_eq!(set.bitrate_kbps, 12_000);

        // A lower size: the source's is the input's, scaled; automatic for 720p30.
        let lower = Lower {
            width: 1280,
            height: 720,
            fps: 30,
        };
        let scaled = plan(
            &source,
            Some(lower),
            encoder.clone(),
            None,
            Vec::new(),
            on_bytes.clone(),
        );
        assert_eq!((scaled.width, scaled.height, scaled.fps), (1280, 720, 30));
        assert_eq!(scaled.input_size, Some((1920, 1080)));
        assert_eq!(scaled.bitrate_kbps, 3000);
        // A lower rate only: nothing scaled, the feeder drops frames to it.
        let slower = Lower {
            width: 1920,
            height: 1080,
            fps: 30,
        };
        let slower = plan(&source, Some(slower), encoder, None, Vec::new(), on_bytes);
        assert_eq!((slower.fps, slower.input_size), (30, None));
        assert_eq!(slower.bitrate_kbps, 4500);
    }

    fn mode(width: u32, height: u32, fps: (i32, i32)) -> capture::Mode {
        capture::Mode {
            width,
            height,
            fps,
            format: capture::mode::Format::Nv12,
            manual_only: false,
        }
    }

    #[test]
    fn the_lower_output_never_scales_up_and_keeps_the_aspect() {
        let running = mode(1920, 1080, (60, 1));
        let lower = |resolution, fps| lower_output(&running, resolution, fps);
        assert_eq!(lower(None, None), None);
        assert_eq!(lower(Some(1080), Some(60)), None, "the running mode itself");
        assert_eq!(lower(Some(1440), Some(120)), None, "above it");
        assert_eq!(
            lower(Some(720), None),
            Some(Lower {
                width: 1280,
                height: 720,
                fps: 60
            })
        );
        assert_eq!(
            lower(None, Some(30)),
            Some(Lower {
                width: 1920,
                height: 1080,
                fps: 30
            })
        );
        // A 4:3 source keeps its aspect, even sizes.
        let square = mode(1440, 1080, (60, 1));
        assert_eq!(
            lower_output(&square, Some(480), Some(30)),
            Some(Lower {
                width: 640,
                height: 480,
                fps: 30
            })
        );
        // A 59.94 device at its own rate: nothing to lower.
        let ntsc = mode(1920, 1080, (60000, 1001));
        assert_eq!(lower_output(&ntsc, None, Some(60)), None);
    }

    #[test]
    fn a_window_streams_at_the_chosen_resolution_and_fps_keeping_its_aspect() {
        // The Notepad window of the T047 run: 1606x990 on a 144 Hz screen, live at 720p60.
        let window =
            crate::features::recording::logic::screen_video(1606, 990, 144, record::pipeline::InputMemory::D3d12);
        // The live opens the session at the narrowed size: its pipeline has nothing to lower.
        let opened = crate::features::recording::logic::narrowed(window, Some(720), Some(60));
        assert_eq!((opened.width, opened.height, opened.fps), (1168, 720, 60));
        assert_eq!(lower_video(&opened, Some(720), Some(60)), None);
        // Joined at the window's own size (the recording opened it): scaled in the live's
        // pipeline, width even and in the window's aspect.
        assert_eq!(
            lower_video(&window, Some(720), Some(60)),
            Some(Lower {
                width: 1168,
                height: 720,
                fps: 60
            })
        );
        // Native: the window as it is; a choice above it changes nothing.
        assert_eq!(lower_video(&window, None, None), None);
        assert_eq!(
            lower_video(&window, Some(1080), Some(120)),
            Some(Lower {
                width: 1606,
                height: 990,
                fps: 120
            })
        );
    }

    #[test]
    fn a_screen_session_at_another_size_is_scaled_in_the_live_never_up() {
        // The recording's session of a 1440p144 screen, opened at 1080p60 (research R12).
        let session =
            crate::features::recording::logic::screen_video(1920, 1080, 60, record::pipeline::InputMemory::D3d12);
        // Native is the session's size and rate: nothing above it.
        assert_eq!(lower_video(&session, None, None), None);
        assert_eq!(lower_video(&session, Some(1440), Some(120)), None);
        let lower = lower_video(&session, Some(720), Some(30)).unwrap();
        assert_eq!(
            lower,
            Lower {
                width: 1280,
                height: 720,
                fps: 30
            }
        );
        // The plan takes the session's size as its input, scaled with borders (d3d12convert).
        let encoder = Encoder::new(
            record::encoders::Codec::H264,
            "nvh264enc",
            record::encoders::Vendor::Nvidia,
        );
        let on_bytes: OnBytes = std::sync::Arc::new(|_: &[u8]| {});
        let plan = plan(&session, Some(lower), encoder, None, Vec::new(), on_bytes);
        assert_eq!((plan.width, plan.height, plan.fps), (1280, 720, 30));
        assert_eq!(plan.input_size, Some((1920, 1080)));
        assert_eq!(plan.input_memory, record::pipeline::InputMemory::D3d12);
    }

    #[test]
    fn a_device_outside_the_preview_opens_the_smallest_mode_that_gives_the_choice() {
        let modes = [
            mode(3840, 2160, (30, 1)),
            mode(1920, 1080, (60, 1)),
            mode(1920, 1080, (30, 1)),
            mode(1280, 720, (60000, 1001)),
            mode(1280, 720, (120, 1)),
            mode(640, 480, (30, 1)),
        ];
        let mut card = capture::Device::described("card", "Card", modes.to_vec());
        let open = |resolution, fps| open_mode(&card, resolution, fps).map(|m| m.text());
        // Nothing chosen: the largest.
        assert_eq!(open(None, None).as_deref(), Some("3840x2160@30"));
        assert_eq!(open(Some(720), Some(60)).as_deref(), Some("1280x720@59.94"));
        assert_eq!(open(Some(720), Some(120)).as_deref(), Some("1280x720@120"));
        assert_eq!(open(Some(1080), Some(30)).as_deref(), Some("1920x1080@30"));
        assert_eq!(open(Some(480), None).as_deref(), Some("640x480@30"));
        // None gives it: the largest.
        assert_eq!(open(Some(1440), Some(60)).as_deref(), Some("3840x2160@30"));
        assert_eq!(
            open_mode(&capture::Device::described("none", "None", Vec::new()), None, None),
            None
        );
        // A size only for a choice by hand is left out (compatibility FR-012).
        card.modes.push(capture::Mode {
            manual_only: true,
            ..mode(16384, 8640, (30, 1))
        });
        for (resolution, fps) in [(None, None), (Some(1440), Some(60))] {
            assert_eq!(open_mode(&card, resolution, fps).unwrap().text(), "3840x2160@30");
        }
        // The older Windows interface's camera: the format it has now (compatibility FR-011).
        card.signal = Some(capture::mode::Signal {
            width: 1280,
            height: 720,
            fps: (120, 1),
        });
        for (resolution, fps) in [(None, None), (Some(480), Some(30)), (Some(1080), None)] {
            assert_eq!(open_mode(&card, resolution, fps).unwrap().text(), "1280x720@120");
        }
        assert_eq!(panel::largest_mode(&card).unwrap().text(), "1280x720@120");
    }

    #[test]
    fn the_live_mixes_system_its_inputs_and_apps_at_their_volumes() {
        use settings::{AudioSource, AudioSourceKind};
        let source = |kind, id: &str, volume| AudioSource {
            kind,
            id: id.into(),
            name: id.to_uppercase(),
            volume,
        };
        let mut live = settings::Live {
            system: true,
            system_volume: 70,
            exclude: vec!["discord".into(), "game".into()],
            sources: vec![
                source(AudioSourceKind::Input, "card", 100),
                source(AudioSourceKind::App, "game", 80),
                source(AudioSourceKind::Input, "mic", 50),
            ],
            ..settings::Live::default()
        };
        assert_eq!(
            mixed(&live),
            [
                Mixed::System,
                Mixed::Source(AudioSourceKind::Input, "card".into()),
                Mixed::Source(AudioSourceKind::App, "game".into()),
                Mixed::Source(AudioSourceKind::Input, "mic".into()),
            ]
        );
        let tracks = live_tracks(&live);
        let summary: Vec<_> = tracks.iter().map(|t| (t.title.as_str(), t.volume, t.parts)).collect();
        assert_eq!(
            summary,
            [
                (
                    crate::features::recording::logic::SYSTEM_TITLE,
                    0.7,
                    platform::audio::SYSTEM_IN_PARTS
                ),
                ("CARD", 1.0, false),
                ("GAME", 0.8, true),
                ("MIC", 0.5, false),
            ]
        );
        // System leaves out the excluded apps and those with a source of their own, each once.
        assert_eq!(live_exclude(&live), ["discord", "game"]);
        // System off: the list alone.
        live.system = false;
        assert_eq!(live_tracks(&live).len(), 3);
        assert_eq!(mixed(&live)[0], Mixed::Source(AudioSourceKind::Input, "card".into()));
        let silent = settings::Live {
            system: false,
            ..settings::Live::default()
        };
        assert!(live_tracks(&silent).is_empty());
    }

    // The feature around the machine (code structure T038).

    type Outs = Vec<Out<Command, Edit>>;

    /// What a test's `handle` reads: the streaming settings' defaults (UPnP on) and the live's
    /// encoder in the shared table.
    fn on_at(live: &mut Live, event: Event, now: Instant, suspended: Duration) -> Outs {
        use record::encoders::{Codec, Vendor};
        let settings = settings::Settings::default();
        let mut facts = Facts::default();
        facts.recording.live_encoder = Some(Encoder::new(Codec::H264, "x264enc", Vendor::Software));
        let ctx = Ctx {
            now,
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        quiet(live.handle(
            Input {
                event,
                suspended,
                found: None,
                tapdrop: None,
            },
            &ctx,
        ))
    }

    /// The outs without "Starting…", the port's lock and the `[live]` line's asks, which have their
    /// own tests.
    fn quiet(outs: Outs) -> Outs {
        outs.into_iter()
            .filter(|out| !matches!(out, Out::Do(Command::ShowStarting { .. } | Command::Stats(_))))
            .collect()
    }

    #[test]
    fn go_live_reads_starting_and_locks_the_port_while_its_source_waits_or_it_runs() {
        use crate::features::screen_source::logic::Stage;
        let settings = screen_settings(None);
        let mut live = Live::default();
        let shown = |outs: Outs| -> Vec<(bool, bool)> {
            outs.into_iter()
                .filter_map(|out| match out {
                    Out::Do(Command::ShowStarting { starting, locked }) => Some((starting, locked)),
                    _ => None,
                })
                .collect()
        };
        let handle = |live: &mut Live, event: Event, facts: &Facts| {
            let ctx = Ctx {
                now: Instant::now(),
                wall: std::time::SystemTime::UNIX_EPOCH,
                settings: &settings,
                facts,
                os: crate::core::Os::Windows,
            };
            let input = Input {
                event,
                suspended: Duration::ZERO,
                found: None,
                tapdrop: None,
            };
            shown(live.handle(input, &ctx))
        };
        // Its screen opens: "Starting…" and the port locked, once.
        let opening = screen_held(Stage::Opening(Instant::now()));
        assert_eq!(handle(&mut live, Event::SourceWaiting, &opening), [(true, true)]);
        assert!(handle(&mut live, Event::SourceWaiting, &opening).is_empty());
        // Ready (or let go) while still idle: neither.
        assert_eq!(
            handle(&mut live, Event::SourceWaiting, &Facts::default()),
            [(false, false)]
        );
    }

    #[test]
    fn the_pending_changes_show_only_during_a_live_and_when_they_changed() {
        let settings = settings::Settings::default();
        let mut live = Live::default();
        assert!(Live::wants_sessions(&Event::ShowPending));
        assert!(!Live::wants_sessions(&Event::ApplyAsked));
        // Idle: none, as the panel shows already.
        let found = Found::default();
        let outs = on_found(
            &mut live,
            Event::ShowPending,
            Some(&found),
            &settings,
            &Facts::default(),
        );
        assert!(outs.is_empty());
    }

    /// An event with no time slept.
    fn on(live: &mut Live, event: Event, now: Instant) -> Outs {
        on_at(live, event, now, Duration::ZERO)
    }

    fn said(outs: &Outs) -> Vec<&'static str> {
        outs.iter()
            .map(|out| match out {
                Out::Do(Command::StartServer { .. }) => "start-server",
                Out::Do(Command::Build { .. }) => "build",
                Out::Do(Command::Drop) => "drop",
                Out::Do(Command::OpenRouter { .. }) => "open-router",
                Out::Do(Command::FollowAddresses(_)) => "follow",
                Out::Do(Command::RemoveOpenings) => "remove-openings",
                Out::Do(Command::Restart { .. }) => "restart",
                Out::Do(Command::StopServer) => "stop-server",
                Out::Do(Command::Show(_)) => "show",
                Out::Do(Command::OpenPanel) => "open-panel",
                Out::Do(Command::ClosePanel) => "close-panel",
                Out::Do(Command::Clean { .. }) => "clean",
                Out::Do(Command::Exit) => "exit",
                Out::Do(Command::ListScreens { .. }) => "list-screens",
                Out::Do(Command::ListAudio(_)) => "list-audio",
                Out::Do(_) => "panel",
                Out::Save(Edit::Live(_)) => "save",
                Out::Save(Edit::KnownApps(_)) => "save-apps",
                Out::Tell(Note::LiveSourceChosen) => "source-chosen",
                Out::Tell(Note::LiveChoicesChanged) => "choices",
                Out::Save(Edit::Display(_)) => "save-display",
                Out::Save(Edit::Openings(_)) => "save-openings",
                Out::Tell(Note::LiveStarting) => "starting",
                Out::Tell(Note::LiveBound(true)) => "bound",
                Out::Tell(Note::LiveBound(false)) => "not-bound",
                Out::Tell(Note::PipelineBuilt { .. }) => "built",
                Out::Tell(Note::LiveSwap) => "swap",
                Out::Tell(Note::LiveReleasing(Release::Feeding)) => "stop-feeding",
                Out::Tell(Note::LiveReleasing(Release::All)) => "releasing",
                Out::Tell(Note::LiveShown) => "shown",
                Out::Tell(Note::LiveEnded(_)) => "ended",
                Out::Tell(Note::LiveEncoderFailed(_)) => "encoder-failed",
                Out::Tell(Note::LiveRouterStarted(_)) => "router-started",
                Out::Tell(Note::LiveRouterFound(_)) => "router-found",
                Out::Tell(Note::LiveServerClosed) => "server-closed",
                Out::Tell(Note::OpeningsSaved) => "openings-saved",
                Out::Tell(Note::WindowAsked) => "window",
                Out::Tell(Note::PlaySound(Sound::LiveStart)) => "sound-start",
                Out::Tell(Note::PlaySound(Sound::LiveStop)) => "sound-stop",
                Out::Tell(Note::PlaySound(_)) => "sound-viewer",
                Out::Tell(Note::ShowNotice(EventNotice::LiveRefused { .. })) => "refused",
                Out::Tell(_) => "other",
            })
            .collect()
    }

    fn video() -> SourceVideo {
        SourceVideo {
            width: 1920,
            height: 1080,
            fps: 60,
            format: capture::PixelFormat::Nv12,
            range: capture::Range::Limited,
            matrix: Some(capture::Matrix::Bt601),
            memory: record::pipeline::InputMemory::System,
        }
    }

    fn prepared() -> Option<Box<Source>> {
        Some(Box::new(Source {
            video: video(),
            lower: None,
            choices: choices(),
        }))
    }

    fn go_with(from: GoFrom, source: Option<Box<Source>>) -> Event {
        Event::Go { from, source }
    }

    fn served() -> Event {
        Event::Server {
            serial: 1,
            event: ServerEvent::Serving,
        }
    }

    /// A feature live since `at`, its router openings kept.
    pub(crate) fn feature_live(at: Instant) -> Live {
        let mut live = Live::default();
        on(&mut live, go_with(GoFrom::Panel, prepared()), at);
        on(&mut live, Event::Bound(Ok(())), at);
        on(&mut live, Event::RouterStarted(true), at);
        on(&mut live, served(), at);
        assert!(live.machine().is_live());
        live
    }

    #[test]
    fn go_live_binds_then_builds_attaches_and_opens_the_router() {
        let at = Instant::now();
        let mut live = Live::default();
        let outs = on(&mut live, go_with(GoFrom::Panel, prepared()), at);
        assert_eq!(said(&outs), ["starting", "start-server", "show", "shown"]);
        assert!(matches!(
            &outs[1],
            Out::Do(Command::StartServer { port: 8787, viewer_limit, .. }) if *viewer_limit == settings::Live::default().viewer_limit
        ));
        let outs = on(&mut live, Event::Bound(Ok(())), at);
        assert_eq!(said(&outs), ["bound", "build", "built", "open-router"]);
        assert!(matches!(
            &outs[1],
            Out::Do(Command::Build { kind: "device", lower: None, encoder, .. }) if encoder.element == "x264enc"
        ));
        assert_eq!(said(&on(&mut live, Event::RouterStarted(true), at)), ["router-started"]);
        let outs = on(&mut live, served(), at + secs(1));
        assert_eq!(said(&outs), ["sound-start", "close-panel", "show", "shown"]);
        // What runs is applied: nothing is pending, and the mix is known.
        let mut facts = Facts::default();
        live.publish(&mut facts);
        assert!(facts.live.machine.is_live());
        assert_eq!(facts.live.machine.pending(&choices()), NONE);
        assert_eq!(
            facts.live.mixed,
            [
                Mixed::System,
                Mixed::Source(settings::AudioSourceKind::Input, "mic".into()),
                Mixed::Source(settings::AudioSourceKind::App, "game".into())
            ]
        );
    }

    #[test]
    fn go_live_without_a_source_is_refused_and_holds_nothing() {
        let at = Instant::now();
        let mut live = Live::default();
        assert_eq!(said(&on(&mut live, go_with(GoFrom::Panel, None), at)), ["refused"]);
        assert!(live.machine().is_idle());
    }

    #[test]
    fn a_refused_bind_lets_the_held_source_go() {
        let at = Instant::now();
        let mut live = Live::default();
        on(&mut live, go_with(GoFrom::Panel, prepared()), at);
        let outs = on(&mut live, Event::Bound(Err(BindError::InUse.into())), at);
        assert_eq!(said(&outs), ["not-bound", "refused", "show", "shown", "releasing"]);
        assert!(matches!(
            &outs[1],
            Out::Tell(Note::ShowNotice(EventNotice::LiveRefused {
                refusal: Refusal::PortInUse,
                port: 8787
            }))
        ));
        assert!(on(&mut live, Event::Released, at).is_empty());
        // Nothing is held any more: no second release.
        assert!(on(&mut live, Event::Tick, at).is_empty());
    }

    #[test]
    fn the_end_waits_for_the_release_then_ends_once_every_part_stopped() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let outs = on(&mut live, Event::Stop(StopFrom::Button), at + secs(5));
        assert_eq!(
            said(&outs),
            ["sound-stop", "stop-server", "remove-openings", "releasing"]
        );
        // The pipeline goes once the sources stopped pushing.
        let outs = on(&mut live, Event::Released, at + secs(5));
        assert_eq!(said(&outs), ["drop", "show", "shown"]);
        assert!(matches!(live.machine().state(), State::Ending));
        let outs = on(&mut live, Event::ServerStopped { thread: true }, at + secs(6));
        assert_eq!(said(&outs), ["server-closed"]);
        assert!(matches!(live.machine().state(), State::Ending));
        let outs = on(&mut live, Event::Router(router::Event::Ended), at + secs(6));
        assert_eq!(said(&outs), ["show", "shown"]);
        assert!(live.machine().is_idle());
    }

    #[test]
    fn a_server_stopped_in_place_tells_no_closing() {
        let at = Instant::now();
        let mut live = feature_live(at);
        on(&mut live, Event::Stop(StopFrom::Button), at);
        on(&mut live, Event::Released, at);
        on(&mut live, Event::Router(router::Event::Ended), at);
        let outs = on(&mut live, Event::ServerStopped { thread: false }, at);
        assert_eq!(said(&outs), ["show", "shown"]);
        assert!(live.machine().is_idle());
    }

    #[test]
    fn apply_stops_the_feeding_then_drops_swaps_and_builds_again() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let outs = on(&mut live, APPLY, at + secs(5));
        assert_eq!(said(&outs), ["restart", "stop-feeding"]);
        let outs = on(&mut live, Event::Released, at + secs(5));
        assert_eq!(said(&outs), ["drop", "swap", "show", "shown"]);
        let mut source = prepared().expect("a source");
        source.lower = Some(Lower {
            width: 1280,
            height: 720,
            fps: 30,
        });
        let outs = on(&mut live, Event::Swapped(source), at + secs(6));
        assert_eq!(said(&outs), ["build", "built"]);
        assert!(matches!(&outs[0], Out::Do(Command::Build { lower: Some(lower), .. }) if lower.height == 720));
        let outs = on(&mut live, served(), at + secs(7));
        assert_eq!(said(&outs), ["show", "shown"]);
        assert!(matches!(live.machine().state(), State::Live(run) if run.started == at));
    }

    #[test]
    fn a_failed_encoder_leaves_the_table_and_refuses_after_the_release() {
        let at = Instant::now();
        let mut live = Live::default();
        on(&mut live, go_with(GoFrom::Panel, prepared()), at);
        on(&mut live, Event::Bound(Ok(())), at);
        let outs = on(
            &mut live,
            Event::BuildFailed(RecordError::EncoderFailed(record::encoders::Failure::Repeats)),
            at,
        );
        assert_eq!(said(&outs), ["encoder-failed", "stop-server", "releasing"]);
        assert!(matches!(&outs[0], Out::Tell(Note::LiveEncoderFailed(element)) if element == "x264enc"));
        let outs = on(&mut live, Event::Released, at);
        assert_eq!(said(&outs), ["drop", "refused", "show", "shown"]);
        assert!(matches!(
            &outs[1],
            Out::Tell(Note::ShowNotice(EventNotice::LiveRefused {
                refusal: Refusal::EncoderFailed,
                ..
            }))
        ));
    }

    #[test]
    fn a_pipeline_that_fails_ends_the_live_with_its_reason() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let failed = Event::Recorder {
            serial: 2,
            event: RecordEvent::Failed(RecordError::Other("gone".into())),
        };
        let outs = on(&mut live, failed, at + secs(5));
        assert_eq!(
            said(&outs),
            ["sound-stop", "ended", "stop-server", "remove-openings", "releasing"]
        );
        assert!(matches!(&outs[1], Out::Tell(Note::LiveEnded(Reason::SourceError))));
    }

    #[test]
    fn a_sleep_goes_in_before_the_event_that_notices_it() {
        let at = Instant::now();
        let mut live = feature_live(at);
        // The app was paused for 20 s, then the PC slept for 5 s, then again: the live goes on.
        for (now, slept) in [(20, 0), (26, 5), (32, 10)] {
            let outs = on_at(&mut live, Event::Tick, at + secs(now), secs(slept));
            assert_eq!(said(&outs), ["show", "shown"]);
        }
        // More than 5 s, and what it broke is the event that comes: the reason is the sleep.
        let slept = secs(15) + Duration::from_millis(1);
        let outs = on_at(&mut live, Event::SourceError("gone".into()), at + secs(33), slept);
        assert_eq!(
            said(&outs),
            ["sound-stop", "ended", "stop-server", "remove-openings", "releasing"]
        );
        assert!(matches!(&outs[1], Out::Tell(Note::LiveEnded(Reason::Sleep))));
    }

    #[test]
    fn a_sleep_before_the_live_does_not_end_it() {
        let at = Instant::now();
        let mut live = Live::default();
        on_at(&mut live, Event::Tick, at, secs(60));
        let mut live = Live {
            suspended: live.suspended,
            ..feature_live(at)
        };
        let outs = on_at(&mut live, Event::Tick, at + secs(1), secs(60));
        assert_eq!(said(&outs), ["show", "shown"]);
    }

    #[test]
    fn the_router_s_word_reaches_access_and_its_openings_are_saved() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let found = router::State {
            router: None,
            pinhole: None,
            ipv6_unconfirmed: false,
        };
        assert_eq!(
            said(&on(&mut live, Event::Router(router::Event::Found(found)), at)),
            ["router-found"]
        );
        let opening = settings::Opening {
            kind: settings::OpeningKind::Port,
            router: "http://router/ctl".into(),
            service: "urn:WANIPConnection:1".into(),
            id: "8787".into(),
            client: "192.168.0.2".into(),
        };
        let opened = router::Event::Opened(opening.clone());
        let outs = on(&mut live, Event::Router(opened.clone()), at);
        assert_eq!(said(&outs), ["save-openings", "openings-saved"]);
        let mut settings = settings::Settings::default();
        Edit::Openings(opened).apply(&mut settings);
        assert_eq!(settings.live.openings, std::slice::from_ref(&opening));
        let closed = router::Event::Closed(opening);
        let outs = on(&mut live, Event::Router(closed.clone()), at);
        assert_eq!(said(&outs), ["save-openings", "openings-saved"]);
        Edit::Openings(closed).apply(&mut settings);
        assert!(settings.live.openings.is_empty());
        let pc = router::Addresses {
            ipv4: None,
            ipv6: None,
            gateway: None,
        };
        assert_eq!(said(&on(&mut live, Event::PcAddresses(pc), at)), ["follow"]);
        // Once the openings are removed, what the router says is no longer the live's.
        on(&mut live, Event::Stop(StopFrom::Button), at);
        assert!(on(&mut live, Event::PcAddresses(pc), at).is_empty());
        assert!(on(&mut live, Event::Router(router::Event::Found(found)), at).is_empty());
    }

    #[test]
    fn without_upnp_no_router_is_opened() {
        let at = Instant::now();
        let mut live = Live::default();
        on(&mut live, go_with(GoFrom::Panel, prepared()), at);
        let mut settings = settings::Settings::default();
        settings.streaming.upnp = false;
        let mut facts = Facts::default();
        facts.recording.live_encoder = Some(Encoder::new(
            record::encoders::Codec::H264,
            "x264enc",
            record::encoders::Vendor::Software,
        ));
        let ctx = Ctx {
            now: at,
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        let input = Input {
            event: Event::Bound(Ok(())),
            suspended: Duration::ZERO,
            found: None,
            tapdrop: None,
        };
        let outs = quiet(live.handle(input, &ctx));
        assert_eq!(said(&outs), ["bound", "build", "built", "router-started"]);
        assert!(matches!(&outs[3], Out::Tell(Note::LiveRouterStarted(false))));
    }

    #[test]
    fn the_feature_s_own_events() {
        let at = Instant::now();
        let mut live = Live::default();
        let outs = on(&mut live, Event::Display(settings::LiveDisplay::Viewers), at);
        assert_eq!(said(&outs), ["save-display", "show", "shown"]);
        assert!(matches!(&outs[1], Out::Do(Command::Show(shown)) if !shown.live && shown.bubble.is_empty()));
        assert_eq!(said(&on(&mut live, Event::Clean, at)), ["clean"]);
        assert_eq!(said(&on(&mut live, Event::Exiting, at)), ["exit"]);
        // The pages hear a minimized window the screen source tells.
        assert!(matches!(
            on(&mut live, Event::Minimized(true), at).as_slice(),
            [Out::Do(Command::SetMinimized(true))]
        ));
        // A viewer limit picked in Access reaches the server at once.
        assert!(matches!(
            on(&mut live, Event::ViewerLimit(3), at).as_slice(),
            [Out::Do(Command::SetViewerLimit(3))]
        ));
        // The tray's Live when idle opens the panel in the window.
        assert_eq!(
            said(&on(&mut live, Event::Stop(StopFrom::Tray), at)),
            ["open-panel", "window"]
        );
        // A quit when idle: the app may exit.
        on(&mut live, Event::Quit, at);
        assert!(live.quit_ready());
    }

    #[test]
    fn a_volume_applied_is_no_longer_pending() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let mut saved = choices();
        saved.live.sources[0].volume = 50;
        let mixed = Mixed::Source(settings::AudioSourceKind::Input, "mic".into());
        on(&mut live, Event::VolumeApplied { mixed, volume: 50 }, at);
        assert_eq!(live.machine().pending(&saved), NONE);
    }

    #[test]
    fn the_wake_is_the_footer_s_next_second_while_live_and_none_when_idle() {
        let at = Instant::now();
        assert_eq!(Live::default().next_wake(), None);
        let mut live = feature_live(at);
        on(&mut live, Event::Tick, at + Duration::from_millis(2500));
        assert_eq!(live.next_wake(), Some(at + secs(3)));
    }

    #[test]
    fn an_old_server_s_or_pipeline_s_event_is_left_out() {
        let io = super::super::Io::default();
        let pipelines = crate::services::pipelines::Pipelines::default();
        assert!(!io.current(&served(), &pipelines));
        let started = Event::Recorder {
            serial: 1,
            event: RecordEvent::Started,
        };
        assert!(!io.current(&started, &pipelines));
        assert!(io.current(&Event::Tick, &pipelines));
    }

    #[test]
    fn each_refusal_has_its_button() {
        assert_eq!(Refusal::PortInUse.action(), Some(Action::Settings));
        assert_eq!(Refusal::PortRefused.action(), Some(Action::Settings));
        assert_eq!(Refusal::NoSource.action(), Some(Action::ChooseSource));
        assert_eq!(Refusal::EncoderFailed.action(), Some(Action::TryAgain));
        assert_eq!(Refusal::Other("x".into()).action(), None);
    }

    #[test]
    fn bubble_text_by_display() {
        use settings::LiveDisplay as D;
        let status = Status {
            elapsed: Duration::from_secs(12 * 60 + 34),
            viewers: 2,
        };
        assert_eq!(bubble_text(D::Time, status), "00:12:34");
        assert_eq!(bubble_text(D::Viewers, status), "2");
        assert_eq!(bubble_text(D::TimeViewers, status), "00:12:34");
        assert_eq!(bubble_text(D::Live, status), "00:12:34");
        for display in [D::Time, D::Viewers, D::TimeViewers, D::Live] {
            assert_eq!(bubble_display(bubble_index(display)), display);
        }
        assert_eq!(bubble_display(-1), D::TimeViewers);
    }
    // The Stream panel (code structure T038, second commit).

    /// Hands `event` to the feature with `settings`, applying what it saves, as the router does.
    fn on_panel(live: &mut Live, event: Event, settings: &mut settings::Settings) -> Outs {
        let facts = Facts::default();
        let ctx = Ctx {
            now: Instant::now(),
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        let input = Input {
            event,
            suspended: Duration::ZERO,
            found: None,
            tapdrop: None,
        };
        let outs = quiet(live.handle(input, &ctx));
        for out in &outs {
            if let Out::Save(edit) = out {
                edit.apply(settings);
            }
        }
        outs
    }

    #[test]
    fn a_notice_s_source_opens_the_panel_on_source_and_escape_closes_the_sheet() {
        let mut live = Live::default();
        let mut settings = settings::Settings::default();
        settings.live.category = settings::LiveCategory::Audio;
        let outs = on_panel(&mut live, Event::SourceAsked, &mut settings);
        assert_eq!(settings.live.category, settings::LiveCategory::Source);
        assert!(matches!(outs.last(), Some(Out::Do(Command::ShowSource))));
        assert!(matches!(
            on_panel(&mut live, Event::CloseSheet, &mut settings).as_slice(),
            [Out::Do(Command::CloseSheet)]
        ));
    }

    fn listed_audio(outs: &Outs) -> Option<&settings::Recording> {
        outs.iter().find_map(|out| match out {
            Out::Do(Command::ListAudio(r)) => Some(&**r),
            _ => None,
        })
    }

    fn app_choice(key: &str, name: &str) -> crate::panels::audio::AppChoice {
        crate::panels::audio::AppChoice {
            key: key.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_stream_panel_shows_each_part_when_it_changed_and_again_after_a_reset() {
        let mut live = Live::default();
        let mut settings = settings::Settings::default();
        let outs = on_panel(&mut live, Event::Show(Part::Devices), &mut settings);
        assert_eq!(said(&outs), ["panel", "list-screens"]);
        assert!(matches!(
            outs[1],
            Out::Do(Command::ListScreens {
                windows: false,
                portal: false,
                device: None
            })
        ));
        assert_eq!(
            said(&on_panel(&mut live, Event::Show(Part::Devices), &mut settings)),
            ["list-screens"]
        );
        assert_eq!(
            said(&on_panel(&mut live, Event::Show(Part::Audio), &mut settings)),
            ["list-audio", "list-screens"]
        );
        assert_eq!(
            said(&on_panel(&mut live, Event::Show(Part::Quality), &mut settings)),
            ["list-screens"]
        );
        // Quality not showing: nothing read, nothing shown.
        assert!(on_panel(&mut live, Event::Screens(None), &mut settings).is_empty());
        let listed = || Event::Screens(Some(Listed::default()));
        let outs = on_panel(&mut live, listed(), &mut settings);
        assert!(
            matches!(outs.as_slice(), [Out::Do(Command::ShowQuality(rows))] if rows.source == crate::panels::quality::QualitySource::None)
        );
        assert!(on_panel(&mut live, listed(), &mut settings).is_empty());
        let known = || Event::KnownApps {
            known: Vec::new(),
            stale: false,
            app_sound: true,
        };
        assert!(matches!(
            on_panel(&mut live, known(), &mut settings).as_slice(),
            [Out::Do(Command::ShowAudio(_))]
        ));
        assert!(on_panel(&mut live, known(), &mut settings).is_empty());
        let stale = Event::KnownApps {
            known: Vec::new(),
            stale: true,
            app_sound: true,
        };
        assert_eq!(on_panel(&mut live, stale, &mut settings).len(), 1);
        // System and apps became unavailable: the rows say so.
        let refused = Event::KnownApps {
            known: Vec::new(),
            stale: false,
            app_sound: false,
        };
        let outs = on_panel(&mut live, refused, &mut settings);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowAudio(rows))] if !rows.app_sound));
        // So does a PipeWire without sound, whatever the system can capture (compatibility FR-026).
        let facts = Facts {
            preview_audio: std::sync::Arc::new(crate::features::preview_audio::logic::Published::without_sound()),
            ..Facts::default()
        };
        live.panel.forget();
        let outs = live.panel.known_apps(&[], false, true, &settings, &facts);
        assert!(matches!(outs.as_slice(), [Out::Do(Command::ShowAudio(rows))] if !rows.app_sound));
        // After a reset every part shows again.
        assert!(on_panel(&mut live, Event::MenusReset, &mut settings).is_empty());
        assert_eq!(
            said(&on_panel(&mut live, Event::Show(Part::Devices), &mut settings)),
            ["panel", "list-screens"]
        );
        assert_eq!(on_panel(&mut live, listed(), &mut settings).len(), 1);
        assert_eq!(on_panel(&mut live, known(), &mut settings).len(), 1);
    }

    #[test]
    fn a_window_picked_for_the_live_has_its_own_audio_list_until_another_source_is_chosen() {
        let mut live = Live::default();
        let mut settings = settings::Settings::default();
        settings.live.source = settings::RecordSource::Screen;
        let pick = Pick::Window {
            handle: 7,
            app: "discord".into(),
        };
        let picked = |pick: Pick, name: Option<&str>| Event::Picked {
            pick,
            name: name.map(str::to_owned),
        };
        let outs = on_panel(&mut live, picked(pick.clone(), Some("Discord")), &mut settings);
        let told = said(&outs);
        for note in ["source-chosen", "choices"] {
            assert!(told.contains(&note), "{told:?}");
        }
        assert_eq!(told.last(), Some(&"choices"));
        // The saved choice becomes the device; the list in effect is the window's app alone.
        assert_eq!(settings.live.source, settings::RecordSource::Device);
        let window_list = listed_audio(&outs).expect("the Audio list shown again");
        assert!(!window_list.system);
        assert_eq!(window_list.sources.len(), 1);
        assert_eq!(window_list.sources[0].name, "Discord");
        let mut facts = Facts::default();
        live.publish(&mut facts);
        assert_eq!(facts.live.window, Some(7));
        assert!(facts.live.window_audio.is_some());
        // An edit goes to the window's list, not to the saved one; the paired input may still join.
        let outs = on_panel(&mut live, Event::Audio(AudioUi::Remove(0)), &mut settings);
        assert!(listed_audio(&outs).is_some_and(|r| r.sources.is_empty()));
        assert!(settings.live.sources.is_empty() && !settings.live.paired_added);
        // The same window again keeps its list.
        let outs = on_panel(&mut live, picked(pick, None), &mut settings);
        assert!(listed_audio(&outs).is_none());
        // A screen: saved, the window and its list dropped, the saved list shown again.
        let outs = on_panel(&mut live, picked(Pick::Screen("DISPLAY2".into()), None), &mut settings);
        assert!(listed_audio(&outs).is_some_and(|r| r.sources.is_empty() && r.system));
        assert_eq!(settings.live.source, settings::RecordSource::Screen);
        assert_eq!(settings.live.screen, "DISPLAY2");
        live.publish(&mut facts);
        assert_eq!((facts.live.window, facts.live.window_audio.as_ref()), (None, None));
        // The portal's cast: saved as a screen.
        settings.live.source = settings::RecordSource::Device;
        on_panel(&mut live, picked(Pick::Cast, None), &mut settings);
        assert_eq!(settings.live.source, settings::RecordSource::Screen);
    }

    #[test]
    fn during_a_live_every_choice_is_saved_and_a_volume_reaches_the_mix() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let mut settings = settings::Settings::default();
        // Nothing locks (FR-006): the choices are saved, the pending changes follow.
        let outs = on_panel(&mut live, Event::Audio(AudioUi::System(false)), &mut settings);
        assert!(!settings.live.system);
        assert_eq!(said(&outs).last(), Some(&"choices"));
        on_panel(&mut live, Event::Audio(AudioUi::System(true)), &mut settings);
        // System is the mix's first source: its volume reaches it, and is saved.
        let outs = on_panel(&mut live, Event::Audio(AudioUi::SystemVolume(150)), &mut settings);
        assert!(outs.iter().any(|out| matches!(
            out,
            Out::Do(Command::Volume {
                mixed: Mixed::System,
                index: 0,
                volume: 100
            })
        )));
        assert_eq!(settings.live.system_volume, 100);
        // A source not in the mix waits for Apply.
        crate::panels::audio::push_input(&mut settings.live.sources, "new", "New");
        let outs = on_panel(&mut live, Event::Audio(AudioUi::Volume(0, 50)), &mut settings);
        assert!(!outs.iter().any(|out| matches!(out, Out::Do(Command::Volume { .. }))));
        assert_eq!(settings.live.sources[0].volume, 50);
        // A moved row moves in the shown list (the callback only tells it), and is saved.
        let outs = on_panel(&mut live, Event::Audio(AudioUi::Move(0, 1)), &mut settings);
        assert!(matches!(outs[0], Out::Do(Command::MoveShown { from: 0, to: 1 })));
        // The volume applied by the executor reaches the machine.
        assert!(
            on_panel(
                &mut live,
                Event::VolumeApplied {
                    mixed: Mixed::System,
                    volume: 100
                },
                &mut settings
            )
            .is_empty()
        );
    }

    #[test]
    fn the_live_s_typed_and_picked_apps_are_named_by_the_executor_then_added_or_excluded() {
        let mut live = Live::default();
        let mut settings = settings::Settings::default();
        let outs = on_panel(&mut live, Event::Audio(AudioUi::TypedApp("obs".into())), &mut settings);
        assert!(
            outs.iter().any(
                |out| matches!(out, Out::Do(Command::ResolveApp { text, target: AppTarget::Add }) if text == "obs")
            )
        );
        let outs = on_panel(
            &mut live,
            Event::Audio(AudioUi::ExcludedApp("discord".into())),
            &mut settings,
        );
        assert!(outs.iter().any(
            |out| matches!(out, Out::Do(Command::ResolveApp { text, target: AppTarget::Exclude }) if text == "discord")
        ));
        assert!(
            on_panel(&mut live, Event::Audio(AudioUi::Browse), &mut settings)
                .iter()
                .any(|out| matches!(out, Out::Do(Command::Browse)))
        );
        let picked = Event::Audio(AudioUi::Picked(platform::PathAnswer::Path("C:/Apps/obs64.exe".into())));
        let outs = on_panel(&mut live, picked, &mut settings);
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
            let outs = on_panel(&mut live, Event::Audio(AudioUi::Picked(answer)), &mut settings);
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
        let outs = on_panel(&mut live, resolved, &mut settings);
        assert!(settings.live.sources.iter().any(|s| s.id == "obs"));
        assert!(!said(&outs).contains(&"save-apps"));
        // The list edited by the user: the paired input does not join by itself after.
        assert!(settings.live.paired_added);
        let excluded = Event::AppResolved {
            app: Some(app_choice("discord", "Discord")),
            exclude: true,
        };
        let outs = on_panel(&mut live, excluded, &mut settings);
        assert_eq!(settings.live.exclude, ["discord"]);
        assert!(settings.recording.exclude.is_empty());
        // The known apps are one list for both panels.
        assert!(said(&outs).contains(&"save-apps"));
        assert!(settings.recording.apps.iter().any(|a| a.key == "discord"));
        // Not an executable: nothing changes, the list shows again.
        let before = settings.clone();
        let none = Event::AppResolved {
            app: None,
            exclude: false,
        };
        assert!(listed_audio(&on_panel(&mut live, none, &mut settings)).is_some());
        assert_eq!(settings, before);
    }

    #[test]
    fn the_live_s_quality_title_bar_and_category_are_saved() {
        let mut live = Live::default();
        let mut settings = settings::Settings::default();
        // Without rows shown, a choice does nothing.
        assert_eq!(
            said(&on_panel(
                &mut live,
                Event::Quality(QualityUi::Auto(false)),
                &mut settings
            )),
            ["choices"]
        );
        on_panel(&mut live, Event::Screens(Some(Listed::default())), &mut settings);
        // Off: the field starts from the automatic value of 1080p60.
        let outs = on_panel(&mut live, Event::Quality(QualityUi::Auto(false)), &mut settings);
        let auto = record::bitrate::live_auto_kbps(1080, 60).div_ceil(1000).clamp(1, 50);
        assert_eq!(settings.live.bitrate, Some(auto));
        assert_eq!(said(&outs), ["save", "list-screens", "choices"]);
        // The Record panel's own choices do nothing, and the rows stay.
        on_panel(&mut live, Event::Screens(Some(Listed::default())), &mut settings);
        assert_eq!(
            said(&on_panel(&mut live, Event::Quality(QualityUi::Codec(1)), &mut settings)),
            ["choices"]
        );
        on_panel(&mut live, Event::Quality(QualityUi::Mbps("80".into())), &mut settings);
        assert_eq!(settings.live.bitrate, Some(50));
        let outs = on_panel(&mut live, Event::TitleBar(true), &mut settings);
        assert!(settings.live.title_bar);
        assert_eq!(said(&outs), ["save", "panel", "choices"]);
        let outs = on_panel(
            &mut live,
            Event::Category(settings::LiveCategory::Quality),
            &mut settings,
        );
        assert_eq!(settings.live.category, settings::LiveCategory::Quality);
        assert_eq!(said(&outs), ["save", "list-screens"]);
        // A device row not shown: nothing but the pending changes.
        assert_eq!(said(&on_panel(&mut live, Event::Device(3), &mut settings)), ["choices"]);
    }

    #[test]
    fn the_live_s_panel_edits_apply_to_the_settings() {
        let mut settings = settings::Settings::default();
        let live = settings::Live {
            device: "v4l2:1".into(),
            ..settings::Live::default()
        };
        Edit::Live(Box::new(live)).apply(&mut settings);
        assert_eq!(settings.live.device, "v4l2:1");
        let apps = vec![settings::KnownApp {
            key: "obs".into(),
            name: "OBS".into(),
        }];
        Edit::KnownApps(apps.clone()).apply(&mut settings);
        assert_eq!(settings.recording.apps, apps);
    }

    // The source's choice (code structure T038, 3b).

    /// Hands `event` with `found` to the feature, with `settings` and `facts` (the encoder set).
    fn on_found(
        live: &mut Live,
        event: Event,
        found: Option<&Found>,
        settings: &settings::Settings,
        facts: &Facts,
    ) -> Outs {
        use record::encoders::{Codec, Vendor};
        let mut facts = facts.clone();
        facts.recording.live_encoder = Some(Encoder::new(Codec::H264, "x264enc", Vendor::Software));
        on_facts(live, event, found, settings, &facts)
    }

    /// As [`on_found`], with the encoders `facts` have.
    fn on_facts(
        live: &mut Live,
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
        let input = Input {
            event,
            suspended: Duration::ZERO,
            found: found.cloned().map(Box::new),
            tapdrop: None,
        };
        quiet(live.handle(input, &ctx))
    }

    #[test]
    fn an_answer_for_the_live_line_after_the_live_is_dropped() {
        // Not live: the executor's late answer sets no wake.
        let settings = settings::Settings::default();
        let mut live = Live::default();
        let late = Event::StatsDue(Some(Instant::now()));
        assert!(on_found(&mut live, late, None, &settings, &Facts::default()).is_empty());
        assert_eq!(live.next_wake(), None);
    }

    fn listed_screen() -> platform::capture::Screen {
        platform::capture::Screen {
            path: "screen-1".into(),
            model: "27G2G4".into(),
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            handle: 1,
        }
    }

    /// The settings that stream the listed screen, at `resolution`.
    fn screen_settings(resolution: Option<u32>) -> settings::Settings {
        let mut settings = settings::Settings::default();
        settings.live.source = settings::RecordSource::Screen;
        settings.live.screen = listed_screen().path;
        settings.live.resolution = resolution;
        settings
    }

    fn screen_found() -> Found {
        Found {
            screens: vec![listed_screen()],
            screen_alone: true,
            ..Found::default()
        }
    }

    /// The listed screen held for the live at `stage`.
    fn screen_held(stage: crate::features::screen_source::logic::Stage) -> Facts {
        use crate::features::screen_source::logic::{Hold, Target};
        let target = Target::Screen(crate::services::screens::Source::Monitor {
            path: listed_screen().path,
            handle: 1,
        });
        let mut hold = Hold::new(
            target,
            crate::features::recording::logic::ShownName::Screen,
            (1920, 1080, 60),
            record::pipeline::InputMemory::D3d12,
            (None, None),
        );
        hold.stage = stage;
        let mut facts = Facts::default();
        facts.screen_source.live = Some(hold);
        facts
    }

    #[test]
    fn go_live_holds_the_chosen_screen_and_starts_once_it_is_ready() {
        use crate::features::screen_source::logic::Stage;
        let settings = screen_settings(None);
        let found = screen_found();
        let mut live = Live::default();
        let go = Event::GoAsked(GoFrom::Popover);
        assert_eq!(live.wants_found(&go), Some(false));
        let outs = on_found(&mut live, go, Some(&found), &settings, &Facts::default());
        assert!(matches!(
            outs.as_slice(),
            [Out::Tell(Note::HoldScreen(Consumer::Live, hold))] if hold.target.key().is_some()
        ));
        // While it opens, the panel's Go live does nothing and the key cancels.
        let opening = screen_held(Stage::Opening(Instant::now()));
        let go = Event::GoAsked(GoFrom::Panel);
        assert!(on_found(&mut live, go, Some(&found), &settings, &opening).is_empty());
        let key = Event::GoAsked(GoFrom::Hotkey);
        assert!(matches!(
            on_found(&mut live, key, Some(&found), &settings, &opening).as_slice(),
            [Out::Tell(Note::ReleaseSources(Consumer::Live))]
        ));
        // Ready: Go live goes on from where it was asked.
        let ready = Event::HeldScreen(ScreenChange::Ready);
        assert_eq!(live.wants_found(&ready), Some(false));
        let outs = on_found(&mut live, ready, Some(&found), &settings, &screen_held(Stage::Ready));
        assert_eq!(said(&outs), ["starting", "start-server", "show", "shown"]);
    }

    /// Asks for a live of the ready screen with `ask`, up to its pipeline; gives its encoder.
    fn asked_and_built(live: &mut Live, ask: Event, facts: &Facts) -> String {
        let settings = screen_settings(None);
        // The screen is asked for first, then ready: the start comes back by another event.
        let mut opening = facts.clone();
        opening.screen_source.live = None;
        on_facts(live, ask, Some(&screen_found()), &settings, &opening);
        let ready = Event::HeldScreen(ScreenChange::Ready);
        on_facts(live, ready, Some(&screen_found()), &settings, facts);
        built_with(&on_facts(live, Event::Bound(Ok(())), None, &settings, facts))
    }

    /// The encoder of the pipeline `outs` build.
    fn built_with(outs: &Outs) -> String {
        outs.iter()
            .find_map(|out| match out {
                Out::Do(Command::Build { encoder, .. }) => Some(encoder.element.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("nothing built: {:?}", said(outs)))
    }

    /// The live's encoder fails; true: it leaves the shared table. The notice comes, and nothing is
    /// tried again by itself.
    fn encoder_failed(live: &mut Live, failure: Failure) -> bool {
        let at = Instant::now();
        let failed = Event::BuildFailed(RecordError::EncoderFailed(failure));
        let left_out = said(&on(live, failed, at)).contains(&"encoder-failed");
        let outs = on(live, Event::Released, at);
        assert_eq!(said(&outs), ["drop", "refused", "show", "shown"]);
        on(live, Event::ServerStopped { thread: true }, at);
        assert!(live.machine().is_idle());
        left_out
    }

    #[test]
    fn a_reduced_live_is_told_once_it_runs_unless_the_panel_warned_of_it() {
        let settings = screen_settings(None);
        let mut facts = two_encoders();
        if let Some(hold) = &mut facts.screen_source.live {
            (hold.width, hold.height) = (5120, 1440);
        }
        let told = |outs: &Outs| {
            outs.iter().find_map(|out| match out {
                Out::Tell(Note::ShowNotice(EventNotice::LiveReduced(reduced))) => Some(reduced.size),
                _ => None,
            })
        };
        let size = (4096, 1152);
        for (ask, warned, want) in [
            (Event::GoAsked(GoFrom::Hotkey), Some(size), Some(size)),
            (Event::GoAsked(GoFrom::Popover), Some(size), Some(size)),
            (Event::RetryAsked, Some(size), Some(size)),
            (Event::GoAsked(GoFrom::Panel), Some(size), None),
            // Its warning was out of date, or there was none.
            (Event::GoAsked(GoFrom::Panel), Some((4096, 1714)), Some(size)),
            (Event::GoAsked(GoFrom::Panel), None, Some(size)),
        ] {
            let mut live = Live::default();
            if let Some(size) = warned {
                let codec = record::encoders::Codec::H264;
                live.panel.warns(Reduced { size, codec });
            }
            asked_and_built(&mut live, ask, &facts);
            let outs = on_facts(&mut live, served(), None, &settings, &facts);
            assert!(live.machine().is_live());
            assert_eq!(told(&outs), want);
            let outs = on_facts(&mut live, Event::Tick, None, &settings, &facts);
            assert_eq!(told(&outs), None, "told once");
        }
    }

    #[test]
    fn a_capture_held_at_about_60_is_told_once_the_live_runs() {
        use crate::features::screen_source::logic::Target;
        let told = |outs: &Outs| {
            outs.iter()
                .any(|out| matches!(out, Out::Tell(Note::ShowNotice(EventNotice::LiveCapped))))
        };
        let settings = screen_settings(None);
        for (from, a_window, warned, fps, want) in [
            (GoFrom::Panel, false, true, 144, true),
            (GoFrom::Hotkey, false, true, 60, false),
            (GoFrom::Panel, true, true, 144, false),
            (GoFrom::Panel, true, false, 144, true),
            (GoFrom::Hotkey, true, true, 144, true),
        ] {
            let case = format!("{from:?} window {a_window} warned {warned} {fps}");
            let mut facts = two_encoders();
            let hold = facts.screen_source.live.as_mut().unwrap();
            (hold.fps, hold.capped) = (fps, true);
            let mut live = Live::default();
            let listed = Listed {
                capped: warned,
                ..Listed::default()
            };
            on_facts(&mut live, Event::Screens(Some(listed)), None, &settings, &facts);
            asked_and_built(&mut live, Event::GoAsked(from), &facts);
            if a_window {
                facts.screen_source.live.as_mut().unwrap().target =
                    Target::Screen(crate::services::screens::Source::Window {
                        handle: 7,
                        title_bar: false,
                    });
            }
            let outs = on_facts(&mut live, served(), None, &settings, &facts);
            assert!(live.machine().is_live());
            assert_eq!(told(&outs), want, "{case}");
            let outs = on_facts(&mut live, Event::Tick, None, &settings, &facts);
            assert!(!told(&outs), "once: {case}");
        }
    }

    /// The ready screen, with NVENC first in the shared table and AMD's after it.
    fn two_encoders() -> Facts {
        use record::encoders::{Codec, Vendor};
        let entry = |element, vendor| Some(Encoder::new(Codec::H264, element, vendor));
        let mut facts = screen_held(crate::features::screen_source::logic::Stage::Ready);
        facts.recording.live_encoder = entry("nvh264enc", Vendor::Nvidia);
        facts.recording.live_next = entry("amfh264enc", Vendor::Amd);
        facts
    }

    #[test]
    fn a_screen_is_captured_on_the_card_of_the_encoder_that_will_stream_it() {
        use record::encoders::Card;
        let mut facts = two_encoders();
        facts.screen_source.live = None;
        let recording = &mut facts.recording;
        for (encoder, luid) in [(&mut recording.live_encoder, 1), (&mut recording.live_next, 2)] {
            encoder.as_mut().unwrap().card = Some(Card::Luid(luid));
        }
        let settings = screen_settings(None);
        let asked = |live: &mut Live, ask| {
            let outs = on_facts(live, ask, Some(&screen_found()), &settings, &facts);
            match outs.as_slice() {
                [Out::Tell(Note::HoldScreen(Consumer::Live, hold))] => hold.card,
                _ => panic!("{:?}", said(&outs)),
            }
        };
        let mut live = Live::default();
        assert_eq!(asked(&mut live, Event::GoAsked(GoFrom::Panel)), Some(1));
        // Try again skips the encoder that failed.
        live.skip_once = Some("nvh264enc".into());
        assert_eq!(asked(&mut live, Event::RetryAsked), Some(2));
    }

    #[test]
    fn try_again_skips_a_passing_failure_once_and_go_live_begins_with_the_first() {
        let mut facts = two_encoders();
        let mut live = Live::default();
        let panel = || Event::GoAsked(GoFrom::Panel);
        assert_eq!(live.wants_found(&Event::RetryAsked), Some(false));
        assert_eq!(asked_and_built(&mut live, panel(), &facts), "nvh264enc");
        assert!(!encoder_failed(&mut live, Failure::Passing));
        assert_eq!(asked_and_built(&mut live, Event::RetryAsked, &facts), "amfh264enc");
        // At most one is skipped: the last that failed.
        assert!(!encoder_failed(&mut live, Failure::Passing));
        assert_eq!(asked_and_built(&mut live, Event::RetryAsked, &facts), "nvh264enc");
        // Go live and the key begin with the first one again.
        assert!(!encoder_failed(&mut live, Failure::Passing));
        assert_eq!(asked_and_built(&mut live, panel(), &facts), "nvh264enc");
        assert!(!encoder_failed(&mut live, Failure::Passing));
        let key = Event::GoAsked(GoFrom::Hotkey);
        assert_eq!(asked_and_built(&mut live, key, &facts), "nvh264enc");
        // A failure that repeats leaves the shared table.
        assert!(encoder_failed(&mut live, Failure::Repeats));
        // With no other encoder, the same one is tried again.
        facts.recording.live_next = None;
        assert_eq!(asked_and_built(&mut live, panel(), &facts), "nvh264enc");
        assert!(!encoder_failed(&mut live, Failure::Passing));
        assert_eq!(asked_and_built(&mut live, Event::RetryAsked, &facts), "nvh264enc");
    }

    #[test]
    fn an_apply_keeps_the_encoder_of_the_live_s_try_again() {
        let facts = two_encoders();
        let settings = screen_settings(None);
        let mut live = Live::default();
        asked_and_built(&mut live, Event::GoAsked(GoFrom::Panel), &facts);
        encoder_failed(&mut live, Failure::Passing);
        assert_eq!(asked_and_built(&mut live, Event::RetryAsked, &facts), "amfh264enc");
        on(&mut live, served(), Instant::now());
        assert!(live.machine().is_live());
        let mut on_live = |event| on_facts(&mut live, event, Some(&screen_found()), &settings, &facts);
        on_live(Event::Apply {
            changed: true,
            source: true,
        });
        on_live(Event::Released);
        assert_eq!(built_with(&on_live(Event::Swap)), "amfh264enc");
    }

    #[test]
    fn an_overloaded_encoder_is_told_once_per_live_an_apply_included() {
        let facts = two_encoders();
        let settings = screen_settings(None);
        let mut live = Live::default();
        let overloaded = |live: &mut Live| {
            let event = Event::Recorder {
                serial: 1,
                event: RecordEvent::Overloaded,
            };
            let outs = on_facts(live, event, None, &settings, &facts);
            assert!(live.machine().is_live());
            outs.iter()
                .any(|out| matches!(out, Out::Tell(Note::ShowNotice(EventNotice::LiveOverloaded))))
        };
        asked_and_built(&mut live, Event::GoAsked(GoFrom::Panel), &facts);
        on(&mut live, served(), Instant::now());
        assert!(overloaded(&mut live));
        assert!(!overloaded(&mut live));
        // An Apply builds the pipeline again, in the same live.
        let mut on_live = |event| on_facts(&mut live, event, Some(&screen_found()), &settings, &facts);
        on_live(Event::Apply {
            changed: true,
            source: true,
        });
        on_live(Event::Released);
        built_with(&on_live(Event::Swap));
        on(&mut live, served(), Instant::now());
        assert!(!overloaded(&mut live));
        // Another live tells again.
        let failed = Event::BuildFailed(RecordError::EncoderFailed(Failure::Passing));
        on(&mut live, failed, Instant::now());
        on(&mut live, Event::Released, Instant::now());
        on(&mut live, Event::ServerStopped { thread: true }, Instant::now());
        assert!(live.machine().is_idle());
        asked_and_built(&mut live, Event::GoAsked(GoFrom::Panel), &facts);
        on(&mut live, served(), Instant::now());
        assert!(overloaded(&mut live));
    }

    #[test]
    fn a_device_that_plays_starts_the_live_at_the_lower_output_and_one_that_fails_refuses() {
        use crate::features::device_source::logic::{Hold, Playing};
        let mut settings = settings::Settings::default();
        settings.live.resolution = Some(720);
        let mut facts = Facts::default();
        facts.device_source.live = Some(Hold {
            id: "v4l2:card".into(),
            waiting: None,
            missing: false,
            native: Native { height: 1080, fps: 60 },
        });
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
        let mut live = Live::default();
        let plays = Event::HeldDevice(DeviceChange::Plays(Box::new(playing)));
        assert_eq!(live.wants_found(&plays), Some(false));
        let found = Found::default();
        let outs = on_found(&mut live, plays, Some(&found), &settings, &facts);
        assert_eq!(said(&outs), ["starting", "start-server", "show", "shown"]);
        assert_eq!(
            live.source.as_ref().and_then(|source| source.lower),
            Some(Lower {
                width: 1280,
                height: 720,
                fps: 60
            })
        );
        // Failed while idle: the sources go, Go live is refused.
        let mut live = Live::default();
        let failed = Event::HeldDevice(DeviceChange::Failed);
        assert_eq!(
            said(&on_found(&mut live, failed, None, &settings, &facts)),
            ["other", "refused"]
        );
        let range = Event::HeldDevice(DeviceChange::Color(capture::Matrix::Bt601, capture::Range::Full));
        assert!(matches!(
            on_found(&mut live, range, None, &settings, &facts).as_slice(),
            [Out::Do(Command::InputColor { id, matrix: capture::Matrix::Bt601, range: capture::Range::Full })] if id == "v4l2:card"
        ));
        let back = Event::HeldDevice(DeviceChange::Back);
        assert!(matches!(
            on_found(&mut live, back, None, &settings, &facts).as_slice(),
            [Out::Tell(Note::SourceChanged(Consumer::Live))]
        ));
    }

    #[test]
    fn a_live_goes_on_for_as_long_as_its_device_is_tried() {
        // Reliability FR-003: the tries have no limit, so neither has the wait for them.
        let at = Instant::now();
        let mut live = feature_live(at);
        let source_changed = |outs: Outs| matches!(outs.as_slice(), [Out::Tell(Note::SourceChanged(Consumer::Live))]);
        let missing = Event::HeldDevice(DeviceChange::Missing(at + secs(10)));
        assert!(source_changed(on(&mut live, missing, at + secs(11))));
        for second in 11..610 {
            let outs = on(&mut live, Event::Tick, at + secs(second));
            assert_eq!(said(&outs), ["show", "shown"], "{second} s");
        }
        assert!(matches!(live.machine().state, State::Live(_)));
        let back = Event::HeldDevice(DeviceChange::Back);
        assert!(source_changed(on(&mut live, back, at + secs(610))));
        assert!(matches!(live.machine().state, State::Live(_)));
    }

    #[test]
    fn apply_swaps_to_the_chosen_screen_and_opens_it_again_at_a_new_size() {
        use crate::features::screen_source::logic::Stage;
        let at = Instant::now();
        let mut live = feature_live(at);
        let found = screen_found();
        // The saved screen is another source than the device applied: Apply restarts.
        let settings = screen_settings(None);
        let outs = on_found(&mut live, Event::ApplyAsked, Some(&found), &settings, &Facts::default());
        assert_eq!(said(&outs), ["restart", "stop-feeding"]);
        assert_eq!(
            said(&on(&mut live, Event::Released, at)),
            ["drop", "swap", "show", "shown"]
        );
        // The swap: the screen held and ready swaps at once, **View in preview** following.
        let ready = screen_held(Stage::Ready);
        let outs = on_found(&mut live, Event::Swap, Some(&found), &settings, &ready);
        assert_eq!(said(&outs), ["other", "build", "built"]);
        assert!(matches!(outs[0], Out::Tell(Note::LiveSwapped)));
        // Held at another Resolution: opened again, the swap waiting for it.
        let settings = screen_settings(Some(720));
        let outs = on_found(&mut live, Event::Swap, Some(&found), &settings, &ready);
        assert!(matches!(
            outs.as_slice(),
            [Out::Tell(Note::ReopenScreen(Consumer::Live, hold))]
                if hold.video().height == 720 && matches!(hold.stage, Stage::Opening(_))
        ));
        // A closed window ends the live; a minimized one reaches the pages and the view.
        let outs = on_found(
            &mut live,
            Event::HeldScreen(ScreenChange::Minimized(true)),
            None,
            &settings,
            &ready,
        );
        assert!(matches!(
            outs.as_slice(),
            [
                Out::Do(Command::SetMinimized(true)),
                Out::Tell(Note::SourceChanged(Consumer::Live))
            ]
        ));
    }
}
