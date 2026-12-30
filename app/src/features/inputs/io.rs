//! The audio inputs' executor (recording data-model.md "Audio routing"): the capture streams the
//! hub opens, the recording and live taps ([`tap`]) and where their samples come from, and
//! System's and the apps' captures (research R10, R11), on the shared audio service (the preview's
//! feed, the sessions closing).
//!
//! A pipeline's taps start from its inputs in the pipelines service (services/pipelines.rs) when
//! the logic asks (`Command::Tap`), each with its follower ratio handed to the pipeline for its
//! stats line, and go with `Command::Untap`.

pub mod tap;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use platform::audio::{Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format};

use super::logic::{Command, Event, Route, TapId, Tapped};
use crate::core::Proxy;
use crate::features::Shared;
use crate::services::audio::{Audio, Closed, Closing, ClosingKind};
use crate::services::screens::Consumer;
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
    /// What it records, to open it again.
    target: CaptureTarget,
    capture: Capture,
    closed: Arc<Closed>,
}

/// A capture stream the hub opened (recording research R12).
struct OpenCapture {
    capture: Capture,
    feed: Arc<CaptureFeed>,
    closed: Arc<Closed>,
}

/// Opens System's or an app's capture `target` into tap `tap`.
fn open_apps(tap: TapId, target: CaptureTarget, sender: TapSender, proxy: &Proxy) -> AppsCapture {
    let removed = sender.clone();
    let closed = Arc::new(Closed::default());
    let on_closed = Arc::clone(&closed);
    let proxy = proxy.clone();
    let capture = Capture::open(target.clone(), Arc::new(PartsFeed(sender)), move |event| match event {
        // From the part's own thread, after its last samples: in order with them.
        CaptureEvent::PartRemoved(part) => {
            log::info!("record tap {tap}: part {part} ended");
            removed.part_removed(part);
        }
        CaptureEvent::PartAdded(part) => log::info!("record tap {tap}: part {part} joined"),
        event => {
            if matches!(event, CaptureEvent::Closed) {
                on_closed.set();
            }
            let _ = proxy.send_event(Event::AppsCapture { tap, event });
        }
    });
    AppsCapture {
        target,
        capture,
        closed,
    }
}

#[derive(Default)]
pub struct Io {
    /// The app plays sound (not `--no-audio`, not the test video): without, no tap starts.
    sound: bool,
    /// The taps of each pipeline, the recording's and the live's.
    fed: HashMap<Consumer, Vec<TapId>>,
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
    /// The executor as the app starts; `sound`: the app plays sound.
    pub fn new(sound: bool) -> Self {
        Self {
            sound,
            ..Self::default()
        }
    }

    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let command = match command {
            Command::Tap { consumer, audio } => return self.tap(consumer, audio, shared),
            Command::Untap(consumer) => return self.untap(consumer, shared),
            command => command,
        };
        let audio = &mut *shared.audio;
        match command {
            Command::Tap { .. } | Command::Untap(_) => {}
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
            Command::ReopenApps(tap) => {
                // Nothing when the tap left in between.
                if let (Some(open), Some(sender)) = (self.apps.get(&tap), self.taps.get(&tap).map(RecordTap::sender)) {
                    let target = open.target.clone();
                    log::info!("record tap {tap}: opening {target:?} again");
                    self.close_apps(tap, audio);
                    self.apps.insert(tap, open_apps(tap, target, sender, shared.proxy));
                }
            }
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

    /// Taps each of `audio` into `consumer`'s pipeline (its sources by their number in the plan),
    /// from the pipeline's zero (recording research R10 to R12): an input through the hub, told
    /// back as `TapAdded` for the logic to route it; System and an app through a capture of their
    /// own. Nothing without sound or a pipeline.
    fn tap(&mut self, consumer: Consumer, audio: Vec<(usize, Tapped)>, shared: &mut Shared) -> Vec<Event> {
        let Some(recorder) = shared
            .pipelines
            .get(consumer)
            .map(crate::panels::running::Running::recorder)
        else {
            return Vec::new();
        };
        if !self.sound {
            return Vec::new();
        }
        let zero = recorder.zero();
        let mut added = Vec::new();
        let mut started = Vec::new();
        for (index, tapped) in audio {
            let Some(input) = recorder.audio(index) else {
                continue;
            };
            let parts = tapped.parts();
            let tap = match tapped {
                Tapped::System { exclude } => {
                    self.start_apps(CaptureTarget::System { exclude }, input, zero, parts, shared.proxy)
                }
                Tapped::App(key) => self.start_apps(CaptureTarget::App(key), input, zero, parts, shared.proxy),
                Tapped::Input(endpoint) => {
                    let tap = self.start_input(&endpoint, input, zero);
                    if let Some(tap) = tap {
                        added.push(Event::TapAdded { tap, endpoint });
                    }
                    tap
                }
            };
            if let Some(tap) = tap {
                started.push((index, tap));
            }
        }
        if let Some(running) = shared.pipelines.get_mut(consumer) {
            for (index, tap) in &started {
                if let Some(ratio) = self.taps.get(tap).map(RecordTap::ratio) {
                    running.add_ratio(*index, ratio);
                }
            }
        }
        self.fed
            .entry(consumer)
            .or_default()
            .extend(started.into_iter().map(|(_, tap)| tap));
        added
    }

    /// `consumer`'s taps go; a capture stream no tap reads any more closes (the logic, told
    /// `TapRemoved`, asks it).
    fn untap(&mut self, consumer: Consumer, shared: &mut Shared) -> Vec<Event> {
        let taps = self.fed.remove(&consumer).unwrap_or_default();
        let removed = taps
            .into_iter()
            .map(|tap| {
                self.drop_tap(tap, shared.audio);
                Event::TapRemoved(tap)
            })
            .collect();
        if let Some(running) = shared.pipelines.get_mut(consumer) {
            running.clear_ratios();
        }
        removed
    }

    /// Starts a tap recording input `endpoint` into `input` (one source of the recording or live
    /// that started at `zero`); the logic is told ([`Event::TapAdded`]) and routes it. None when the
    /// tap's thread cannot start.
    fn start_input(&mut self, endpoint: &str, input: record::pipeline::AudioInput, zero: Instant) -> Option<TapId> {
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
    /// thread cannot start. A capture that fails leaves the track silent until the logic opens it again.
    fn start_apps(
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
        self.apps.insert(id, open_apps(id, target, tap.sender(), proxy));
        self.taps.insert(id, tap);
        Some(id)
    }

    /// The recording or the live stopped reading `tap`: it leaves every stream, or its own System or
    /// app capture closes.
    fn drop_tap(&mut self, tap: TapId, audio: &mut Audio) {
        if !self.close_apps(tap, audio) {
            self.detach(tap, audio);
        }
        self.taps.remove(&tap);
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
