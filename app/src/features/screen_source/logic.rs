//! The screen and window source (recording T040, direct link T046; code structure T031): the
//! screen, window (Windows, recording research R7) or portal cast (Linux, research R9) the recording
//! or the live holds, from Start or Go live until the end. A screen or window session belongs to
//! the screen hub (`crate::services::screens`, direct link research R12), shared by the two
//! consumers; a portal cast is the consumer's own (R12: casts are not shared).
//!
//! Start and Go live wait for the source: the portal's answer (Linux), the session's `Playing` (at
//! most [`OPEN_WAIT`]), then its first frame (at most [`FRAME_WAIT`]: a static window may give none
//! for seconds, research R7), so the file does not begin with seconds of nothing. The plan's size
//! is the source's own: the session opens at the listed size and, when `Playing` reports another
//! (a window with its title bar, a portal window, which the portal gives no size for), opens again
//! at that size once; not for a minimized window, whose capture is only its minimized caption: it
//! keeps its restored size and, with no frame at Start, the recording begins with a black frame the
//! feeder repeats until the window is restored (FR-013). The full-rate capture gives a minimized
//! window nothing, not even `Playing`: it is ready at once (hardening FR-010). A session the other
//! consumer opened first is joined at its size (research R12).
//!
//! While it runs: a minimized window makes the feeder repeat the last frame (FR-013); a closed one
//! is "Window closed"; a screen that leaves is the source missing (FR-013a), opened again by the hub
//! when the screen list shows its path again, its first frame the source back; the portal's stop is
//! "Sharing stopped". What changed reaches the recording and the live as [`Note::HeldScreenChanged`];
//! they choose the source and ask for it ([`Event::Hold`]), the executor opens or joins it and
//! answers [`Event::Held`].

use std::time::{Duration, Instant};

use capture::ScreenEvent;
use record::pipeline::InputMemory;

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::live::logic::Native;
use crate::features::recording::logic::{self as recording, ShownName, SourceVideo};
use crate::services::screens::{self, Consumer, What};

/// How long Start and Go live wait for the session to play.
pub const OPEN_WAIT: Duration = Duration::from_secs(5);
/// How long they wait for the first frame once the session plays.
pub const FRAME_WAIT: Duration = Duration::from_secs(1);
/// The size a portal stream opens at when the portal gives none; `Playing` gives the real one.
pub const PORTAL_SIZE: (u32, u32) = (1920, 1080);

/// The consumers, in the order an event reaches them.
const CONSUMERS: [Consumer; 2] = [Consumer::Recording, Consumer::Live];

/// What the held source captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A screen or window, through the screen hub.
    Screen(screens::Source),
    Portal,
}

impl Target {
    /// The same source: a screen by its path (FR-014), whatever its current handle.
    pub fn same(&self, other: &Target) -> bool {
        match (self, other) {
            (Target::Screen(a @ screens::Source::Monitor { .. }), Target::Screen(b)) => a.key() == b.key(),
            _ => self == other,
        }
    }

    /// The hub's key of a screen or window.
    pub fn key(&self) -> Option<screens::Key> {
        match self {
            Target::Screen(source) => Some(source.key()),
            Target::Portal => None,
        }
    }

    /// The stats line's `src` (contracts/stats.md).
    pub fn kind(&self) -> &'static str {
        match self {
            Target::Screen(screens::Source::Monitor { .. }) => "screen",
            Target::Screen(screens::Source::Window { .. }) => "window",
            Target::Portal => "portal",
        }
    }
}

/// Where Start or Go live is with the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Linux: the portal's answer (at once with a valid token; the picker waits for the user).
    Casting,
    /// The session opens; Start gives up at the instant.
    Opening(Instant),
    /// The session plays; Start goes on without a frame at the instant.
    Framing(Instant),
    /// Start can plan; then the recording or the live runs.
    Ready,
    /// The source cannot be had: told once, until the consumer lets it go.
    Failed,
}

