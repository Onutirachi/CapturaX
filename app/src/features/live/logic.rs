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
//! Until the source glue leaves `App`, `App` prepares, attaches and releases the live's sources
//! (the device and screen holds and the audio taps it shares with the recording), as for the
//! recording: Go live comes from `App` with the source it prepared ([`Event::Go`]), the pipeline
//! just built is told as [`Note::LiveBuilt`], an Apply's source is asked as [`Note::LiveSwap`] and
//! answered by [`Event::Swapped`], and what must follow the sources' release (the pipeline
//! dropped) waits for `App`'s [`Event::Released`] after [`Note::LiveReleasing`], in the machine's
//! order.

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use ::live::server::{self as server, BindError, Look, ServerEvent};
use audio::sound::Sound;
use record::encoders::Encoder;
use record::pipeline::{LIVE_AUDIO_KBPS, OnBytes, Output, Plan, RecordError, RecordEvent, Track, Tracks};

use super::router;
use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::notices::EventNotice;
use crate::services::screens::Consumer;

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
/// A longer sleep of the PC ends the live (spec edge case).
const SLEEP_LIMIT: Duration = Duration::from_secs(5);

/// What a chunk lasts (crates/record's `STREAM_CHUNK`).
const CHUNK: Duration = Duration::from_millis(100);

/// Whether the PC slept in the last `gap` (of `platform::uptime`), in which the server got `chunks`
/// new chunks (research R16 "Sleep"): they came out while it was awake.
pub fn slept(gap: Duration, chunks: u64) -> bool {
    let awake = CHUNK.saturating_mul(u32::try_from(chunks).unwrap_or(u32::MAX));
    gap.saturating_sub(awake) > SLEEP_LIMIT
}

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
    Bound(Result<(), BindError>),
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
    /// The PC slept ([`slept`]): handed in before whatever else the sleep brought.
    Sleep,
    /// The streamer finished the end: server stopped, openings removed, pipeline and sources
    /// released.
    Ended,
    /// Every second.
    Tick,
    /// Tray **Quit**, or the window closed to quit.
    Quit,

    // The feature's own events, around the machine's (code structure T038).
    /// Go live from `App`, with the source it prepared (None: the chosen one is not available);
    /// while a live starts or runs, the key's cancel or stop.
    Go {
        from: GoFrom,
        source: Option<Box<Source>>,
    },
    /// `App` opened the chosen source for an Apply ([`Note::LiveSwap`]): the machine's
    /// [`Event::SourcesReady`].
    Swapped(Box<Source>),
    /// `App` let the live's sources go, or stopped their feeding (an Apply), as
    /// [`Note::LiveReleasing`] asked.
    Released,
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
    /// The router openings are kept for this live (`true`), or not (UPnP off, no local IPv4).
    RouterStarted(bool),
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
    /// The settings in effect (`stream_panel::live_in_effect`: a picked window's Audio list).
    pub live: settings::Live,
    pub streamed: Streamed,
    pub native: Native,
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
            (State::Starting { bound: false, .. }, Event::Bound(Err(error))) => {
                log::warn!("live: port not bound: {error:?}");
                (State::Idle, vec![C::Refuse(error.into()), C::ShowStatus])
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

/// The video a live streams, as `App` prepared it (code structure T038): the held source's size,
/// rate, format and range, the output below it the Quality asks for, and the choices it was
/// prepared with (the settings in effect, the held cast's pick).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub video: SourceVideo,
    pub lower: Option<Lower>,
    pub choices: Choices,
}

/// What `App` lets go of for the live ([`Note::LiveReleasing`]).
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
    /// At the app's exit: the pipeline, the server and the router openings stopped in place.
    Exit,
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
}

impl Apply for Edit {
    fn apply(&self, settings: &mut settings::Settings) {
        match self {
            Self::Display(display) => settings.overlay.live = *display,
            Self::Openings(event) => router::record(&mut settings.live.openings, event),
        }
    }
}

/// What the live publishes: its machine (where it is, its status, the choices applied), the
/// sources the running mix holds, and whether the app may quit (read by `App` until the Stream
/// panel and the source glue move).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Published {
    pub machine: Machine,
    pub mixed: Vec<Mixed>,
    /// The live has ended after a quit, or was not running: the app may exit.
    pub quit: bool,
}

/// A live event with what the sleep check measures as it is handled: `platform::uptime` and the
/// chunks the server has sent (research R16 "Sleep"; `uptime` counts the time the PC slept, the
/// event's `Instant` may not).
#[derive(Debug)]
pub struct Input {
    pub event: Event,
    pub uptime: Duration,
    pub chunks: u64,
}

