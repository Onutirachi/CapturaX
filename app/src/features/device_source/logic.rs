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

use std::time::{Duration, Instant};

use capture::{Device, DeviceError, Failure, Matrix, Mode, PixelFormat, Range, RangeChoice, SessionEvent};
use record::pipeline::InputMemory;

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
    /// The session reported an error while held; its next first frame is the device back.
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

/// What changed for the consumer of a held device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The device plays, at the hold or once it opened: Start, Go live or an Apply goes on with its
    /// session's video.
    Plays(Box<Playing>),
    /// The device it waited for failed to open, or did not play in time: Start or Go live is
    /// refused (an Apply ends the live).
    Failed,
    /// The range in use, inferred when Auto, after `Playing` and on each change (recording
    /// FR-027).
    Range(Range),
    /// The session reported an error: the last frame holds.
    Missing,
    /// The session's first frame after an error.
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `consumer` asks for `device`, opened in `mode` and `range` when the hub has no session for it
    /// (Start, Go live, an Apply; told by the recording or the live).
    Hold {
        consumer: Consumer,
        device: Box<Device>,
        mode: Mode,
        range: RangeChoice,
    },
    /// The executor's answer: `consumer` holds device `id` in the hub; `playing`: its session's
    /// mode, format and range, none while it opens.
    Held {
        consumer: Consumer,
        id: String,
        playing: Option<Box<Playing>>,
    },
    /// `consumer` lets its device go: its tap with it, the hub closing the session when no one else
    /// holds it (the recording's and the live's release, through the routing table).
    Release(Consumer),
    /// A session event the hub kept, for `device` when the session is one it holds; `playing`:
    /// what the hub has of it once it has its format and range; `recording`: the recording records (a held device's errors
    /// count only then); `preview`: the preview's own session number when the event is its
    /// session's.
    Session {
        device: Option<String>,
        event: SessionEvent,
        playing: Option<Box<Playing>>,
        recording: bool,
        preview: Option<u64>,
    },
    /// A held session lost to No signal opens again unless the preview opened it again (hardening
    /// FR-002).
    RetrySignal(String),
    /// `consumer`'s pipeline was built: the device it holds feeds its video (a tap of depth 2,
    /// recording research R1, R8).
    Feed(Consumer),
    /// `consumer`'s pipeline stops taking frames (an Apply): its tap stops, the device stays held.
    Unfeed(Consumer),
    Tick,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `consumer` holds `device` in the hub, opened in `mode` and `range` when it has no session.
    /// The executor answers [`Event::Held`].
    Hold {
        consumer: Consumer,
        device: Box<Device>,
        mode: Mode,
        range: RangeChoice,
    },
    RetrySignal(String),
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
}

impl DeviceSource {
    fn held(&mut self, consumer: Consumer, id: String, playing: Option<Box<Playing>>, now: Instant) -> Outs {
        let slot = self.holds.slot(consumer);
        if slot.as_ref().is_some_and(|hold| hold.id != id) {
            *slot = None;
        }
        let hold = slot.get_or_insert_with(|| Hold {
            id: id.clone(),
            waiting: None,
            missing: false,
            native: Native { height: 0, fps: 0 },
        });
        hold.waiting = None;
        // #10c: only the live forgets a missing device when it prepares again (an Apply), the
        // recording keeps it (#10b diagnosis/architecture.md, "device_source.rs vs
        // live_device.rs"). Kept as on `main` (FR-001).
        if consumer == Consumer::Live {
            hold.missing = false;
        }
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
            SessionEvent::Range(range) => Some(Change::Range(*range)),
            SessionEvent::Error(Failure { error, .. }) if follows && !hold.missing => {
                log::warn!("{name}: {device} missing: {error:?}; the last frame holds");
                hold.missing = true;
                Some(Change::Missing)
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
        preview: Option<u64>,
    ) -> Outs {
        let mut outs = Vec::new();
        if let Some(device) = &device {
            for consumer in CONSUMERS {
                if let Some(change) = self.session_change(consumer, device, &event, playing, recording) {
                    outs.push(Out::Tell(Note::HeldDeviceChanged(consumer, change)));
                }
            }
        }
        let signal = matches!(&event, SessionEvent::Error(failure) if failure.error == DeviceError::NoSignal);
        if let Some(session) = preview {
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
                range,
            } => vec![Out::Do(Command::Hold {
                consumer,
                device,
                mode,
                range,
            })],
            Event::Held { consumer, id, playing } => self.held(consumer, id, playing, ctx.now),
            Event::Release(consumer) => self.release(consumer),
            Event::Session {
                device,
                event,
                playing,
                recording,
                preview,
            } => self.session(device, event, playing.as_deref(), recording, preview),
            Event::RetrySignal(device) => vec![Out::Do(Command::RetrySignal(device))],
            Event::Feed(consumer) => self.held_id(consumer, |consumer, id| Command::Tap { consumer, id }),
            Event::Unfeed(consumer) => self.held_id(consumer, |consumer, id| Command::Untap { consumer, id }),
            Event::Tick => self.tick(ctx.now),
        };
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
            .min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.device_source = self.holds.clone();
    }
}

#[cfg(test)]
mod tests;
