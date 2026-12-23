//! The device source's executor: the source hub's calls for a consumer's device. `App` holds and
//! lets go of the recording's and the live's devices through it until the source glue leaves it
//! (code structure T038); the held device taps into a pipeline just built, from the pipelines
//! service.

use capture::{Device, Matrix, Mode, PixelFormat, Range, RangeChoice};

use super::logic::{Command, Event};
use crate::features::Shared;
use crate::services::screens::Consumer;
use crate::services::sources::{self, Hub, OnBuffer, Sessions, TAP_DEPTH};

/// A held session that plays: its mode, format and range in use.
#[derive(Debug, Clone)]
pub struct Playing {
    pub mode: Mode,
    pub format: PixelFormat,
    pub matrix: Matrix,
    pub range: Range,
}

#[derive(Debug, Default)]
pub struct Io;

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::RetrySignal(device) => {
                shared.sources.retry_signal(&device);
            }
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
pub fn hold(
    hub: &mut Hub<Sessions>,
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

/// Lets `consumer`'s device `id` go, its tap with it.
pub fn release(hub: &mut Hub<Sessions>, id: &str, consumer: Consumer) {
    hub.release(id, hub_consumer(consumer));
}

/// Taps `consumer`'s device `id` into `on_buffer`; false when it does not hold it.
pub fn tap(hub: &mut Hub<Sessions>, id: &str, consumer: Consumer, on_buffer: OnBuffer) -> bool {
    hub.tap(id, hub_consumer(consumer), TAP_DEPTH, on_buffer)
}

/// The tap stops pushing; the device stays held (an Apply).
pub fn untap(hub: &mut Hub<Sessions>, id: &str, consumer: Consumer) {
    hub.untap(id, hub_consumer(consumer));
}

/// The frames `consumer`'s tap dropped since it began.
pub fn tap_dropped(hub: &Hub<Sessions>, id: &str, consumer: Consumer) -> u64 {
    hub.tap_dropped(id, hub_consumer(consumer))
}