/// The screen, window or cast a consumer holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub target: Target,
    /// Its shown name, for **View in preview**'s toolbar and states (FR-015).
    pub name: ShownName,
    pub stage: Stage,
    /// The source's own size and rate, rounded to even (`recording::screen_video`).
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub memory: InputMemory,
    /// Linux: the restore token of the portal's pick, what tells one pick from another.
    pub token: String,
    /// The Resolution and FPS choices at Start (FR-023): the session's output and the plan are the
    /// source's own narrowed by them (`recording::narrowed`).
    pub choices: (Option<u32>, Option<u32>),
    /// Windows: the graphics card its session is asked to capture on, the encoder's; none for the
    /// default one. A session the other consumer opened keeps its own (compatibility FR-004).
    pub card: Option<i64>,
    /// The session already opened again at the size `Playing` gave.
    pub resized: bool,
    /// Its session gives about 60 frames a second at most (compatibility FR-005a).
    pub capped: bool,
    /// The session is the other consumer's: its size is this source's, never reopened.
    pub joined: bool,
    /// The open session's number: its events and frames carry it.
    pub number: u64,
    /// Linux: the number of the portal session it holds, whose events carry it.
    pub cast_serial: Option<u64>,
    /// The portal closed the session (its `Closed`): nothing to hand back to the panel.
    pub cast_ended: bool,
}

impl Hold {
    /// A source about to open: `own` is its listed size and rate.
    pub fn new(
        target: Target,
        name: ShownName,
        own: (u32, u32, u32),
        memory: InputMemory,
        choices: (Option<u32>, Option<u32>),
    ) -> Self {
        let video = recording::screen_video(own.0, own.1, own.2, memory);
        Self {
            target,
            name,
            stage: Stage::Casting,
            width: video.width,
            height: video.height,
            fps: video.fps,
            memory,
            token: String::new(),
            choices,
            card: None,
            resized: false,
            capped: false,
            joined: false,
            number: 0,
            cast_serial: None,
            cast_ended: false,
        }
    }

    /// What the session hands over and the plan records.
    pub fn video(&self) -> SourceVideo {
        let own = recording::screen_video(self.width, self.height, self.fps, self.memory);
        recording::narrowed(own, self.choices.0, self.choices.1)
    }

    /// [`Self::video`] as the hub's size.
    pub fn size(&self) -> screens::Size {
        let out = self.video();
        screens::Size {
            width: out.width,
            height: out.height,
            fps: out.fps,
        }
    }

    /// The source's own height and rate, what Resolution and FPS start from (a joined session's).
    pub fn native(&self) -> Native {
        Native {
            height: self.height,
            fps: self.fps,
        }
    }

    /// The portal's pick, by its token.
    pub fn portal_token(&self) -> Option<&str> {
        (self.target == Target::Portal).then_some(self.token.as_str())
    }

    /// Start or Go live waits for it.
    pub fn waiting(&self) -> bool {
        self.stage != Stage::Ready
    }

    /// The hub's answer to the hold: a new session waits to play; the other consumer's session
    /// gives its size (this one's source, never reopened, research R12) and is ready once it gave
    /// a frame. Whether it is ready.
    pub fn acquired(&mut self, acquired: screens::Acquired, now: Instant) -> bool {
        match acquired {
            screens::Acquired::Opened { number } => {
                self.number = number;
                self.stage = Stage::Opening(now + OPEN_WAIT);
                false
            }
            screens::Acquired::Joined { number, size, seen } => {
                self.number = number;
                (self.width, self.height, self.fps) = (size.width, size.height, size.fps);
                (self.choices, self.resized, self.joined) = ((None, None), true, true);
                self.capped = seen.capped;
                if seen.first_frame {
                    self.stage = Stage::Ready;
                    true
                } else {
                    self.stage = if seen.playing.is_some() {
                        Stage::Framing(now + FRAME_WAIT)
                    } else {
                        Stage::Opening(now + OPEN_WAIT)
                    };
                    false
                }
            }
        }
    }

