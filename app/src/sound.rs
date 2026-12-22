//! Runs the preview audio's commands (plan "Startup and quit", research R9): the preview's platform
//! session, opened on the shared audio service ([`crate::services::audio`]: the monitor, the
//! bridge and the sessions closing). The decisions are [`AudioController`]'s; this module only
//! carries them out. A session asked to open while an older one is still closing is queued until
//! that one's `Closed` (at most [`CLOSE_WAIT`]), so a device the older one held exclusive is free
//! (data-model.md "Audio session").
//!
//! It also runs the recording's audio inputs (recording data-model.md "Audio routing"): the
//! [`InputHub`]'s capture streams and routes, System's and the apps' captures, and the recording
//! taps ([`tap`]).

pub(crate) mod tap;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ::audio::resample;
use platform::audio::{
    Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format, Samples, Session, SessionEvent, SessionRequest, Side,
};

use crate::app::UserEvent;
use crate::audio::{AudioController, Command, Event, VideoDevice};
use crate::inputs::{self, InputHub, Route, TapId};
use crate::services::audio::{Audio, CLOSE_WAIT, Closed, Closing, ClosingKind, Feed};
use crate::sounds::{PreviewFeed, PreviewOutput, Sounds};
use crate::stats::AudioSide;
use tap::{RecordTap, TapSender, Taps};

/// The open platform session (its feed is the audio service's preview feed).
struct Open {
    number: u64,
    session: Session,
    closed: Arc<Closed>,
    /// The endpoints asked for (None: the system default output), as the last open or reopen said.
    input_id: String,
    output_id: Option<String>,
    /// Each side as its last `Opened` said, for the `[audio-source]` line.
    input: Option<AudioSide>,
    output: Option<AudioSide>,
}

/// A session waiting for the older ones to close, with what was asked of it meanwhile.
#[derive(Debug, Clone, PartialEq)]
struct Queued {
    request: SessionRequest,
    gain: f32,
}

impl Queued {
    /// Applies a reopen or a gain asked while queued (an open or a close replaces or drops it).
    fn apply(&mut self, command: &Command) {
        match command {
            Command::ReopenInput { input, exclusive } => {
                self.request.input = Some(input.clone());
                self.request.input_exclusive = *exclusive;
            }
            Command::ReopenOutput { output, exclusive } => {
                self.request.output.clone_from(output);
                self.request.output_exclusive = *exclusive;
            }
            Command::SetGain(gain) => self.gain = *gain,
            Command::Open(_) | Command::Close => {}
        }
    }
}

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

/// The `--stats` lines' clock (contracts/stats.md).
struct StatsClock {
    /// Where `t` counts from: the video thread's start, so `[audio] t` matches `[loop] t`.
    origin: Instant,
    /// When the next `[audio]` line is due; None while no session is open.
    next: Option<Instant>,
}

/// The preview's sound in the app: the controller and the open session.
pub struct Sound {
    controller: AudioController,
    open: Option<Open>,
    /// The app's event sounds, played on the preview's output.
    sounds: Sounds,
    /// The session that opens once no older one holds it back ([`Audio::held`]) or they have
    /// waited [`CLOSE_WAIT`].
    queued: Option<Queued>,
    /// Some with `--stats`.
    stats: Option<StatsClock>,
    /// The recording's inputs (data-model.md "Audio routing"): the hub, its capture streams by
    /// number and the taps.
    inputs: InputHub,
    captures: HashMap<u64, OpenCapture>,
    taps: HashMap<TapId, RecordTap>,
    /// System's and the apps' captures by their tap.
    apps: HashMap<TapId, AppsCapture>,
    proxy: crate::core::Proxy,
}

impl Sound {
    /// `stats`: print the `--stats` lines.
    pub fn new(proxy: crate::core::Proxy, stats: bool) -> Self {
        Self {
            controller: AudioController::new(),
            open: None,
            sounds: Sounds::new(proxy.clone()),
            queued: None,
            stats: stats.then(|| StatsClock {
                origin: Instant::now(),
                next: None,
            }),
            inputs: InputHub::new(),
            captures: HashMap::new(),
            taps: HashMap::new(),
            apps: HashMap::new(),
            proxy,
        }
    }

    /// What the Audio select shows (its menu, value and the open video device).
    pub fn controller(&self) -> &AudioController {
        &self.controller
    }

    /// The video thread started at `origin`: the `[audio]` line's `t` counts from there, as the
    /// `[loop]` line's.
    pub fn stats_origin(&mut self, origin: Instant) {
        if let Some(clock) = &mut self.stats {
            clock.origin = origin;
        }
    }

    /// When the next `[audio]` line is due (`--stats` and a session open).
    pub fn next_stats(&self) -> Option<Instant> {
        self.stats.as_ref().and_then(|clock| clock.next)
    }

