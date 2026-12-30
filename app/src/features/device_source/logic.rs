//! The device source (recording T026, direct link T030; code structure FR-012): a capture device
//! the recording or the live holds in the source hub, one session shared with the preview and the
//! other consumer (recording research R1, direct link research R12). One hold per consumer, from
//! Start or Go live until the end: Start and Go live need the session's format and range, so a
//! device the hub has playing is ready at once and any other opens and is waited for, at most
//! [`START_WAIT`]. A held session that reports an error is the source missing (recording FR-013a,
//! direct link FR-007): the feeder repeats the last frame, the hub reopens the session with its tap
//! when the device is listed again, and its next first frame is the source back.
//!
//! A session event reaches the recording, then the live, then the preview's own session, and a
//! session lost to No signal is retried last (research R8 case 1). The recording and the live choose
//! the device, ask for it and act on what changed; the hold itself is the executor's, which answers with the session's video when it already plays.
//!
//! A device that played (or gave No signal) and fails while still listed is tried again (reliability FR-001 to FR-007,
//! contracts/reconnection.md): one [`Reconnection`] per device, whoever shows or holds it, says when.
//! The preview hears of the try first ([`Note::TryDevice`]); then the hub opens the device only if it
//! is still lost.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use capture::{ColorChoice, Device, DeviceError, Failure, Matrix, Mode, PixelFormat, Range, SessionEvent};
use record::pipeline::InputMemory;

use crate::core::backoff::{Backoff, PREVIEW_LIMIT};
use crate::core::{Ctx, Facts, Logic, NoEdit, Note, Out};
use crate::features::live::logic::Native;
use crate::features::recording::logic::SourceVideo;
use crate::services::screens::Consumer;

/// How long Start and Go live wait for a device opened for them to play.
pub const START_WAIT: Duration = Duration::from_secs(5);

/// The consumers, in the order a session event reaches them (research R8 case 1).
const CONSUMERS: [Consumer; 2] = [Consumer::Recording, Consumer::Live];

/// A held session that plays: its mode, format and range in use, read from the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playing {
    pub mode: Mode,
    pub format: PixelFormat,
    pub matrix: Matrix,
    pub range: Range,
}

impl Playing {
    /// The video it gives the recorder or the live's pipeline.
    pub fn video(&self) -> SourceVideo {
        SourceVideo {
            width: self.mode.width,
            height: self.mode.height,
            fps: self.mode.fps_f64().round().max(1.0) as u32,
            format: self.format,
            range: self.range,
            matrix: Some(self.matrix),
            memory: InputMemory::System,
        }
    }

    /// The height and rate of its mode.
    fn native(&self) -> Native {
        Native {
            height: self.mode.height,
            fps: crate::features::live::logic::panel::whole_fps(&self.mode),
        }
    }
}

/// The device a consumer holds in the source hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    pub id: String,
    /// Start or Go live waits for the session to play until then.
    pub waiting: Option<Instant>,
    /// The device's session is lost: so when the device was prepared, or by an error reported since.
    /// Its next first frame is the device back.
    pub missing: bool,
    /// The height and rate of the mode it last played in (0 before it played).
    pub native: Native,
}

/// The recording's and the live's holds: what the device source publishes (read by the
/// recording, the live and the view, and for the stats lines' tap drops).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holds {
    pub recording: Option<Hold>,
    pub live: Option<Hold>,
}

impl Holds {
    /// The device `consumer` holds.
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
}

/// The tries of a device that failed after it played (reliability data-model.md "Reconnection"). It
/// lives while the preview waits for the device or the recording or the live holds it.
#[derive(Debug)]
struct Reconnection {
    /// With no limit: only the preview gives up ([`Self::preview_until`]).
    backoff: Backoff,
    /// The preview waits for the device until then; `None` once it stopped waiting.
    preview_until: Option<Instant>,
}

/// What changed for the consumer of a held device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The device plays, at the hold or once it opened: Start, Go live or an Apply goes on with its
    /// session's video.
    Plays(Box<Playing>),
    /// The device it waited for failed to open, or did not play in time: Start or Go live is
    /// refused (an Apply ends the live).
    Failed,
    /// The matrix and range in use, after `Playing` and on each change of either (recording FR-027,
    /// compatibility FR-013).
    Color(Matrix, Range),
    /// The session reported an error: since this moment, that of the failure and not of its
    /// report, the last frame holds.
    Missing(Instant),
    /// The session's first frame after an error.
    Back,
}