    /// The portal's stream: its name, and the size it gives (a window's comes from its stream:
    /// `Playing` resizes once); its session opens now.
    pub fn stream_from(&mut self, name: ShownName, window: bool, (width, height): (u32, u32), now: Instant) {
        self.name = name;
        if width > 0 && height > 0 {
            let video = recording::screen_video(width, height, self.fps, self.memory);
            (self.width, self.height) = (video.width, video.height);
        }
        if window {
            self.resized = false;
        }
        self.stage = Stage::Opening(now + OPEN_WAIT);
    }

    /// The live's source with another Resolution or FPS (an Apply, direct link FR-006): opened
    /// again at its own `own` size narrowed by `choices` when the live holds it `alone`; a session
    /// the recording shares keeps its size and the live's pipeline scales it down (research R12).
    /// Whether it opens again (its session is then opened by the caller).
    pub fn reapply(&mut self, own: (u32, u32, u32), choices: (Option<u32>, Option<u32>), alone: bool) -> bool {
        if !alone || !(self.joined || self.choices != choices) {
            return false;
        }
        if self.target != Target::Portal {
            let video = recording::screen_video(own.0, own.1, own.2, self.memory);
            (self.width, self.height, self.fps) = (video.width, video.height, video.fps);
            self.resized = false;
        }
        (self.choices, self.joined) = (choices, false);
        true
    }
}

/// The recording's and the live's holds: what the screen source publishes (read by the
/// recording, the live and the view, and for the stats lines' tap drops).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holds {
    pub recording: Option<Hold>,
    pub live: Option<Hold>,
}

impl Holds {
    /// The source `consumer` holds.
    pub fn get(&self, consumer: Consumer) -> Option<&Hold> {
        match consumer {
            Consumer::Recording => self.recording.as_ref(),
            Consumer::Live => self.live.as_ref(),
        }
    }

    fn slot(&mut self, consumer: Consumer) -> &mut Option<Hold> {
        match consumer {
            Consumer::Recording => &mut self.recording,
            Consumer::Live => &mut self.live,
        }
    }

    /// Who holds the portal session `serial`.
    pub fn by_serial(&self, serial: u64) -> Option<Consumer> {
        CONSUMERS
            .into_iter()
            .find(|&consumer| self.get(consumer).is_some_and(|hold| hold.cast_serial == Some(serial)))
    }
}

/// What changed for the consumer of a held screen, window or cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It gives frames (or played long enough without one): Start or Go live comes again.
    Ready,
    /// It cannot be had: Start or Go live is refused ("No source to record", "No source to
    /// stream"; an Apply ends the live).
    Failed,
    /// The window closed while it ran.
    Closed,
    /// The portal's sharing stopped while it ran.
    Stopped,
    /// The screen left while it ran: the last frame holds, the hub opens it again when listed.
    Missing,
    /// The missing screen gave a frame again.
    Back,
    /// The window was minimized (true) or restored.
    Minimized(bool),
    /// Its session opened again with another number: **View in preview** follows.
    Reopened,
    /// The portal's picker was closed without a choice.
    Cancelled,
}