    /// Prints the `[audio]` line once its second has passed, with what the bridge did in it
    /// (`wait_ms=-/-` while no bridge plays).
    pub fn print_stats(&mut self, now: Instant, audio: &Audio) {
        let (Some(clock), Some(_)) = (&mut self.stats, &self.open) else {
            return;
        };
        if clock.next.is_none_or(|next| now < next) {
            return;
        }
        clock.next = Some(now + Duration::from_secs(1));
        let t = now.saturating_duration_since(clock.origin).as_secs();
        let stats = audio
            .preview()
            .and_then(|feed| feed.current())
            .map(|bridge| bridge.take_stats());
        crate::render::print_stats(&crate::stats::audio_line(t, stats));
    }

    /// A side of the open session opened: kept for the `[audio-source]` line, printed with
    /// `--stats` once both sides have opened (again at each reopen).
    fn side_opened(&mut self, event: &SessionEvent) {
        let SessionEvent::Opened {
            number,
            side,
            mode,
            format,
            period_ms,
            reported_latency_ms,
        } = event
        else {
            return;
        };
        // Events of an older session are dropped (the open one is the controller's).
        if self.controller.session() != Some(*number) {
            return;
        }
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let id = match side {
            platform::audio::Side::Input => Some(open.input_id.as_str()),
            platform::audio::Side::Output => open.output_id.as_deref(),
        };
        let name = self
            .controller
            .endpoint_name(id)
            .or(id)
            .unwrap_or("system default")
            .to_owned();
        let opened = Some(AudioSide {
            name,
            mode: *mode,
            format: *format,
            period_ms: *period_ms,
            latency_ms: *reported_latency_ms,
        });
        match side {
            platform::audio::Side::Input => open.input = opened,
            platform::audio::Side::Output => open.output = opened,
        }
        if self.stats.is_some()
            && let (Some(input), Some(output)) = (&open.input, &open.output)
        {
            crate::render::print_stats(&crate::stats::audio_source(open.number, input, output));
        }
    }

    /// A video session opened on `device` (preview states Opening, Playing, No signal follow).
    pub fn video_opened(
        &mut self,
        session: u64,
        device: &capture::Device,
        audio: &mut Audio,
        settings: &settings::Settings,
    ) {
        let device = VideoDevice {
            id: device.id.clone(),
            base_name: device.base_name.clone(),
            link: platform::audio::video_link(&device.id),
        };
        log::info!("video device {} audio link {:?}", device.id, device.link);
        self.handle(Event::VideoOpened { session, device }, audio, settings);
    }

    /// While no video session is open, the device whose audio choices the Audio select shows (the
    /// one showing the preview would open, preview extras FR-010a); None otherwise. Its link is
    /// read only when the device changes.
    pub fn video_chosen(&mut self, device: Option<&capture::Device>, audio: &mut Audio, settings: &settings::Settings) {
        if self.controller.chosen().map(|d| d.id.as_str()) == device.map(|d| d.id.as_str()) {
            return;
        }
        let device = device.map(|device| VideoDevice {
            id: device.id.clone(),
            base_name: device.base_name.clone(),
            link: platform::audio::video_link(&device.id),
        });
        self.handle(Event::VideoChosen(device), audio, settings);
    }

    pub fn video_closed(&mut self, session: u64, audio: &mut Audio, settings: &settings::Settings) {
        self.handle(Event::VideoClosed { session }, audio, settings);
    }

    /// Hands an event to the controller and runs its commands; a state change is logged with the
    /// event that caused it.
    pub fn handle(&mut self, event: Event, audio: &mut Audio, settings: &settings::Settings) {
        let now = Instant::now();
        let current = |number: &u64| self.controller.session() == Some(*number);
        let inputs = match &event {
            Event::Monitor(event) => self.inputs.monitor(event, now),
            Event::Session(SessionEvent::Closed { number }) => self.inputs.session_closed(*number, now),
            Event::Session(SessionEvent::Opened {
                number,
                side: Side::Input,
                ..
            }) if current(number) => match &self.open {
                Some(open) => self.inputs.preview_live(&open.input_id, now),
                None => Vec::new(),
            },
            Event::Session(SessionEvent::Error {
                number,
                side: Side::Input,
                ..
            }) if current(number) => self.inputs.preview_lost(now),
            _ => Vec::new(),
        };
        self.run_inputs(inputs, audio);
        match &event {
            Event::Session(SessionEvent::Closed { number }) => audio.closed(*number, ClosingKind::Preview),
            Event::Session(event @ SessionEvent::Opened { number, side, .. }) => {
                log::info!("audio: {event:?}");
                self.side_opened(event);
                if *side == Side::Output && self.controller.session() == Some(*number) {
                    self.preview_output(PreviewOutput::Open, audio);
                }
            }
            // The preview's output stopped: sounds go elsewhere unless a reopen follows.
            Event::Session(SessionEvent::Error {
                number,
                side: Side::Output,
                ..
            }) if self.controller.session() == Some(*number) => self.preview_output(PreviewOutput::Closed, audio),
            _ => {}
        }
        let reason = event.reason();
        let before = self.controller.state();
        let commands = self.controller.handle(event, settings);
        let after = self.controller.state();
        if after != before {
            log::info!("audio state {before:?} -> {after:?} ({reason})");
        }
        for command in commands {
            self.run(command, audio, settings);
        }
        self.open_queued(Instant::now(), audio);
    }

