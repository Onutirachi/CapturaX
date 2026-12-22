//! The audio inputs' executor (recording data-model.md "Audio routing"): the capture streams the
//! hub opens, the recording and live taps ([`tap`]) and where their samples come from, and
//! System's and the apps' captures (research R10, R11), on the shared audio service (the preview's
//! feed, the sessions closing).
//!
//! Until the recording and the live move (plan steps 9 and 10), `App` starts and lets go of their
//! taps here ([`Io::start_input`], [`Io::start_apps`], [`Io::drop_tap`]) and tells the logic at
//! once.

pub mod tap;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use platform::audio::{Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format};

use super::logic::{Command, Event, Route, TapId};
use crate::core::Proxy;
use crate::features::Shared;
use crate::services::audio::{Audio, Closed, Closing, ClosingKind};
use tap::{RecordTap, TapSender, Taps};

/// A capture stream's samples, handed to the taps routed to it.
#[derive(Default)]
struct CaptureFeed(Taps);

impl CaptureSamples for CaptureFeed {
    fn on_samples(&self, _part: u64, samples: &[f32], format: Format, captured: Instant) {
        self.0.push(samples, format, captured);
    }
}

/// A System or app capture's samples into its tap, by part (research R10).
struct PartsFeed(TapSender);

impl CaptureSamples for PartsFeed {
    fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant) {
        self.0.push_part(part, samples, format, captured);
    }
}

/// A System or app capture: its tap's own, not the hub's (data-model.md "Audio routing").
struct AppsCapture {
    capture: Capture,
    closed: Arc<Closed>,
}

/// A capture stream the hub opened (recording research R12).
struct OpenCapture {
    capture: Capture,
    feed: Arc<CaptureFeed>,
    closed: Arc<Closed>,
}