/// What the portal reported, without its stream (the executor keeps it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CastNews {
    /// The picker was answered: the stream's name and kind, its size (0 when not given), and the
    /// token that replaces the saved one.
    Started {
        name: ShownName,
        window: bool,
        size: (u32, u32),
        token: Option<String>,
    },
    Cancelled,
    Closed,
    Unavailable,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `consumer` asks for this source (Start, Go live, an Apply; told by the recording or the live): the
    /// executor opens or joins it, a portal cast from the panel's lent stream or from the hold's
    /// token, and answers [`Event::Held`].
    Hold {
        consumer: Consumer,
        hold: Box<Hold>,
    },
    /// The live's source opens again at another size (an Apply, direct link FR-006): `hold` is it
    /// with its new size and stage; the executor opens the session again and answers
    /// [`Event::Held`].
    Reopen {
        consumer: Consumer,
        hold: Box<Hold>,
    },
    /// `consumer` holds this source (the executor's answer to a hold or a reopen); one that already
    /// gives frames is ready at once.
    Held {
        consumer: Consumer,
        hold: Box<Hold>,
    },
    /// `consumer` lets its source go: its tap stops pushing, it leaves the hub, and its portal
    /// session, still alive, goes back to the panel's tab (the recording's and the live's release,
    /// through the routing table).
    Release(Consumer),
    /// An event of screen session `number`: the hub's, or a portal's.
    Screen {
        number: u64,
        event: ScreenEvent,
    },
    /// The first frame of screen session `number`.
    Frame {
        number: u64,
    },
    /// An event of the portal session `serial`.
    Cast {
        serial: u64,
        news: CastNews,
    },
    /// `consumer`'s session opened again as `number` (the executor's answer).
    Opened {
        consumer: Consumer,
        number: u64,
    },
    /// `consumer`'s pipeline was built: the source it holds feeds its video, starting black when it
    /// gave no frame yet; the live's pages show a window minimized already (FR-007 of direct link).
    Feed(Consumer),
    /// `consumer`'s pipeline stops taking frames (an Apply): the source stays held.
    Unfeed(Consumer),
    /// **View in preview** takes (`true`) or lets go of the frames of the source `consumer` holds
    /// (the view's `ViewTap`).
    View(Consumer, bool),
    Tick,
}

/// What the hub's session is for a consumer, read by the executor as an event is handled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probe {
    /// The window is minimized.
    pub minimized: bool,
    /// The consumer holds the session alone (a portal's always).
    pub alone: bool,
    /// The session gave a frame.
    pub framed: bool,
    /// The session gives about 60 frames a second at most.
    pub capped: bool,
}

/// What the screen hub did with an event and what it reports, read by the executor as the event is
/// handled: the hub keeps the sessions' state (what they reported, the windows' checks, the
/// missing screens' return), so its bookkeeping comes before the decision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// The event was a hub session's loss, which reaches the consumers only as `changes`.
    pub took: bool,
    /// What happened to the hub's sessions: a loss, a missing screen back, the checks of a tick.
    pub changes: Vec<screens::Change>,
    pub recording: Probe,
    pub live: Probe,
    /// When the hub next checks a window or a missing screen.
    pub wake: Option<Instant>,
}

impl Report {
    fn probe(&self, consumer: Consumer) -> Probe {
        match consumer {
            Consumer::Recording => self.recording,
            Consumer::Live => self.live,
        }
    }
}

/// An event with what the hub reports.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub event: Event,
    pub report: Report,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `consumer` holds this source: the hub's screen or window acquired, or the portal's cast taken
    /// from the panel's lent stream or started from the hold's token. The executor answers
    /// [`Event::Held`].
    Hold { consumer: Consumer, hold: Box<Hold> },
    /// Opens `consumer`'s session again at `hold`'s size (its screen or window through the hub, or
    /// a new session on the portal's stream). The executor answers [`Event::Held`] with its number.
    Reopen { consumer: Consumer, hold: Box<Hold> },
    /// Opens `consumer`'s session again at `size`: the hub's screen or window `key`, or (none) a
    /// new session on the portal's stream. The executor answers [`Event::Opened`].
    Open {
        consumer: Consumer,
        key: Option<screens::Key>,
        size: screens::Size,
    },
    /// `consumer`'s source feeds its pipeline, a black frame first unless it is `framed`.
    Feed { consumer: Consumer, framed: bool },
    /// `consumer`'s source stops feeding its pipeline; it stays held.
    Detach(Consumer),
    /// `consumer` lets its source go: the hub's screen or window `key`, or (none) its portal
    /// session `serial`, which goes back to the panel's tab unless it `ended`.
    Release {
        consumer: Consumer,
        key: Option<screens::Key>,
        serial: Option<u64>,
        ended: bool,
    },
    /// The view tap on `consumer`'s session: the hub's screen or window `key`, or (none) the
    /// portal's stream; made when `on`, else dropped.
    View {
        consumer: Consumer,
        key: Option<screens::Key>,
        on: bool,
    },
}

