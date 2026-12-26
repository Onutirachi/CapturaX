//! The device source's executor: the source hub's calls for a consumer's device. A hold and a
//! release are the logic's commands, the hold answered with what the hub has of the session; the
//! held device taps into a pipeline just built, from the pipelines service.

use capture::{Device, Mode, RangeChoice};

use super::logic::{Command, Event, Playing};
use crate::core::Facts;
use crate::features::Shared;
use crate::services::screens::Consumer;
use crate::services::sources::{self, Backend, Hub, OnBuffer};

#[derive(Debug, Default)]
pub struct Io;

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::Hold {
                consumer,
                device,
                mode,
                range,
            } => {
                let playing = hold(shared.sources, &device, &mode, range, consumer).map(Box::new);
                return vec![Event::Held {
                    consumer,
                    id: device.id,
                    playing,
                }];
            }
            Command::RetrySignal(device) => {
                shared.sources.retry_signal(&device);
            }
            Command::Reopen(device) => return reopen(shared.sources, device).into_iter().collect(),
            Command::Release { consumer, id } => shared.sources.release(&id, hub_consumer(consumer)),
            Command::Tap { consumer, id } => {
                let Some(video) = shared.pipelines.get(consumer).map(|running| running.recorder().video()) else {
                    return Vec::new();
                };
                let on_buffer: OnBuffer = std::sync::Arc::new(move |buffer, captured| video.push(buffer, captured));
                if !tap(shared.sources, &id, consumer, on_buffer) {
                    log::warn!("{}: {id} not held; no video", consumer.name());
                }
            }
            Command::Untap { consumer, id } => untap(shared.sources, &id, consumer),
        }
        Vec::new()
    }
}

/// The hub's consumer for a recording's or a live's hold.
fn hub_consumer(consumer: Consumer) -> sources::Consumer {
    match consumer {
        Consumer::Recording => sources::Consumer::Recording,
        Consumer::Live => sources::Consumer::Live,
    }
}

/// Holds `device` for `consumer` (opened in `mode` and `range` when the hub has no session for
/// it); its session's video when it already plays.
pub fn hold<B: Backend>(
    hub: &mut Hub<B>,
    device: &Device,
    mode: &Mode,
    range: RangeChoice,
    consumer: Consumer,
) -> Option<Playing> {
    let consumer = hub_consumer(consumer);
    if !hub.holds(&device.id, consumer) {
        hub.acquire(device, mode, range, consumer);
    }
    hub.playing(&device.id).map(|(mode, (format, matrix), range)| Playing {
        mode: mode.clone(),
        format,
        matrix,
        range,
    })
}

/// One try of `device`: opened again if it is still lost. One already open again (the preview, the
/// monitor) is the try too: its events end it.
pub fn reopen<B: Backend>(hub: &mut Hub<B>, device: String) -> Option<Event> {
    (hub.reopen_lost(&device).is_none() && hub.number(&device).is_none()).then_some(Event::NotReopened(device))
}

/// Taps `consumer`'s device `id` into `on_buffer`; false when it does not hold it.
pub fn tap<B: Backend>(hub: &mut Hub<B>, id: &str, consumer: Consumer, on_buffer: B::OnBuffer) -> bool {
    hub.tap(id, hub_consumer(consumer), on_buffer)
}

/// The tap stops pushing; the device stays held (an Apply).
fn untap<B: Backend>(hub: &mut Hub<B>, id: &str, consumer: Consumer) {
    hub.untap(id, hub_consumer(consumer));
}

/// An event of session `number`: the hub keeps what it reports, and the logic gets it with what the
/// hub knows (the device, what plays), whether the recording records, and the preview's own
/// session number when the session is the previewed device's. Read as the event is handled.
pub fn session<B: Backend>(number: u64, event: capture::SessionEvent, hub: &mut Hub<B>, facts: &Facts) -> Event {
    let device = hub.event(number, &event).map(str::to_string);
    let playing = device
        .as_deref()
        .and_then(|device| hub.playing(device))
        .map(|(mode, (format, matrix), range)| {
            Box::new(Playing {
                mode: mode.clone(),
                format,
                matrix,
                range,
            })
        });
    let preview = facts
        .preview
        .previewed()
        .and_then(|(device, session)| (hub.number(device) == Some(number)).then_some(session));
    Event::Session {
        device,
        event,
        playing,
        recording: facts.recording.is_recording(),
        preview,
    }
}

/// The frames `consumer`'s tap dropped since it began.
pub fn tap_dropped<B: Backend>(hub: &Hub<B>, id: &str, consumer: Consumer) -> u64 {
    hub.tap_dropped(id, hub_consumer(consumer))
}