#[derive(Default)]
pub struct Io {
    /// The hub's capture streams by number.
    captures: HashMap<u64, OpenCapture>,
    /// Every tap, the hub's and System's and the apps'.
    taps: HashMap<TapId, RecordTap>,
    /// System's and the apps' captures by their tap.
    apps: HashMap<TapId, AppsCapture>,
    /// The last tap's number: every tap's is unique.
    last_tap: TapId,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut captures: Vec<&u64> = self.captures.keys().collect();
        captures.sort();
        let mut taps: Vec<&TapId> = self.taps.keys().collect();
        taps.sort();
        f.debug_struct("Io")
            .field("captures", &captures)
            .field("taps", &taps)
            .field("last_tap", &self.last_tap)
            .finish_non_exhaustive()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let audio = &mut *shared.audio;
        match command {
            Command::Open { endpoint, number } => {
                log::info!("capture {number}: open {endpoint}");
                let feed = Arc::new(CaptureFeed::default());
                let closed = Arc::new(Closed::default());
                let on_closed = Arc::clone(&closed);
                let proxy = shared.proxy.clone();
                let capture = Capture::open(
                    CaptureTarget::Input(endpoint),
                    Arc::clone(&feed) as Arc<dyn CaptureSamples>,
                    move |event| {
                        // Set here, not on the main thread: the quit waits for it there.
                        if matches!(event, CaptureEvent::Closed) {
                            on_closed.set();
                        }
                        let _ = proxy.send_event(Event::Capture { number, event });
                    },
                );
                self.captures.insert(number, OpenCapture { capture, feed, closed });
            }
            Command::Close { number } => {
                if let Some(mut open) = self.captures.remove(&number) {
                    open.feed.0.clear();
                    open.capture.close();
                    audio.closing([Closing {
                        number,
                        kind: ClosingKind::Capture,
                        closed: open.closed,
                        asked: Instant::now(),
                    }]);
                }
            }
            Command::Route { tap, route } => {
                self.detach(tap, audio);
                if let Some(sender) = self.taps.get(&tap).map(RecordTap::sender) {
                    match route {
                        Route::None => {}
                        Route::Preview => {
                            if let Some(feed) = audio.preview() {
                                feed.taps().add(tap, sender);
                            }
                        }
                        Route::Capture(number) => {
                            if let Some(capture) = self.captures.get(&number) {
                                capture.feed.0.add(tap, sender);
                            }
                        }
                    }
                    log::info!("record tap {tap}: {route:?}");
                }
            }
            Command::Released(number) => audio.closed(number, ClosingKind::Capture),
            Command::AppsReleased(tap) => audio.closed(tap, ClosingKind::Apps),
            Command::Quit => {
                let apps: Vec<TapId> = self.apps.keys().copied().collect();
                for tap in apps {
                    self.close_apps(tap, audio);
                }
                self.taps.clear();
            }
        }
        Vec::new()
    }

    fn next_tap(&mut self) -> TapId {
        self.last_tap += 1;
        self.last_tap
    }

    /// Starts a tap recording input `endpoint` into `input` (one source of the recording or live
    /// that started at `zero`); the caller then tells the logic ([`Event::TapAdded`]), which routes
    /// it. None when the tap's thread cannot start.
    pub fn start_input(&mut self, endpoint: &str, input: record::pipeline::AudioInput, zero: Instant) -> Option<TapId> {
        let tap = match RecordTap::start(input, zero, endpoint) {
            Ok(tap) => tap,
            Err(e) => {
                log::error!("record tap on {endpoint}: no thread: {e}");
                return None;
            }
        };
        let id = self.next_tap();
        log::info!("record tap {id} on {endpoint}");
        self.taps.insert(id, tap);
        Some(id)
    }

    /// Records `target` (System or an app) into `input`, a parts source when `parts`
    /// (`Track::parts`), through a capture of its own (research R10, R11). None when the tap's
    /// thread cannot start. A capture that fails leaves the track silent.
    pub fn start_apps(
        &mut self,
        target: CaptureTarget,
        input: record::pipeline::AudioInput,
        zero: Instant,
        parts: bool,
        proxy: &Proxy,
    ) -> Option<TapId> {
        let name = match &target {
            CaptureTarget::System { .. } => "System".to_string(),
            CaptureTarget::App(key) => key.clone(),
            CaptureTarget::Input(endpoint) => endpoint.clone(),
        };
        let started = if parts {
            RecordTap::start_parts(input, zero, &name)
        } else {
            RecordTap::start(input, zero, &name)
        };
        let tap = match started {
            Ok(tap) => tap,
            Err(e) => {
                log::error!("record tap on {name}: no thread: {e}");
                return None;
            }
        };
        let id = self.next_tap();
        log::info!("record tap {id} on {target:?}");
        let removed = tap.sender();
        let closed = Arc::new(Closed::default());
        let on_closed = Arc::clone(&closed);
        let proxy = proxy.clone();
        let capture = Capture::open(target, Arc::new(PartsFeed(tap.sender())), move |event| match event {
            // From the part's own thread, after its last samples: in order with them.
            CaptureEvent::PartRemoved(part) => {
                log::info!("record tap {id}: part {part} ended");
                removed.part_removed(part);
            }
            CaptureEvent::PartAdded(part) => log::info!("record tap {id}: part {part} joined"),
            event => {
                if matches!(event, CaptureEvent::Closed) {
                    on_closed.set();
                }
                let _ = proxy.send_event(Event::AppsCapture { tap: id, event });
            }
        });
        self.taps.insert(id, tap);
        self.apps.insert(id, AppsCapture { capture, closed });
        Some(id)
    }

    /// The recording or the live stopped reading `tap`: it leaves every stream. True when it was
    /// on an input: the caller then tells the logic ([`Event::TapRemoved`]), and a capture stream no
    /// tap reads closes.
    pub fn drop_tap(&mut self, tap: TapId, audio: &mut Audio) -> bool {
        if self.close_apps(tap, audio) {
            self.taps.remove(&tap);
            return false;
        }
        self.detach(tap, audio);
        self.taps.remove(&tap);
        true
    }

    /// A tap's follower ratio (the `[record]` line, recording contracts/stats.md).
    pub fn tap_ratio(&self, tap: TapId) -> Option<f64> {
        self.taps.get(&tap).map(RecordTap::ratio)
    }

    /// Closes the System or app capture of `tap`; false when the tap is the hub's.
    fn close_apps(&mut self, tap: TapId, audio: &mut Audio) -> bool {
        let Some(mut open) = self.apps.remove(&tap) else {
            return false;
        };
        open.capture.close();
        audio.closing([Closing {
            number: tap,
            kind: ClosingKind::Apps,
            closed: open.closed,
            asked: Instant::now(),
        }]);
        true
    }

    /// Removes a tap from every stream.
    fn detach(&self, tap: TapId, audio: &Audio) {
        if let Some(feed) = audio.preview() {
            feed.taps().remove(tap);
        }
        for capture in self.captures.values() {
            capture.feed.0.remove(tap);
        }
    }
}