/// The settings the screen source saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// The portal's pick for `consumer`, by its restore token.
    Token(Consumer, String),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut settings::Settings) {
        match self {
            Edit::Token(Consumer::Recording, token) => settings.recording.portal_token.clone_from(token),
            Edit::Token(Consumer::Live, token) => settings.live.portal_token.clone_from(token),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

fn changed(consumer: Consumer, change: Change) -> Out<Command, Edit> {
    Out::Tell(Note::HeldScreenChanged(consumer, change))
}

#[derive(Debug, Default)]
pub struct ScreenSource {
    holds: Holds,
    /// When the hub next checks (its [`Report::wake`]).
    hub_wake: Option<Instant>,
}

impl ScreenSource {
    /// The sources held, for the executor's reading of the hub.
    pub fn holds(&self) -> &Holds {
        &self.holds
    }

    /// `consumer`'s pipeline was built (`probe`: its source as the hub reports it): the source
    /// held feeds it; the live's pages show whether its window is minimized (not without a screen
    /// source: a device after a minimized window, an Apply's).
    fn feed(&self, consumer: Consumer, probe: Probe) -> Outs {
        let held = self.holds.get(consumer).is_some();
        let mut outs = Vec::new();
        if held {
            outs.push(Out::Do(Command::Feed {
                consumer,
                framed: probe.framed,
            }));
        }
        if consumer == Consumer::Live {
            outs.push(Out::Tell(Note::LiveMinimized(held && probe.minimized)));
        }
        outs
    }

    /// The source gives frames (or played long enough without one).
    fn ready(&mut self, consumer: Consumer) -> Outs {
        let Some(hold) = self.holds.slot(consumer).as_mut() else {
            return Vec::new();
        };
        hold.stage = Stage::Ready;
        let out = hold.video();
        log::info!(
            "{}: {:?} ready at {}x{}@{}",
            consumer.name(),
            hold.target,
            out.width,
            out.height,
            out.fps
        );
        vec![changed(consumer, Change::Ready)]
    }

    /// The source cannot be had; told once.
    fn failed(&mut self, consumer: Consumer) -> Outs {
        match self.holds.slot(consumer).as_mut() {
            Some(hold) if hold.stage != Stage::Failed => {
                hold.stage = Stage::Failed;
                vec![changed(consumer, Change::Failed)]
            }
            _ => Vec::new(),
        }
    }

    /// The source went away: a window closed, a portal session lost or stopped. Before it gave
    /// frames, it failed.
    fn gone(&mut self, consumer: Consumer) -> Outs {
        let Some(hold) = self.holds.get(consumer) else {
            return Vec::new();
        };
        let who = consumer.name();
        if hold.stage == Stage::Failed {
            return Vec::new();
        }
        if hold.stage != Stage::Ready {
            log::warn!("{who}: {:?} gone before it gave frames", hold.target);
            return self.failed(consumer);
        }
        let change = match hold.target {
            Target::Screen(screens::Source::Window { .. }) => {
                log::info!("{who}: the window closed");
                Change::Closed
            }
            Target::Portal => {
                log::info!("{who}: the sharing stopped");
                Change::Stopped
            }
            Target::Screen(screens::Source::Monitor { .. }) => {
                log::warn!("{who}: {:?} missing; the last frame holds", hold.target);
                Change::Missing
            }
        };
        vec![changed(consumer, change)]
    }

    /// The hub lost the screen or window for now (a screen left, the graphics device was lost):
    /// before frames came, it failed; else the last frame holds and the hub opens it again
    /// (FR-013a, hardening FR-006).
    fn missing(&mut self, consumer: Consumer) -> Outs {
        let Some(hold) = self.holds.get(consumer) else {
            return Vec::new();
        };
        let who = consumer.name();
        if hold.stage == Stage::Failed {
            return Vec::new();
        }
        if hold.stage != Stage::Ready {
            log::warn!("{who}: {:?} lost before it gave frames", hold.target);
            return self.failed(consumer);
        }
        log::warn!("{who}: {:?} missing; the last frame holds", hold.target);
        vec![changed(consumer, Change::Missing)]
    }

    /// A change of a hub session, for each consumer that holds it.
    fn hub_changed(&mut self, change: &screens::Change, now: Instant) -> Outs {
        let mut outs = Vec::new();
        for &consumer in &change.consumers {
            let Some(hold) = self
                .holds
                .get(consumer)
                .filter(|hold| hold.target.key().as_ref() == Some(&change.key))
            else {
                continue;
            };
            let who = consumer.name();
            outs.extend(match change.what {
                What::Minimized | What::Restored => {
                    let minimized = change.what == What::Minimized;
                    log::info!(
                        "{who}: the window is {}",
                        if minimized { "minimized" } else { "restored" }
                    );
                    vec![changed(consumer, Change::Minimized(minimized))]
                }
                What::Gone => self.gone(consumer),
                What::Missing => self.missing(consumer),
                What::Reopened { number } => {
                    if let Some(hold) = self.holds.slot(consumer).as_mut() {
                        hold.number = number;
                        // Another way to capture it: its own time to play.
                        if let Stage::Opening(at) = &mut hold.stage {
                            *at = now + OPEN_WAIT;
                        }
                    }
                    vec![changed(consumer, Change::Reopened)]
                }
                What::Back => {
                    log::info!("{who}: {:?} back", hold.target);
                    vec![changed(consumer, Change::Back)]
                }
            });
        }
        outs
    }

    fn hub_changes(&mut self, changes: &[screens::Change], now: Instant) -> Outs {
        changes
            .iter()
            .flat_map(|change| self.hub_changed(change, now))
            .collect()
    }

    /// The session `consumer` holds plays at the source's own size: Start or Go live goes on once
    /// the first frame came. The session opens again at the size `Playing` gave, once, when the
    /// consumer opened it and holds it alone (another consumer planned its pipeline at the
    /// session's size): not for a minimized window, whose capture is only its caption.
    fn playing(
        &mut self,
        consumer: Consumer,
        (width, height, fps): (u32, u32, u32),
        probe: Probe,
        now: Instant,
    ) -> Outs {
        let Some(hold) = self.holds.slot(consumer).as_mut() else {
            return Vec::new();
        };
        let Stage::Opening(_) = hold.stage else {
            return Vec::new();
        };
        if !hold.joined {
            let own = recording::screen_video(width, height, fps, hold.memory);
            if width > 0
                && height > 0
                && (own.width, own.height) != (hold.width, hold.height)
                && !hold.resized
                && !probe.minimized
                && probe.alone
            {
                log::info!(
                    "{}: the source is {}x{}, not {}x{}: opening it at its size",
                    consumer.name(),
                    own.width,
                    own.height,
                    hold.width,
                    hold.height
                );
                (hold.width, hold.height, hold.resized) = (own.width, own.height, true);
                hold.stage = Stage::Opening(now + OPEN_WAIT);
                return vec![Out::Do(Command::Open {
                    consumer,
                    key: hold.target.key(),
                    size: hold.size(),
                })];
            }
            // A joined session hands over at its own rate, kept.
            hold.fps = own_fps(hold.fps, hold.video().fps, fps);
        }
        if probe.framed {
            self.ready(consumer)
        } else {
            hold.stage = Stage::Framing(now + FRAME_WAIT);
            Vec::new()
        }
    }

    /// An event of screen session `number`, for each consumer that holds it.
    fn screen(&mut self, number: u64, event: &ScreenEvent, report: &Report, now: Instant) -> Outs {
        if report.took {
            return self.hub_changes(&report.changes, now);
        }
        let holders: Vec<Consumer> = CONSUMERS
            .into_iter()
            .filter(|&consumer| self.holds.get(consumer).is_some_and(|hold| hold.number == number))
            .collect();
        if holders.is_empty() {
            log::debug!("screens: {event:?} of a session no one holds left out");
        }
        let mut outs = Vec::new();
        for consumer in holders {
            outs.extend(match event {
                ScreenEvent::Playing { width, height, fps } => {
                    log::info!("{}: session {number} plays {width}x{height}@{fps}", consumer.name());
                    self.playing(consumer, (*width, *height, *fps), report.probe(consumer), now)
                }
                ScreenEvent::Lost => self.gone(consumer),
                // The hub's `capped`, which comes with the report.
                ScreenEvent::TurnedToWgc => Vec::new(),
                ScreenEvent::Error(text) => {
                    log::warn!("{}: session {number}: {text}", consumer.name());
                    self.gone(consumer)
                }
            });
        }
        outs
    }

    /// The first frame of screen session `number`: Start or Go live goes on, then a missing screen
    /// is back.
    fn frame(&mut self, number: u64, changes: &[screens::Change], now: Instant) -> Outs {
        let mut outs = Vec::new();
        for consumer in CONSUMERS {
            if self
                .holds
                .get(consumer)
                .is_some_and(|hold| hold.number == number && matches!(hold.stage, Stage::Framing(_)))
            {
                outs.extend(self.ready(consumer));
            }
        }
        outs.extend(self.hub_changes(changes, now));
        outs
    }

    /// An event of the portal session `serial`, the recording's or the live's.
    fn cast(&mut self, serial: u64, news: CastNews, now: Instant) -> Outs {
        let Some(consumer) = self.holds.by_serial(serial) else {
            log::debug!("screens: {news:?} of an old portal session left out");
            return Vec::new();
        };
        let who = consumer.name();
        match news {
            CastNews::Started {
                name,
                window,
                size,
                token,
            } => {
                let Some(hold) = self.holds.slot(consumer).as_mut() else {
                    return Vec::new();
                };
                let mut outs = Vec::new();
                if let Some(token) = token {
                    hold.token.clone_from(&token);
                    outs.push(Out::Save(Edit::Token(consumer, token)));
                }
                hold.stream_from(name, window, size, now);
                outs.push(Out::Do(Command::Open {
                    consumer,
                    key: None,
                    size: hold.size(),
                }));
                outs
            }
            CastNews::Cancelled => {
                log::info!("{who}: the portal's picker was closed");
                vec![changed(consumer, Change::Cancelled)]
            }
            CastNews::Closed => {
                if let Some(hold) = self.holds.slot(consumer).as_mut() {
                    hold.cast_ended = true;
                }
                self.gone(consumer)
            }
            CastNews::Unavailable => {
                log::warn!("{who}: no screen sharing portal");
                self.failed(consumer)
            }
            CastNews::Failed(text) => {
                log::warn!("{who}: the portal failed: {text}");
                self.failed(consumer)
            }
        }
    }

    /// The hub's window checks and missing screens, then Start's and Go live's limits.
    fn tick(&mut self, report: &Report, now: Instant) -> Outs {
        let mut outs = self.hub_changes(&report.changes, now);
        for consumer in CONSUMERS {
            let Some(hold) = self.holds.get(consumer) else {
                continue;
            };
            let who = consumer.name();
            outs.extend(match hold.stage {
                // The full-rate capture gives a minimized window no picture, so no `Playing`: it
                // starts at its restored size without one (hardening FR-010).
                Stage::Opening(_) if report.probe(consumer).minimized => {
                    log::info!("{who}: {:?} minimized; starting without its picture", hold.target);
                    self.ready(consumer)
                }
                Stage::Opening(at) if now >= at => {
                    log::warn!("{who}: {:?} did not play within {OPEN_WAIT:?}", hold.target);
                    self.failed(consumer)
                }
                Stage::Framing(at) if now >= at => {
                    log::info!("{who}: no frame within {FRAME_WAIT:?}; starting without one");
                    self.ready(consumer)
                }
                _ => Vec::new(),
            });
        }
        outs
    }
}

impl ScreenSource {
    /// The consumers whose session gives about 60 frames a second at most.
    fn capped(&self) -> Vec<Consumer> {
        CONSUMERS
            .into_iter()
            .filter(|consumer| self.holds.get(*consumer).is_some_and(|hold| hold.capped))
            .collect()
    }

    /// The consumers whose start waits for their screen, window or cast to give frames.
    fn waits(&self) -> Vec<Consumer> {
        CONSUMERS
            .into_iter()
            .filter(|consumer| self.holds.get(*consumer).is_some_and(Hold::waiting))
            .collect()
    }
}

impl Logic for ScreenSource {
    type Event = Input;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, input: Input, ctx: &Ctx) -> Outs {
        let Input { event, report } = input;
        self.hub_wake = report.wake;
        let before = self.waits();
        let capped = self.capped();
        let probes = [report.recording.capped, report.live.capped];
        let mut outs = match event {
            Event::Hold { consumer, hold } => vec![Out::Do(Command::Hold { consumer, hold })],
            Event::Reopen { consumer, hold } => vec![Out::Do(Command::Reopen { consumer, hold })],
            Event::Held { consumer, hold } => {
                let ready = !hold.waiting();
                *self.holds.slot(consumer) = Some(*hold);
                if ready {
                    vec![changed(consumer, Change::Ready)]
                } else {
                    Vec::new()
                }
            }
            Event::Release(consumer) => match self.holds.slot(consumer).take() {
                Some(held) => {
                    log::info!("{}: {:?} released", consumer.name(), held.target);
                    vec![Out::Do(Command::Release {
                        consumer,
                        key: held.target.key(),
                        serial: held.cast_serial,
                        ended: held.cast_ended,
                    })]
                }
                None => Vec::new(),
            },
            Event::Screen { number, event } => self.screen(number, &event, &report, ctx.now),
            Event::Frame { number } => self.frame(number, &report.changes, ctx.now),
            Event::Cast { serial, news } => self.cast(serial, news, ctx.now),
            Event::Opened { consumer, number } => {
                if let Some(hold) = self.holds.slot(consumer).as_mut() {
                    hold.number = number;
                }
                Vec::new()
            }
            Event::Feed(consumer) => self.feed(consumer, report.probe(consumer)),
            Event::Unfeed(consumer) => match self.holds.get(consumer) {
                Some(_) => vec![Out::Do(Command::Detach(consumer))],
                None => Vec::new(),
            },
            Event::View(consumer, on) => match self.holds.get(consumer) {
                Some(hold) => vec![Out::Do(Command::View {
                    consumer,
                    key: hold.target.key(),
                    on,
                })],
                None => Vec::new(),
            },
            Event::Tick => self.tick(&report, ctx.now),
        };
        // The hub's word on the session held; never taken back while it is held (the probe of a source
        // just held is not read yet).
        for (consumer, probed) in CONSUMERS.into_iter().zip(probes) {
            if let Some(hold) = self.holds.slot(consumer).as_mut() {
                hold.capped |= probed;
            }
        }
        if capped != self.capped() {
            outs.push(Out::Tell(Note::CaptureCapped));
        }
        // "Starting…" follows a consumer's wait for its screen, window or cast.
        for consumer in CONSUMERS {
            if before.contains(&consumer) != self.waits().contains(&consumer) {
                outs.push(Out::Tell(Note::SourceWaiting(consumer)));
            }
        }
        outs
    }

    fn next_wake(&self) -> Option<Instant> {
        CONSUMERS
            .into_iter()
            .filter_map(|consumer| match self.holds.get(consumer)?.stage {
                Stage::Opening(at) | Stage::Framing(at) => Some(at),
                Stage::Casting | Stage::Ready | Stage::Failed => None,
            })
            .chain(self.hub_wake)
            .min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.screen_source = self.holds.clone();
    }
}

/// The source's own rate once its session, opened at `asked`, plays at `plays` (0: not told). A
/// session opened below the source's rate tells the rate it was asked for, which says nothing of
/// the source: Resolution and FPS still start from `own` (FR-010).
fn own_fps(own: u32, asked: u32, plays: u32) -> u32 {
    if plays == 0 || (plays == asked && asked < own) {
        own
    } else {
        plays
    }
}

#[cfg(test)]
mod tests;