/// The preview's own session, when an event is its.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Previewed {
    /// The preview's number for it.
    pub session: u64,
    /// It was opened again after No signal, which the preview still shows.
    pub after_signal: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `consumer` asks for `device`, opened in `mode` and `color` when the hub has no session for it
    /// (Start, Go live, an Apply; told by the recording or the live).
    Hold {
        consumer: Consumer,
        device: Box<Device>,
        mode: Mode,
        color: ColorChoice,
    },
    /// The executor's answer: `consumer` holds device `id` in the hub; `playing`: its session's
    /// mode, format and range, none while it opens; `lost`: its session reported an error and was
    /// not opened again since.
    Held {
        consumer: Consumer,
        id: String,
        lost: bool,
        playing: Option<Box<Playing>>,
    },
    /// `consumer` lets its device go: its tap with it, the hub closing the session when no one else
    /// holds it (the recording's and the live's release, through the routing table).
    Release(Consumer),
    /// A session event the hub kept, for `device` when the session is one it holds; `playing`:
    /// what the hub has of it once it has its format and range; `recording`: the recording records (a held device's errors
    /// count only then); `preview`: the preview's own session when the event is its session's.
    Session {
        device: Option<String>,
        event: SessionEvent,
        playing: Option<Box<Playing>>,
        recording: bool,
        preview: Option<Previewed>,
    },
    /// A held session lost to No signal opens again unless the preview opened it again (hardening
    /// FR-002).
    RetrySignal(String),
    /// The monitor reported the device removed: it is not tried again, only waited for.
    Removed(String),
    /// The preview no longer waits for the device: the user picked another device or mode, or hid
    /// the preview, or a try found another state.
    PreviewLeft(String),
    /// The PC woke from sleep.
    Woke,
    /// The preview's **Try again** while it reconnects to the device: a try starts now, unless one is
    /// on its way.
    TryAgain(String),
    /// The try that started had its turn in the preview ([`Note::TryDevice`]): the hub's turn.
    Reopen(String),
    /// The executor's answer to [`Command::Reopen`] when the hub has no session of the device: the
    /// try ended without it.
    NotReopened(String),
    /// `consumer`'s pipeline was built: the device it holds feeds its video (a tap of depth 2,
    /// recording research R1, R8).
    Feed(Consumer),
    /// `consumer`'s pipeline stops taking frames (an Apply): its tap stops, the device stays held.
    Unfeed(Consumer),
    Tick,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `consumer` holds `device` in the hub, opened in `mode` and `color` when it has no session.
    /// The executor answers [`Event::Held`].
    Hold {
        consumer: Consumer,
        device: Box<Device>,
        mode: Mode,
        color: ColorChoice,
    },
    RetrySignal(String),
    /// One try: the hub opens the device again if it is still lost. Its session's events end the try,
    /// or [`Event::NotReopened`].
    Reopen(String),
    /// `consumer` lets device `id` go in the hub, its tap with it.
    Release {
        consumer: Consumer,
        id: String,
    },
    /// Device `id`'s tap feeds `consumer`'s pipeline.
    Tap {
        consumer: Consumer,
        id: String,
    },
    /// `consumer`'s tap on device `id` stops pushing.
    Untap {
        consumer: Consumer,
        id: String,
    },
}

type Outs = Vec<Out<Command, NoEdit>>;

#[derive(Debug, Default)]
pub struct DeviceSource {
    holds: Holds,
    /// The devices being tried again, by id.
    reconnections: BTreeMap<String, Reconnection>,
    /// When the PC last woke from sleep.
    woke_at: Option<Instant>,
}