/// The live feature: the machine and what waits around it.
#[derive(Debug, Default)]
pub struct Live {
    machine: Machine,
    /// The source `App` prepared and holds for the live, for the next pipeline.
    source: Option<Box<Source>>,
    /// `App` holds sources for the live: they are let go once it is idle again.
    holds: bool,
    /// The port of the last start, for "Port <n> unavailable." (FR-033).
    port: u16,
    /// The password the server has: the applied one, whatever the settings hold when the pipeline
    /// is built.
    password: String,
    /// The encoder of the last pipeline built, left out of the table when it fails.
    encoder: Option<&'static str>,
    /// A pipeline was built and runs.
    built: bool,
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
    /// `platform::uptime` and the server's chunks at the last event, to notice a sleep.
    seen: (Duration, u64),
    /// `App` is letting the sources go: the machine's steps wait for [`Event::Released`], in order.
    releasing: Option<Release>,
    held: VecDeque<Step>,
    /// The events a step gives back (a pipeline that did not start), handled after the steps.
    later: VecDeque<Event>,
    /// The footer's next second, and the next sleep check, while not idle.
    status_at: Option<Instant>,
    /// The machine asked to quit.
    quit: bool,
}

/// The step that waits for `App` to let go of the live's sources first, and what it lets go of:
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

    /// Runs the machine's steps in order; at the first that waits for the sources' release, `App`
    /// is asked to let them go and it and the rest wait for [`Event::Released`].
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

    /// `App` let the sources go: the step that waited for it runs, then the rest in order.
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
            Step::OpenSources if self.built => vec![Out::Tell(Note::LiveBuilt)],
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

    /// `BuildPipeline`: the live `Recorder` on the server's input, with the live's encoder from
    /// the shared table; what runs is applied (no category pending).
    fn build(&mut self, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Some(source) = self.source.as_deref().filter(|_| self.server) else {
            self.later.push_back(Event::SourceError("no source".into()));
            return Vec::new();
        };
        let Some(encoder) = ctx.facts.recording.live_encoder else {
            log::warn!("live: no H.264 encoder");
            self.later.push_back(Event::EncoderFailed);
            return Vec::new();
        };
        let (video, lower) = (source.video, source.lower);
        let mut applied = source.choices.clone();
        // What really runs: the server's password.
        applied.live.password.clone_from(&self.password);
        let in_effect = applied.live.clone();
        self.machine.set_applied(applied);
        self.mixed = mixed(&in_effect);
        let kind = ctx
            .facts
            .screen_source
            .get(Consumer::Live)
            .map_or("device", |held| held.target.kind());
        self.encoder = Some(encoder.element);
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

    /// A pipeline error as the machine's event, handled after the steps; a failed encoder leaves
    /// the table for this run (shared with the recording, recording research R4).
    fn failure(&mut self, error: RecordError) -> Vec<Out<Command, Edit>> {
        self.built = false;
        match error {
            RecordError::EncoderFailed => {
                let element = self.encoder.unwrap_or_default();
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

    /// One event: the feature's own, or the machine's.
    fn event(&mut self, event: Event, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        match event {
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
                RecordEvent::Size(_) | RecordEvent::Finished => Vec::new(),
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
            event => self.machine_event(event, ctx),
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
    /// then, back to idle with nothing built, the sources `App` held are let go.
    fn handle(&mut self, input: Input, ctx: &Ctx) -> Vec<Out<Command, Edit>> {
        let Input { event, uptime, chunks } = input;
        let seen = (uptime, chunks);
        let before = std::mem::replace(&mut self.seen, seen);
        let (gap, chunks) = (seen.0.saturating_sub(before.0), seen.1.saturating_sub(before.1));
        if !self.machine.is_idle() && slept(gap, chunks) {
            log::info!("live: the PC slept: {} s with {chunks} chunk(s)", gap.as_secs());
            self.later.push_back(Event::Sleep);
        }
        self.later.push_back(event);
        let mut outs = Vec::new();
        while let Some(event) = self.later.pop_front() {
            outs.extend(self.event(event, ctx));
            if self.later.is_empty() && self.settled() {
                self.later.push_back(Event::Ended);
            }
        }
        if self.machine.is_idle() && !self.built && self.holds && self.releasing.is_none() {
            self.releasing = Some(Release::All);
            self.source = None;
            outs.push(Out::Tell(Note::LiveReleasing(Release::All)));
        }
        self.status_at = self.next_status(ctx.now);
        outs
    }

    /// The start's limit, the quit's, and the footer's next second.
    fn next_wake(&self) -> Option<Instant> {
        [self.machine.start_by(), self.machine.quit_by(), self.status_at]
            .into_iter()
            .flatten()
            .min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.live = Published {
            machine: self.machine.clone(),
            mixed: self.mixed.clone(),
            quit: self.quit,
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
        crate::stream_panel::whole_fps(running),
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
/// largest), else its largest.
pub fn open_mode(modes: &[capture::Mode], resolution: Option<u32>, fps: Option<u32>) -> Option<capture::Mode> {
    let largest = crate::stream_panel::largest_mode(modes)?;
    let height = resolution.unwrap_or(largest.height);
    let rate = fps.unwrap_or_else(|| crate::stream_panel::whole_fps(largest));
    modes
        .iter()
        .filter(|m| m.height >= height && crate::stream_panel::whole_fps(m) >= rate)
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
/// settings in effect (`stream_panel::live_in_effect`: a picked window's list).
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
            let commands = machine.handle(Event::Bound(Err(error)), at);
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
        let commands = machine.handle(Event::Bound(Err(error.into())), at);
        // No sound, the panel left open and nothing to release; the notice leads to the Port row.
        assert_eq!(commands, [C::Refuse(Refusal::PortInUse), C::ShowStatus]);
        assert_eq!(Refusal::PortInUse.action(), Some(Action::Settings));
        // The next Go live asks for the port again.
        assert!(machine.is_idle());
        assert_eq!(machine.handle(go(GoFrom::Panel), at), [C::StartServer, C::ShowStatus]);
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
    fn a_sleep_is_a_gap_the_chunks_do_not_fill() {
        // A tick as any other, and one of an Apply, with no chunk.
        assert!(!slept(secs(1), 10));
        assert!(!slept(secs(1), 0));
        // 20 s asleep: the chunks of the second before it and of the wake.
        assert!(slept(secs(21), 12));
        // The app was busy for 20 s; the encoder was not.
        assert!(!slept(secs(20), 200));
        assert!(!slept(SLEEP_LIMIT, 0));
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
        let encoder = Encoder {
            codec: Codec::H264,
            element: "x264enc",
            vendor: Vendor::Software,
        };
        let on_bytes: OnBytes = std::sync::Arc::new(|_: &[u8]| {});
        let auto = plan(&source, None, encoder, None, Vec::new(), on_bytes.clone());
        assert!(matches!(auto.output, Output::Stream { .. }));
        assert_eq!(auto.tracks, Tracks::MixOnly);
        assert_eq!(auto.audio_kbps, 128);
        assert!(auto.live);
        assert_eq!((auto.width, auto.height, auto.fps), (1920, 1080, 60));
        assert_eq!(auto.input_size, None);
        assert_eq!(auto.input_matrix, Some(capture::Matrix::Bt601));
        // Automatic: research R10's table, 1080p60 = 6 Mbps.
        assert_eq!(auto.bitrate_kbps, 6000);
        let set = plan(&source, None, encoder, Some(12), Vec::new(), on_bytes.clone());
        assert_eq!(set.bitrate_kbps, 12_000);

        // A lower size: the source's is the input's, scaled; automatic for 720p30.
        let lower = Lower {
            width: 1280,
            height: 720,
            fps: 30,
        };
        let scaled = plan(&source, Some(lower), encoder, None, Vec::new(), on_bytes.clone());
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
        let encoder = Encoder {
            codec: record::encoders::Codec::H264,
            element: "nvh264enc",
            vendor: record::encoders::Vendor::Nvidia,
        };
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
        let open = |resolution, fps| open_mode(&modes, resolution, fps).map(|m| m.text());
        // Nothing chosen: the largest.
        assert_eq!(open(None, None).as_deref(), Some("3840x2160@30"));
        assert_eq!(open(Some(720), Some(60)).as_deref(), Some("1280x720@59.94"));
        assert_eq!(open(Some(720), Some(120)).as_deref(), Some("1280x720@120"));
        assert_eq!(open(Some(1080), Some(30)).as_deref(), Some("1920x1080@30"));
        assert_eq!(open(Some(480), None).as_deref(), Some("640x480@30"));
        // None gives it: the largest.
        assert_eq!(open(Some(1440), Some(60)).as_deref(), Some("3840x2160@30"));
        assert_eq!(open_mode(&[], None, None), None);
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
    fn on_at(live: &mut Live, event: Event, now: Instant, uptime: Duration, chunks: u64) -> Outs {
        use record::encoders::{Codec, Vendor};
        let settings = settings::Settings::default();
        let mut facts = Facts::default();
        facts.recording.live_encoder = Some(Encoder {
            codec: Codec::H264,
            element: "x264enc",
            vendor: Vendor::Software,
        });
        let ctx = Ctx {
            now,
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        live.handle(Input { event, uptime, chunks }, &ctx)
    }

    /// An event with no time slept.
    fn on(live: &mut Live, event: Event, now: Instant) -> Outs {
        on_at(live, event, now, Duration::ZERO, 0)
    }

    fn said(outs: &Outs) -> Vec<&'static str> {
        outs.iter()
            .map(|out| match out {
                Out::Do(Command::StartServer { .. }) => "start-server",
                Out::Do(Command::Build { .. }) => "build",
                Out::Do(Command::Drop) => "drop",
                Out::Do(Command::OpenRouter { .. }) => "open-router",
                Out::Do(Command::RemoveOpenings) => "remove-openings",
                Out::Do(Command::Restart { .. }) => "restart",
                Out::Do(Command::StopServer) => "stop-server",
                Out::Do(Command::Show(_)) => "show",
                Out::Do(Command::OpenPanel) => "open-panel",
                Out::Do(Command::ClosePanel) => "close-panel",
                Out::Do(Command::Clean { .. }) => "clean",
                Out::Do(Command::Exit) => "exit",
                Out::Save(Edit::Display(_)) => "save-display",
                Out::Save(Edit::Openings(_)) => "save-openings",
                Out::Tell(Note::LiveStarting) => "starting",
                Out::Tell(Note::LiveBound(true)) => "bound",
                Out::Tell(Note::LiveBound(false)) => "not-bound",
                Out::Tell(Note::LiveBuilt) => "built",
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
    fn feature_live(at: Instant) -> Live {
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
        let outs = on(&mut live, Event::Bound(Err(BindError::InUse)), at);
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
        let outs = on(&mut live, Event::BuildFailed(RecordError::EncoderFailed), at);
        assert_eq!(said(&outs), ["encoder-failed", "stop-server", "releasing"]);
        assert!(matches!(&outs[0], Out::Tell(Note::LiveEncoderFailed("x264enc"))));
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
        // Awake: 20 s with 200 chunks.
        let outs = on_at(&mut live, Event::Tick, at + secs(20), secs(20), 200);
        assert_eq!(said(&outs), ["show", "shown"]);
        // 60 s more with 10 chunks: a sleep.
        let outs = on_at(&mut live, Event::Tick, at + secs(80), secs(80), 210);
        assert_eq!(
            said(&outs),
            ["sound-stop", "ended", "stop-server", "remove-openings", "releasing"]
        );
        assert!(matches!(&outs[1], Out::Tell(Note::LiveEnded(Reason::Sleep))));
    }

    #[test]
    fn the_router_s_word_reaches_access_and_its_openings_are_saved() {
        let at = Instant::now();
        let mut live = feature_live(at);
        let found = router::State {
            router: None,
            pinhole: None,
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
        assert_eq!(settings.live.openings, [opening]);
        // Once the openings are removed, what the router says is no longer the live's.
        on(&mut live, Event::Stop(StopFrom::Button), at);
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
        facts.recording.live_encoder = Some(Encoder {
            codec: record::encoders::Codec::H264,
            element: "x264enc",
            vendor: record::encoders::Vendor::Software,
        });
        let ctx = Ctx {
            now: at,
            wall: std::time::SystemTime::UNIX_EPOCH,
            settings: &settings,
            facts: &facts,
            os: crate::core::Os::Windows,
        };
        let input = Input {
            event: Event::Bound(Ok(())),
            uptime: Duration::ZERO,
            chunks: 0,
        };
        let outs = live.handle(input, &ctx);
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
        // The tray's Live when idle opens the panel in the window.
        assert_eq!(
            said(&on(&mut live, Event::Stop(StopFrom::Tray), at)),
            ["open-panel", "window"]
        );
        // A quit when idle: the app may exit.
        on(&mut live, Event::Quit, at);
        let mut facts = Facts::default();
        live.publish(&mut facts);
        assert!(facts.live.quit && live.quit_ready());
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
        assert!(!io.current(&served()));
        let started = Event::Recorder {
            serial: 1,
            event: RecordEvent::Started,
        };
        assert!(!io.current(&started));
        assert!(io.current(&Event::Tick));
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
}
