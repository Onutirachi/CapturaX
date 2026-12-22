//! What is left of the sound until its split ends (plan step 7, T027-T028): the recording's audio
//! inputs (recording data-model.md "Audio routing": the [`InputHub`]'s capture streams and
//! routes, System's and the apps' captures, and the recording taps, [`tap`]) and the app's event
//! sounds, played on the preview's output. The preview audio's executor
//! ([`crate::features::preview_audio::io`]) tells it at once what they hear of the preview's
//! session; `App` runs the rest.

pub(crate) mod tap;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use ::audio::resample;
use platform::audio::{AudioEvent, Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format, SessionEvent};

use crate::app::UserEvent;
use crate::inputs::{self, InputHub, Route, TapId};
use crate::services::audio::{Audio, Closed, Closing, ClosingKind};
use crate::sounds::{PreviewFeed, PreviewOutput, Sounds};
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

/// A recording's System or app capture: its own, not the hub's (data-model.md "Audio routing").
struct AppsCapture {
    capture: Capture,
    closed: Arc<Closed>,
}

/// A recording's capture stream (recording research R12).
struct OpenCapture {
    capture: Capture,
    feed: Arc<CaptureFeed>,
    closed: Arc<Closed>,
}

/// The recording's inputs and the app's event sounds.
pub struct Sound {
    /// The app's event sounds, played on the preview's output.
    sounds: Sounds,
    /// The recording's inputs (data-model.md "Audio routing"): the hub, its capture streams by
    /// number and the taps.
    inputs: InputHub,
    captures: HashMap<u64, OpenCapture>,
    taps: HashMap<TapId, RecordTap>,
    /// System's and the apps' captures by their tap.
    apps: HashMap<TapId, AppsCapture>,
    proxy: crate::core::Proxy,
}

/// The preview session's output as the sound player plays on it: the preview's feed, once its
/// output opened in `format` (the preview audio's fact).
fn preview_feed(format: Option<resample::Format>, audio: &Audio) -> PreviewFeed<'_> {
    let format = format?;
    audio.preview().map(|feed| (&**feed, Some(format)))
}

impl Sound {
    pub fn new(proxy: crate::core::Proxy) -> Self {
        Self {
            sounds: Sounds::new(proxy.clone()),
            inputs: InputHub::new(),
            captures: HashMap::new(),
            taps: HashMap::new(),
            apps: HashMap::new(),
            proxy,
        }
    }