impl DeviceSource {
    fn held(
        &mut self,
        consumer: Consumer,
        id: String,
        lost: bool,
        playing: Option<Box<Playing>>,
        now: Instant,
    ) -> Outs {
        let slot = self.holds.slot(consumer);
        if slot.as_ref().is_some_and(|hold| hold.id != id) {
            *slot = None;
        }
        let hold = slot.get_or_insert_with(|| Hold {
            id: id.clone(),
            waiting: None,
            missing: lost,
            native: Native { height: 0, fps: 0 },
        });
        hold.waiting = None;
        // Prepared again: the hub's state now, not what this consumer remembers (reliability FR-024).
        hold.missing = lost;
        let mut outs = vec![Out::Tell(Note::DeviceHeld(consumer, Some(id.clone())))];
        match playing {
            Some(playing) => {
                hold.native = playing.native();
                outs.push(Out::Tell(Note::HeldDeviceChanged(consumer, Change::Plays(playing))));
            }
            None => {
                log::info!("{}: waiting for {id} to play", consumer.name());
                hold.waiting = Some(now + START_WAIT);
            }
        }
        outs
    }

    /// `command` for the device `consumer` holds; nothing without one.
    fn held_id(&self, consumer: Consumer, command: impl FnOnce(Consumer, String) -> Command) -> Outs {
        self.holds
            .get(consumer)
            .map(|hold| Out::Do(command(consumer, hold.id.clone())))
            .into_iter()
            .collect()
    }

    fn release(&mut self, consumer: Consumer) -> Outs {
        let Some(hold) = self.holds.slot(consumer).take() else {
            return Vec::new();
        };
        log::info!("{}: {} released", consumer.name(), hold.id);
        vec![
            Out::Do(Command::Release { consumer, id: hold.id }),
            Out::Tell(Note::DeviceHeld(consumer, None)),
        ]
    }

    /// What `event` of `device` changes for `consumer`'s hold, if it holds `device`.
    fn session_change(
        &mut self,
        consumer: Consumer,
        device: &str,
        event: &SessionEvent,
        playing: Option<&Playing>,
        recording: bool,
    ) -> Option<Change> {
        let name = consumer.name();
        let hold = self.holds.slot(consumer).as_mut().filter(|hold| hold.id == device)?;
        if hold.waiting.is_some() {
            return match (event, playing) {
                (SessionEvent::Playing { .. } | SessionEvent::Range(_), Some(playing)) => {
                    hold.waiting = None;
                    // Its first frame may have come before its range.
                    hold.missing = false;
                    hold.native = playing.native();
                    Some(Change::Plays(Box::new(playing.clone())))
                }
                (SessionEvent::Error(Failure { error, .. }), _) => {
                    log::warn!("{name}: {device} did not open: {error:?}");
                    Some(Change::Failed)
                }
                _ => None,
            };
        }
        // The recording follows errors only while it records; the live always.
        let follows = consumer == Consumer::Live || recording;
        match event {
            SessionEvent::Range(_) | SessionEvent::Matrix(_) => {
                playing.map(|playing| Change::Color(playing.matrix, playing.range))
            }
            SessionEvent::Error(Failure { error, at, .. }) if follows && !hold.missing => {
                log::warn!("{name}: {device} missing: {error:?}; the last frame holds");
                hold.missing = true;
                Some(Change::Missing(*at))
            }
            SessionEvent::FirstFrame if follows && hold.missing => {
                log::info!("{name}: {device} back");
                hold.missing = false;
                Some(Change::Back)
            }
            _ => None,
        }
    }

    fn session(
        &mut self,
        device: Option<String>,
        event: SessionEvent,
        playing: Option<&Playing>,
        recording: bool,
        preview: Option<Previewed>,
        now: Instant,
    ) -> Outs {
        let mut outs = Vec::new();
        if let Some(device) = &device {
            match &event {
                SessionEvent::FirstFrame => {
                    // Back for the recording or the live: the preview joins, had it given up.
                    if self.end(device, "it plays again", now) && preview.is_none() {
                        outs.push(Out::Tell(Note::DeviceBack(device.clone())));
                    }
                }
                SessionEvent::Error(failure) => self.failed(device, failure, preview, now),
                SessionEvent::Playing { .. } | SessionEvent::Range(_) | SessionEvent::Matrix(_) => {}
            }
            for consumer in CONSUMERS {
                if let Some(change) = self.session_change(consumer, device, &event, playing, recording) {
                    outs.push(Out::Tell(Note::HeldDeviceChanged(consumer, change)));
                }
            }
        }
        let signal = matches!(&event, SessionEvent::Error(failure) if failure.error == DeviceError::NoSignal);
        if let Some(Previewed { session, .. }) = preview {
            outs.push(Out::Tell(Note::PreviewSessionEvent { session, event }));
        }
        if signal && let Some(device) = device {
            outs.push(Out::Tell(Note::DeviceSignalLost(device)));
        }
        outs
    }