    /// The preview session's output as the sound player plays on it.
    fn preview_feed<'a>(open: Option<&Open>, audio: &'a Audio) -> PreviewFeed<'a> {
        let opened = open.and_then(|open| open.output.as_ref())?;
        let format = resample::Format {
            rate: opened.format.rate,
            channels: opened.format.channels,
        };
        audio.preview().map(|feed| (&**feed, Some(format)))
    }

    /// The preview's output changed state: the sound player follows it.
    fn preview_output(&mut self, state: PreviewOutput, audio: &mut Audio) {
        let closing = self
            .sounds
            .preview(state, Self::preview_feed(self.open.as_ref(), audio));
        audio.closing(closing);
    }

    /// Plays an event sound on the output chosen for the preview audio (screenshot FR-010).
    pub fn play(&mut self, effect: ::audio::sound::Sound, audio: &mut Audio, settings: &settings::Settings) {
        let output = self.controller.sound_output(settings);
        let closing = self
            .sounds
            .play(effect, output, Self::preview_feed(self.open.as_ref(), audio));
        audio.closing(closing);
    }

    /// An event of the sound player's output-only session.
    pub fn sound_session(&mut self, event: SessionEvent, audio: &mut Audio) {
        if let SessionEvent::Closed { number } = event {
            audio.closed(number, ClosingKind::Sound);
        }
        let closing = self.sounds.event(event, Self::preview_feed(self.open.as_ref(), audio));
        audio.closing(closing);
        self.open_queued(Instant::now(), audio);
    }

    /// The sound player's timers: a play that waited too long, a session to close.
    pub fn tick_sounds(&mut self, now: Instant, audio: &mut Audio) {
        if self.sounds.next_wake().is_some_and(|at| now >= at) {
            let closing = self.sounds.tick(now, Self::preview_feed(self.open.as_ref(), audio));
            audio.closing(closing);
        }
    }

    /// When [`Sound::tick_sounds`] has something to do.
    pub fn next_sounds(&self) -> Option<Instant> {
        self.sounds.next_wake()
    }

    /// When the queued session opens even if the older ones have not closed; None: nothing queued.
    pub fn next_open(&self, audio: &Audio) -> Option<Instant> {
        self.queued.as_ref()?;
        audio.held_until()
    }

    /// Opens the queued session once no older one is closing, or once they had [`CLOSE_WAIT`].
    pub fn open_queued(&mut self, now: Instant, audio: &mut Audio) {
        if self.queued.is_none() {
            return;
        }
        if !audio.held() {
            let queued = self.queued.take().expect("checked");
            self.open_now(queued, audio);
        } else if audio.held_until().is_some_and(|at| now >= at) {
            let queued = self.queued.take().expect("checked");
            log::warn!(
                "audio session {}: an older session did not close within {CLOSE_WAIT:?}; opening anyway",
                queued.request.number
            );
            self.open_now(queued, audio);
        }
    }

    fn run(&mut self, command: Command, audio: &mut Audio, settings: &settings::Settings) {
        match command {
            Command::Open(request) => {
                self.close(audio);
                let inputs =
                    self.inputs
                        .preview_asked(request.input.as_deref(), request.input_exclusive, Instant::now());
                // An exclusive input a capture stream holds is waited for as an older session.
                self.run_inputs(inputs, audio);
                // The sound player's session closes, and is waited for as an older one.
                self.preview_output(PreviewOutput::Opening, audio);
                let gain = ::audio::volume::gain(settings.audio.volume, settings.audio.muted);
                let queued = Queued { request, gain };
                // A close that never came holds nothing back after CLOSE_WAIT.
                let held = audio.held_until();
                if held.is_none_or(|at| Instant::now() >= at) {
                    self.open_now(queued, audio);
                } else {
                    log::info!(
                        "audio session {}: waits for {:?} to close",
                        queued.request.number,
                        audio.holding()
                    );
                    self.queued = Some(queued);
                }
            }
            command @ (Command::ReopenInput { .. } | Command::ReopenOutput { .. } | Command::SetGain(_))
                if self.queued.is_some() =>
            {
                if matches!(command, Command::ReopenOutput { .. }) {
                    self.preview_output(PreviewOutput::Opening, audio);
                }
                if let Command::ReopenInput { input, exclusive } = &command {
                    let inputs = self.inputs.preview_asked(Some(input), *exclusive, Instant::now());
                    self.run_inputs(inputs, audio);
                }
                self.queued.as_mut().expect("checked").apply(&command);
            }
            Command::ReopenInput { input, exclusive } => {
                let inputs = self.inputs.preview_asked(Some(&input), exclusive, Instant::now());
                self.run_inputs(inputs, audio);
                if let Some(open) = &mut self.open {
                    if let Some(feed) = audio.preview() {
                        feed.restart_input();
                    }
                    open.input_id.clone_from(&input);
                    open.session.reopen_input(input, exclusive);
                }
            }
            Command::ReopenOutput { output, exclusive } => {
                if let Some(open) = &mut self.open {
                    open.output_id.clone_from(&output);
                    open.session.reopen_output(output, exclusive);
                    self.preview_output(PreviewOutput::Opening, audio);
                }
            }
            Command::Close => {
                self.close(audio);
                self.preview_output(PreviewOutput::Closed, audio);
            }
            Command::SetGain(gain) => {
                if let Some(feed) = audio.preview() {
                    feed.set_gain(gain);
                }
            }
        }
    }

    /// Opens the session now (no older one holds its devices).
    fn open_now(&mut self, queued: Queued, audio: &mut Audio) {
        let Queued { request, gain } = queued;
        let number = request.number;
        let feed = Arc::new(Feed::new(gain));
        let closed = Arc::new(Closed::default());
        let proxy = self.proxy.clone();
        log::info!(
            "audio session {number}: open {:?} -> {:?}",
            request.input,
            request.output
        );
        let on_closed = Arc::clone(&closed);
        let (input_id, output_id) = (request.input.clone().unwrap_or_default(), request.output.clone());
        let session = Session::open(request, Arc::clone(&feed) as Arc<dyn Samples>, move |event| {
            // Set here, not on the main thread: the quit waits for it there.
            if matches!(event, SessionEvent::Closed { .. }) {
                on_closed.set();
            }
            let _ = proxy.send_event(UserEvent::Audio(Event::Session(event)));
        });
        audio.set_preview(Some(feed));
        self.open = Some(Open {
            number,
            session,
            closed,
            input_id,
            output_id,
            input: None,
            output: None,
        });
        if let Some(clock) = &mut self.stats {
            clock.next = Some(Instant::now() + Duration::from_secs(1));
        }
    }

    /// Asks the open session to close and drops a queued one; returns at once (its `Closed` comes
    /// later).
    fn close(&mut self, audio: &mut Audio) {
        self.queued = None;
        let number = self.open.as_ref().map(|open| open.number);
        if let Some(mut open) = self.open.take() {
            if let Some(feed) = audio.preview() {
                feed.taps().clear();
            }
            audio.set_preview(None);
            open.session.close();
            audio.closing([Closing {
                number: open.number,
                kind: ClosingKind::Preview,
                closed: open.closed,
                asked: Instant::now(),
            }]);
        }
        let inputs = self.inputs.preview_closed(number, Instant::now());
        self.run_inputs(inputs, audio);
        if let Some(clock) = &mut self.stats {
            clock.next = None;
        }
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

    /// An event of capture stream `number`.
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
        self.open_queued(now, audio);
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

    /// Quit (research R9): every session and capture is asked to close, then the audio service
    /// gives them at most [`CLOSE_WAIT`] to release their devices and stops the monitor.
    pub fn quit(&mut self, audio: &mut Audio) {
        self.close(audio);
        let apps: Vec<TapId> = self.apps.keys().copied().collect();
        for tap in apps {
            self.close_apps(tap, audio);
        }
        self.taps.clear();
        let inputs = self.inputs.close_all();
        self.run_inputs(inputs, audio);
        let closing = self.sounds.quit();
        audio.closing(closing);
        audio.quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_session_takes_the_reopens_and_the_gain_asked_meanwhile() {
        let mut queued = Queued {
            request: SessionRequest {
                number: 2,
                input: Some("card".into()),
                output: None,
                input_exclusive: true,
                output_exclusive: false,
            },
            gain: 1.0,
        };
        queued.apply(&Command::ReopenInput {
            input: "mic".into(),
            exclusive: false,
        });
        queued.apply(&Command::ReopenOutput {
            output: Some("headset".into()),
            exclusive: true,
        });
        queued.apply(&Command::SetGain(0.25));
        assert_eq!(
            queued,
            Queued {
                request: SessionRequest {
                    number: 2,
                    input: Some("mic".into()),
                    output: Some("headset".into()),
                    input_exclusive: false,
                    output_exclusive: true,
                },
                gain: 0.25,
            }
        );
    }
}