    /// The audio monitor's event: the inputs' capture streams follow their endpoints.
    pub fn monitor(&mut self, event: &AudioEvent, audio: &mut Audio) {
        let commands = self.inputs.monitor(event, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// Preview session `number` reported `Closed`: the inputs waiting for its device go on.
    pub fn session_closed(&mut self, number: u64, audio: &mut Audio) {
        let commands = self.inputs.session_closed(number, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// The preview session's input `input_id` opened: taps on it may route to it.
    pub fn preview_live(&mut self, input_id: &str, audio: &mut Audio) {
        let commands = self.inputs.preview_live(input_id, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// The preview session's input failed.
    pub fn preview_lost(&mut self, audio: &mut Audio) {
        let commands = self.inputs.preview_lost(Instant::now());
        self.run_inputs(commands, audio);
    }

    /// A preview session asks for `input` (exclusive or not): a capture stream holding it gives
    /// it up, and is waited for as an older session.
    pub fn preview_asked(&mut self, input: Option<&str>, exclusive: bool, audio: &mut Audio) {
        let commands = self.inputs.preview_asked(input, exclusive, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// The preview session `number` closes (None: none was open).
    pub fn preview_closed(&mut self, number: Option<u64>, audio: &mut Audio) {
        let commands = self.inputs.preview_closed(number, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// The preview's output changed state: the sound player follows it; `format`: the format its
    /// output opened in.
    pub fn preview_output(&mut self, state: PreviewOutput, format: Option<resample::Format>, audio: &mut Audio) {
        let closing = self.sounds.preview(state, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// Plays an event sound on the output chosen for the preview audio (screenshot FR-010):
    /// `output`, or the preview's own once it opened in `format`.
    pub fn play(
        &mut self,
        effect: ::audio::sound::Sound,
        output: Option<String>,
        format: Option<resample::Format>,
        audio: &mut Audio,
    ) {
        let closing = self.sounds.play(effect, output, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// An event of the sound player's output-only session.
    pub fn sound_session(&mut self, event: SessionEvent, format: Option<resample::Format>, audio: &mut Audio) {
        if let SessionEvent::Closed { number } = event {
            audio.closed(number, ClosingKind::Sound);
        }
        let closing = self.sounds.event(event, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// The sound player's timers: a play that waited too long, a session to close.
    pub fn tick_sounds(&mut self, now: Instant, format: Option<resample::Format>, audio: &mut Audio) {
        if self.sounds.next_wake().is_some_and(|at| now >= at) {
            let closing = self.sounds.tick(now, preview_feed(format, audio));
            audio.closing(closing);
        }
    }

    /// When [`Sound::tick_sounds`] has something to do.
    pub fn next_sounds(&self) -> Option<Instant> {
        self.sounds.next_wake()
    }

    /// Records input `endpoint` into `input` (one source of the recording that started at
    /// `zero`): a tap on the preview's input when it has it open, else on a capture stream of its
    /// own (recording research R12). None when the tap's thread cannot start.
    pub fn record_input(
        &mut self,
        endpoint: &str,
        input: record::pipeline::AudioInput,
        zero: Instant,
        audio: &mut Audio,
    ) -> Option<TapId> {
        let tap = match RecordTap::start(input, zero, endpoint) {
            Ok(tap) => tap,
            Err(e) => {
                log::error!("record tap on {endpoint}: no thread: {e}");
                return None;
            }
        };
        let (id, commands) = self.inputs.add_tap(endpoint, Instant::now());
        log::info!("record tap {id} on {endpoint}");
        self.taps.insert(id, tap);
        self.run_inputs(commands, audio);
        Some(id)
    }

    /// Records `target` (System or an app) into `input`, a parts source when `parts`
    /// (`Track::parts`), through a capture of its own (research R10, R11). None when the tap's
    /// thread cannot start. A capture that fails leaves the track silent.
    pub fn record_apps(
        &mut self,
        target: CaptureTarget,
        input: record::pipeline::AudioInput,
        zero: Instant,
        parts: bool,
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
        let id = self.inputs.reserve_tap();
        log::info!("record tap {id} on {target:?}");
        let removed = tap.sender();
        let closed = Arc::new(Closed::default());
        let on_closed = Arc::clone(&closed);
        let proxy = self.proxy.clone();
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
                let _ = proxy.send_event(UserEvent::AppsCapture { tap: id, event });
            }
        });
        self.taps.insert(id, tap);
        self.apps.insert(id, AppsCapture { capture, closed });
        Some(id)
    }

    /// An event of the System or app capture of tap `tap` (its parts go to the tap directly).
    pub fn apps_capture_event(&mut self, tap: TapId, event: CaptureEvent, audio: &mut Audio) {
        match event {
            CaptureEvent::Opened { format } => log::info!("record tap {tap}: capture opened in {format}"),
            CaptureEvent::Error(error) => {
                log::warn!("record tap {tap}: capture failed ({error:?}); its track stays silent");
            }
            CaptureEvent::Closed => audio.closed(tap, ClosingKind::Apps),
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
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

    /// The recording stopped reading this tap; a capture stream no tap reads closes.
    pub fn drop_record_input(&mut self, tap: TapId, audio: &mut Audio) {
        if self.close_apps(tap, audio) {
            self.taps.remove(&tap);
            return;
        }
        self.detach(tap, audio);
        self.taps.remove(&tap);
        let commands = self.inputs.remove_tap(tap, Instant::now());
        self.run_inputs(commands, audio);
    }

    /// An event of capture stream `number` (`App` then lets a queued preview session open).
    pub fn capture_event(&mut self, number: u64, event: CaptureEvent, audio: &mut Audio) {
        let now = Instant::now();
        match event {
            CaptureEvent::Opened { format } => log::info!("capture {number}: opened in {format}"),
            CaptureEvent::Error(error) => {
                log::info!("capture {number}: {error:?}");
                let commands = self.inputs.capture_error(number, &error, now);
                self.run_inputs(commands, audio);
            }
            CaptureEvent::Closed => audio.closed(number, ClosingKind::Capture),
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
    }

    /// The hub's retries and release waits.
    pub fn tick_inputs(&mut self, now: Instant, audio: &mut Audio) {
        if self.inputs.next_wake().is_some_and(|at| now >= at) {
            let commands = self.inputs.tick(now);
            self.run_inputs(commands, audio);
        }
    }

    /// When [`Sound::tick_inputs`] has something to do.
    pub fn next_inputs(&self) -> Option<Instant> {
        self.inputs.next_wake()
    }

    /// A recording tap's follower ratio (the `[record]` line, recording contracts/stats.md).
    pub fn tap_ratio(&self, tap: TapId) -> Option<f64> {
        self.taps.get(&tap).map(RecordTap::ratio)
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

    /// Runs the hub's commands.
    fn run_inputs(&mut self, commands: Vec<inputs::Command>, audio: &mut Audio) {
        for command in commands {
            match command {
                inputs::Command::Open { endpoint, number } => {
                    log::info!("capture {number}: open {endpoint}");
                    let feed = Arc::new(CaptureFeed::default());
                    let closed = Arc::new(Closed::default());
                    let on_closed = Arc::clone(&closed);
                    let proxy = self.proxy.clone();
                    let capture = Capture::open(
                        CaptureTarget::Input(endpoint),
                        Arc::clone(&feed) as Arc<dyn CaptureSamples>,
                        move |event| {
                            if matches!(event, CaptureEvent::Closed) {
                                on_closed.set();
                            }
                            let _ = proxy.send_event(UserEvent::Capture { number, event });
                        },
                    );
                    self.captures.insert(number, OpenCapture { capture, feed, closed });
                }
                inputs::Command::Close { number } => {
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
                inputs::Command::Route { tap, route } => {
                    self.detach(tap, audio);
                    let Some(sender) = self.taps.get(&tap).map(RecordTap::sender) else {
                        continue;
                    };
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
        }
    }

    /// Quit (research R9): every capture and the sound player's session are asked to close; the
    /// preview audio's executor then gives them at most `CLOSE_WAIT` to release their devices.
    pub fn quit(&mut self, audio: &mut Audio) {
        let apps: Vec<TapId> = self.apps.keys().copied().collect();
        for tap in apps {
            self.close_apps(tap, audio);
        }
        self.taps.clear();
        let inputs = self.inputs.close_all();
        self.run_inputs(inputs, audio);
        let closing = self.sounds.quit();
        audio.closing(closing);
    }
}