    /// A wait that ran out: Start or Go live is refused, the recording's first (research R8 case
    /// 7). The hold keeps waiting until the consumer lets it go, as on `main`.
    fn tick(&self, now: Instant) -> Outs {
        CONSUMERS
            .into_iter()
            .filter(|consumer| {
                self.holds
                    .get(*consumer)
                    .and_then(|hold| hold.waiting)
                    .is_some_and(|at| now >= at)
            })
            .map(|consumer| {
                log::warn!("{}: the device did not play within {START_WAIT:?}", consumer.name());
                Out::Tell(Note::HeldDeviceChanged(consumer, Change::Failed))
            })
            .collect()
    }
}

/// Reconnection (reliability contracts/reconnection.md).
impl DeviceSource {
    fn is_held(&self, device: &str) -> bool {
        CONSUMERS
            .into_iter()
            .any(|consumer| self.holds.get(consumer).is_some_and(|hold| hold.id == device))
    }

    /// A recording or a live goes on without `device`, lost before.
    fn is_missed(&self, device: &str) -> bool {
        CONSUMERS.into_iter().any(|consumer| {
            self.holds
                .get(consumer)
                .is_some_and(|hold| hold.id == device && hold.missing && hold.waiting.is_none())
        })
    }

    /// A session of `device` failed; `preview`: it was the preview's. One that had played starts
    /// the tries, and so does the first other failure of a device already lost without them: after
    /// No signal, or listed again after it left (source fixes
    /// FR-001). Any other is a try that failed.
    fn failed(&mut self, device: &str, failure: &Failure, preview: Option<Previewed>, now: Instant) {
        // The preview does not wait for a device in use or blocked (FR-005); No signal has its own
        // state and rule.
        let preview_waits = matches!(failure.error, DeviceError::Failed(_));
        if failure.error == DeviceError::Gone {
            self.end(device, "the device left", now);
        } else if failure.error == DeviceError::NoSignal {
            // `RetrySignal` opens it again at once: a try on its way goes on with that session.
            if let Some(record) = self.reconnections.get_mut(device) {
                record.preview_until = None;
            }
        } else if failure.played
            || preview.is_some_and(|preview| preview.after_signal)
            || (!self.reconnections.contains_key(device) && self.is_missed(device))
        {
            // The time asleep is not time spent trying: a session that failed as the PC fell asleep
            // may tell it only after the wake.
            let since = self.woke_at.map_or(failure.at, |woke| failure.at.max(woke));
            let preview_until = (preview.is_some() && preview_waits).then(|| since + PREVIEW_LIMIT);
            if preview_until.is_some() || self.is_held(device) {
                log::info!("reconnection: {device} failed ({:?}); trying again", failure.error);
                let backoff = Backoff::new(since, None);
                self.reconnections
                    .insert(device.to_string(), Reconnection { backoff, preview_until });
            }
        } else if let Some(record) = self.reconnections.get_mut(device) {
            record.backoff.try_failed();
            if !preview_waits {
                record.preview_until = None;
            }
        }
    }

    /// `device` is not tried any more; whether it was.
    fn end(&mut self, device: &str, why: &str, now: Instant) -> bool {
        let Some(record) = self.reconnections.remove(device) else {
            return false;
        };
        log::info!(
            "reconnection: {device} ended after {:.1} s, tries: {}: {why}",
            since(&record, now),
            record.backoff.tries()
        );
        true
    }

    /// Ends the tries of every device no one waits for or holds.
    fn end_unwanted(&mut self, now: Instant) {
        let unwanted: Vec<String> = self
            .reconnections
            .iter()
            .filter(|(device, record)| record.preview_until.is_none() && !self.is_held(device))
            .map(|(device, _)| device.clone())
            .collect();
        for device in unwanted {
            self.end(&device, "no one waits for it", now);
        }
    }

    /// The preview gives up where its time is over, then each try that is due starts.
    fn try_due(&mut self, now: Instant) -> Outs {
        let mut outs = Vec::new();
        for (device, record) in &mut self.reconnections {
            if record.preview_until.take_if(|until| now >= *until).is_some() {
                log::info!("reconnection: the preview gives up on {device}");
                outs.push(Out::Tell(Note::PreviewGaveUp(device.clone())));
            }
        }
        self.end_unwanted(now);
        for (device, record) in &mut self.reconnections {
            if record.backoff.start_due(now) {
                outs.push(started(device, record, now));
            }
        }
        outs
    }

    /// **Try again**: the next try is now.
    fn try_again(&mut self, device: &str, now: Instant) -> Outs {
        let Some(record) = self.reconnections.get_mut(device) else {
            return Vec::new();
        };
        if !record.backoff.try_again(now) {
            return Vec::new();
        }
        vec![started(device, record, now)]
    }
}

/// A try of `device` started: the preview has the first turn.
fn started(device: &str, record: &Reconnection, now: Instant) -> Out<Command, NoEdit> {
    log::info!(
        "reconnection: {device}, try {}, {:.1} s after the failure",
        record.backoff.tries(),
        since(record, now)
    );
    Out::Tell(Note::TryDevice(device.to_string()))
}

/// The seconds from the failure to `now`.
fn since(record: &Reconnection, now: Instant) -> f64 {
    now.saturating_duration_since(record.backoff.failed_at()).as_secs_f64()
}

impl DeviceSource {
    /// The consumers whose start waits for their device to play.
    fn waits(&self) -> Vec<Consumer> {
        CONSUMERS
            .into_iter()
            .filter(|consumer| self.holds.get(*consumer).is_some_and(|hold| hold.waiting.is_some()))
            .collect()
    }
}

impl Logic for DeviceSource {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        let before = self.waits();
        let mut outs = match event {
            Event::Hold {
                consumer,
                device,
                mode,
                color,
            } => vec![Out::Do(Command::Hold {
                consumer,
                device,
                mode,
                color,
            })],
            Event::Held {
                consumer,
                id,
                lost,
                playing,
            } => self.held(consumer, id, lost, playing, ctx.now),
            Event::Release(consumer) => self.release(consumer),
            Event::Session {
                device,
                event,
                playing,
                recording,
                preview,
            } => self.session(device, event, playing.as_deref(), recording, preview, ctx.now),
            Event::RetrySignal(device) => vec![Out::Do(Command::RetrySignal(device))],
            Event::Removed(device) => {
                self.end(&device, "the device left", ctx.now);
                Vec::new()
            }
            Event::PreviewLeft(device) => {
                if let Some(record) = self.reconnections.get_mut(&device) {
                    record.preview_until = None;
                }
                Vec::new()
            }
            Event::Woke => {
                self.woke_at = Some(ctx.now);
                Vec::new()
            }
            Event::TryAgain(device) => self.try_again(&device, ctx.now),
            // Nothing when the tries ended in between (the device left).
            Event::Reopen(device) if self.reconnections.contains_key(&device) => {
                vec![Out::Do(Command::Reopen(device))]
            }
            Event::Reopen(_) => Vec::new(),
            Event::NotReopened(device) => {
                if let Some(record) = self.reconnections.get_mut(&device) {
                    record.backoff.try_failed();
                }
                Vec::new()
            }
            Event::Feed(consumer) => self.held_id(consumer, |consumer, id| Command::Tap { consumer, id }),
            Event::Unfeed(consumer) => self.held_id(consumer, |consumer, id| Command::Untap { consumer, id }),
            Event::Tick => {
                let mut outs = self.tick(ctx.now);
                outs.extend(self.try_due(ctx.now));
                outs
            }
        };
        self.end_unwanted(ctx.now);
        // "Starting…" follows a consumer's wait for its device.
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
            .filter_map(|consumer| self.holds.get(consumer)?.waiting)
            .chain(
                self.reconnections
                    .values()
                    .flat_map(|record| [record.backoff.next_try(), record.preview_until])
                    .flatten(),
            )
            .min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.device_source = self.holds.clone();
    }
}

#[cfg(test)]
mod tests;
