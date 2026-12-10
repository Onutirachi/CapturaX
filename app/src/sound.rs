//! Runs the preview audio's commands (plan "Startup and quit", research R9): the platform's audio
//! monitor and session, and the bridge between the session's two sides. The decisions are
//! [`AudioController`]'s; this module only carries them out, and nothing here waits for an audio
//! thread except the quit, at most [`CLOSE_WAIT`]. A session asked to open while an older one is
//! still closing is queued until that one's `Closed` (at most [`CLOSE_WAIT`]), so a device the
//! older one held exclusive is free (data-model.md "Audio session").
//!
//! It also runs the recording's audio inputs (recording data-model.md "Audio routing"): the
//! [`InputHub`]'s capture streams and routes, System's and the apps' captures, and the recording
//! taps ([`tap`]).

mod tap;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ::audio::bridge::Bridge;
use ::audio::resample;
use ::audio::sound::Voice;
use platform::audio::{
    Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format, Monitor, Samples, Session, SessionEvent,
    SessionRequest, Side,
};
use winit::event_loop::EventLoopProxy;

use crate::app::UserEvent;
use crate::audio::{AudioController, Command, Event, VideoDevice};
use crate::inputs::{self, InputHub, Route, TapId};
use crate::sounds::{PreviewFeed, PreviewOutput, Sounds};
use crate::stats::AudioSide;
use tap::{RecordTap, TapSender, Taps};

/// The longest the quit waits for the audio session's `Closed` (research R9).
const CLOSE_WAIT: Duration = Duration::from_secs(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The formats the session's sides call [`Samples`] with, and the bridge made for them.
#[derive(Default)]
struct Formats {
    input: Option<resample::Format>,
    output: Option<resample::Format>,
    bridge: Option<Arc<Bridge>>,
    /// The app's sound mixed over the output (screenshot research R10), set by the sound player.
    voice: Option<Arc<Voice>>,
}

/// One session's [`Samples`]: the input's samples go into the bridge, the output's come out of it,
/// with the sound player's voice mixed over them.
///
/// The bridge is made from the formats of the calls themselves, not from `Opened` (on Linux that
/// is the device node's format, research R3), once both sides have called; it is made again when
/// a side's format changes or the input reopens ([`Feed::restart_input`]). Until then the input's
/// samples are dropped and the output plays silence. Making it allocates on the audio thread,
/// once per bridge. An output-only session's feed never has a bridge: silence and the voice.
pub(crate) struct Feed {
    formats: Mutex<Formats>,
    /// The gain (`f32` bits), given to each new bridge.
    gain: AtomicU32,
    /// The recording taps routed to this session's input.
    taps: Taps,
}

impl Feed {
    pub(crate) fn new(gain: f32) -> Self {
        Self {
            formats: Mutex::default(),
            gain: AtomicU32::new(gain.to_bits()),
            taps: Taps::default(),
        }
    }

    /// The format the output's last `fill` ran in; None before the first.
    pub(crate) fn output_format(&self) -> Option<resample::Format> {
        lock(&self.formats).output
    }

    /// The voice mixed over the output.
    pub(crate) fn voice(&self) -> Option<Arc<Voice>> {
        lock(&self.formats).voice.clone()
    }

    /// Mixes `voice` over the output from the next `fill`, in place of the one before.
    pub(crate) fn set_voice(&self, voice: Arc<Voice>) {
        lock(&self.formats).voice = Some(voice);
    }

    /// The bridge for a call of `side` in `format`, made when both formats are known.
    fn bridge(&self, format: Format, input: bool) -> Option<Arc<Bridge>> {
        self.side(format, input).0
    }

    /// [`Feed::bridge`], and the voice, under one lock.
    fn side(&self, format: Format, input: bool) -> (Option<Arc<Bridge>>, Option<Arc<Voice>>) {
        let format = resample::Format {
            rate: format.rate,
            channels: format.channels,
        };
        let mut formats = lock(&self.formats);
        let side = if input { &mut formats.input } else { &mut formats.output };
        if *side != Some(format) {
            *side = Some(format);
            formats.bridge = None;
        }
        if formats.bridge.is_none()
            && let (Some(input), Some(output)) = (formats.input, formats.output)
        {
            let bridge = Bridge::new(input, output);
            bridge.set_gain(f32::from_bits(self.gain.load(Ordering::Relaxed)));
            formats.bridge = Some(Arc::new(bridge));
        }
        (formats.bridge.clone(), formats.voice.clone())
    }

    /// The bridge playing now, if both sides have called.
    fn current(&self) -> Option<Arc<Bridge>> {
        lock(&self.formats).bridge.clone()
    }

    /// The input reopens: the next bridge starts empty with the new input's format.
    fn restart_input(&self) {
        let mut formats = lock(&self.formats);
        formats.input = None;
        formats.bridge = None;
    }

    fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
        if let Some(bridge) = &lock(&self.formats).bridge {
            bridge.set_gain(gain);
        }
    }
}

impl Samples for Feed {
    fn on_input(&self, samples: &[f32], format: Format, captured: Instant) {
        self.taps.push(samples, format, captured);
        if let Some(bridge) = self.bridge(format, true) {
            let frames = samples.len() / usize::from(format.channels.max(1));
            bridge.set_input_period(u32::try_from(frames).unwrap_or(u32::MAX));
            bridge.push(samples);
        }
    }

    fn fill(&self, out: &mut [f32], format: Format) {
        let (bridge, voice) = self.side(format, false);
        match bridge {
            Some(bridge) => bridge.pull(out),
            None => out.fill(0.0),
        }
        if let Some(voice) = voice {
            voice.mix(
                out,
                resample::Format {
                    rate: format.rate,
                    channels: format.channels,
                },
            );
        }
    }
}

/// Set once a session reported `Closed`.
#[derive(Default)]
pub(crate) struct Closed {
    done: Mutex<bool>,
    signal: Condvar,
}

impl Closed {
    pub(crate) fn set(&self) {
        *lock(&self.done) = true;
        self.signal.notify_all();
    }

    /// Waits until set or `deadline`; true when set.
    fn wait_until(&self, deadline: Instant) -> bool {
        let mut done = lock(&self.done);
        while !*done {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            done = self
                .signal
                .wait_timeout(done, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

/// Whose session a [`Closing`] is; each kind numbers its sessions on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosingKind {
    /// The preview's.
    Preview,
    /// The sound player's.
    Sound,
    /// A recording's capture stream.
    Capture,
    /// A recording's System or app capture, numbered by its tap.
    Apps,
}

/// A session asked to close whose `Closed` has not come.
pub(crate) struct Closing {
    pub number: u64,
    pub kind: ClosingKind,
    pub closed: Arc<Closed>,
    /// When it was asked.
    pub asked: Instant,
}

impl Closing {
    fn name(&self) -> String {
        let kind = match self.kind {
            ClosingKind::Preview => "audio",
            ClosingKind::Sound => "sound",
            ClosingKind::Capture => "capture",
            ClosingKind::Apps => "apps capture",
        };
        format!("{kind} session {}", self.number)
    }
}

/// The open platform session.
struct Open {
    number: u64,
    session: Session,
    feed: Arc<Feed>,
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

/// When the sessions asked to close at `asked` stop holding a new one back: each one's `Closed`,
/// or [`CLOSE_WAIT`] after it was asked. None: nothing holds it back.
fn held_until(asked: impl Iterator<Item = Instant>) -> Option<Instant> {
    asked.map(|at| at + CLOSE_WAIT).max()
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

/// The preview's sound in the app: the controller, the monitor and the open session.
pub struct Sound {
    controller: AudioController,
    monitor: Option<Monitor>,
    open: Option<Open>,
    /// The sessions asked to close whose `Closed` has not come, the sound player's too: a new
    /// preview session waits for them.
    closing: Vec<Closing>,
    /// The app's event sounds, played on the preview's output.
    sounds: Sounds,
    /// The session that opens once `closing` is empty or has waited [`CLOSE_WAIT`].
    queued: Option<Queued>,
    /// Some with `--stats`.
    stats: Option<StatsClock>,
    /// The recording's inputs (data-model.md "Audio routing"): the hub, its capture streams by
    /// number and the taps.
    inputs: InputHub,
    captures: HashMap<u64, OpenCapture>,
    taps: HashMap<TapId, RecordTap>,
    /// System's and the apps' captures by their tap, and those asked to close (they hold no
    /// device: only the quit waits for them).
    apps: HashMap<TapId, AppsCapture>,
    apps_closing: Vec<Closing>,
    proxy: EventLoopProxy<UserEvent>,
}

impl Sound {
    /// `stats`: print the `--stats` lines.
    pub fn new(proxy: EventLoopProxy<UserEvent>, stats: bool) -> Self {
        Self {
            controller: AudioController::new(),
            monitor: None,
            open: None,
            closing: Vec::new(),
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
            apps_closing: Vec::new(),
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
    pub fn print_stats(&mut self, now: Instant) {
        let (Some(clock), Some(open)) = (&mut self.stats, &self.open) else {
            return;
        };
        if clock.next.is_none_or(|next| now < next) {
            return;
        }
        clock.next = Some(now + Duration::from_secs(1));
        let t = now.saturating_duration_since(clock.origin).as_secs();
        let stats = open.feed.current().map(|bridge| bridge.take_stats());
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

    /// Starts the audio monitor; its events come back as [`UserEvent::Audio`]. Without it the
    /// video plays without sound.
    pub fn start(&mut self) {
        let proxy = self.proxy.clone();
        match Monitor::start(move |event| {
            let _ = proxy.send_event(UserEvent::Audio(Event::Monitor(event)));
        }) {
            Ok(monitor) => self.monitor = Some(monitor),
            Err(err) => log::error!("audio monitor unavailable: {err}"),
        }
    }

    /// A video session opened on `device` (preview states Opening, Playing, No signal follow).
    pub fn video_opened(&mut self, session: u64, device: &capture::Device, settings: &settings::Settings) {
        let device = VideoDevice {
            id: device.id.clone(),
            base_name: device.base_name.clone(),
            link: platform::audio::video_link(&device.id),
        };
        log::info!("video device {} audio link {:?}", device.id, device.link);
        self.handle(Event::VideoOpened { session, device }, settings);
    }

    /// While no video session is open, the device whose audio choices the Audio select shows (the
    /// one showing the preview would open, preview extras FR-010a); None otherwise. Its link is
    /// read only when the device changes.
    pub fn video_chosen(&mut self, device: Option<&capture::Device>, settings: &settings::Settings) {
        if self.controller.chosen().map(|d| d.id.as_str()) == device.map(|d| d.id.as_str()) {
            return;
        }
        let device = device.map(|device| VideoDevice {
            id: device.id.clone(),
            base_name: device.base_name.clone(),
            link: platform::audio::video_link(&device.id),
        });
        self.handle(Event::VideoChosen(device), settings);
    }

    pub fn video_closed(&mut self, session: u64, settings: &settings::Settings) {
        self.handle(Event::VideoClosed { session }, settings);
    }

    /// Hands an event to the controller and runs its commands; a state change is logged with the
    /// event that caused it.
    pub fn handle(&mut self, event: Event, settings: &settings::Settings) {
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
        self.run_inputs(inputs);
        match &event {
            Event::Session(SessionEvent::Closed { number }) => self.session_closed(*number, ClosingKind::Preview),
            Event::Session(event @ SessionEvent::Opened { number, side, .. }) => {
                log::info!("audio: {event:?}");
                self.side_opened(event);
                if *side == Side::Output && self.controller.session() == Some(*number) {
                    self.preview_output(PreviewOutput::Open);
                }
            }
            // The preview's output stopped: sounds go elsewhere unless a reopen follows.
            Event::Session(SessionEvent::Error {
                number,
                side: Side::Output,
                ..
            }) if self.controller.session() == Some(*number) => self.preview_output(PreviewOutput::Closed),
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
            self.run(command, settings);
        }
        self.open_queued(Instant::now());
    }

    /// A session reported `Closed`: no longer holds a new one back.
    fn session_closed(&mut self, number: u64, kind: ClosingKind) {
        if let Some(at) = self.closing.iter().position(|c| c.number == number && c.kind == kind) {
            let closing = self.closing.swap_remove(at);
            // SC-008: every close under 1 s, read from this line (quickstart).
            log::info!(
                "{} closed in {:.0} ms",
                closing.name(),
                closing.asked.elapsed().as_secs_f64() * 1e3
            );
        }
    }

    /// The preview session's output as the sound player plays on it.
    fn preview_feed(open: Option<&Open>) -> PreviewFeed<'_> {
        open.filter(|open| open.output.is_some()).map(|open| {
            let opened = open.output.as_ref().map(|side| resample::Format {
                rate: side.format.rate,
                channels: side.format.channels,
            });
            (&*open.feed, opened)
        })
    }

    /// The preview's output changed state: the sound player follows it.
    fn preview_output(&mut self, state: PreviewOutput) {
        let closing = self.sounds.preview(state, Self::preview_feed(self.open.as_ref()));
        self.closing.extend(closing);
    }

    /// Plays an event sound on the output chosen for the preview audio (screenshot FR-010).
    pub fn play(&mut self, effect: ::audio::sound::Sound, settings: &settings::Settings) {
        let output = self.controller.sound_output(settings);
        let closing = self.sounds.play(effect, output, Self::preview_feed(self.open.as_ref()));
        self.closing.extend(closing);
    }

    /// An event of the sound player's output-only session.
    pub fn sound_session(&mut self, event: SessionEvent) {
        if let SessionEvent::Closed { number } = event {
            self.session_closed(number, ClosingKind::Sound);
        }
        let closing = self.sounds.event(event, Self::preview_feed(self.open.as_ref()));
        self.closing.extend(closing);
        self.open_queued(Instant::now());
    }

    /// The sound player's timers: a play that waited too long, a session to close.
    pub fn tick_sounds(&mut self, now: Instant) {
        if self.sounds.next_wake().is_some_and(|at| now >= at) {
            let closing = self.sounds.tick(now, Self::preview_feed(self.open.as_ref()));
            self.closing.extend(closing);
        }
    }

    /// When [`Sound::tick_sounds`] has something to do.
    pub fn next_sounds(&self) -> Option<Instant> {
        self.sounds.next_wake()
    }

    /// When the queued session opens even if the older ones have not closed; None: nothing queued.
    pub fn next_open(&self) -> Option<Instant> {
        self.queued.as_ref()?;
        held_until(self.closing.iter().map(|c| c.asked))
    }

    /// Opens the queued session once no older one is closing, or once they had [`CLOSE_WAIT`].
    pub fn open_queued(&mut self, now: Instant) {
        if self.queued.is_none() {
            return;
        }
        if self.closing.is_empty() {
            let queued = self.queued.take().expect("checked");
            self.open_now(queued);
        } else if held_until(self.closing.iter().map(|c| c.asked)).is_some_and(|at| now >= at) {
            let queued = self.queued.take().expect("checked");
            log::warn!(
                "audio session {}: an older session did not close within {CLOSE_WAIT:?}; opening anyway",
                queued.request.number
            );
            self.open_now(queued);
        }
    }

    fn run(&mut self, command: Command, settings: &settings::Settings) {
        match command {
            Command::Open(request) => {
                self.close();
                let inputs =
                    self.inputs
                        .preview_asked(request.input.as_deref(), request.input_exclusive, Instant::now());
                // An exclusive input a capture stream holds is waited for as an older session.
                self.run_inputs(inputs);
                // The sound player's session closes, and is waited for as an older one.
                self.preview_output(PreviewOutput::Opening);
                let gain = ::audio::volume::gain(settings.audio.volume, settings.audio.muted);
                let queued = Queued { request, gain };
                // A close that never came holds nothing back after CLOSE_WAIT.
                let held = held_until(self.closing.iter().map(|c| c.asked));
                if held.is_none_or(|at| Instant::now() >= at) {
                    self.open_now(queued);
                } else {
                    log::info!(
                        "audio session {}: waits for {:?} to close",
                        queued.request.number,
                        self.closing.iter().map(Closing::name).collect::<Vec<_>>()
                    );
                    self.queued = Some(queued);
                }
            }
            command @ (Command::ReopenInput { .. } | Command::ReopenOutput { .. } | Command::SetGain(_))
                if self.queued.is_some() =>
            {
                if matches!(command, Command::ReopenOutput { .. }) {
                    self.preview_output(PreviewOutput::Opening);
                }
                if let Command::ReopenInput { input, exclusive } = &command {
                    let inputs = self.inputs.preview_asked(Some(input), *exclusive, Instant::now());
                    self.run_inputs(inputs);
                }
                self.queued.as_mut().expect("checked").apply(&command);
            }
            Command::ReopenInput { input, exclusive } => {
                let inputs = self.inputs.preview_asked(Some(&input), exclusive, Instant::now());
                self.run_inputs(inputs);
                if let Some(open) = &mut self.open {
                    open.feed.restart_input();
                    open.input_id.clone_from(&input);
                    open.session.reopen_input(input, exclusive);
                }
            }
            Command::ReopenOutput { output, exclusive } => {
                if let Some(open) = &mut self.open {
                    open.output_id.clone_from(&output);
                    open.session.reopen_output(output, exclusive);
                    self.preview_output(PreviewOutput::Opening);
                }
            }
            Command::Close => {
                self.close();
                self.preview_output(PreviewOutput::Closed);
            }
            Command::SetGain(gain) => {
                if let Some(open) = &self.open {
                    open.feed.set_gain(gain);
                }
            }
        }
    }

    /// Opens the session now (no older one holds its devices).
    fn open_now(&mut self, queued: Queued) {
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
        self.open = Some(Open {
            number,
            session,
            feed,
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
    fn close(&mut self) {
        self.queued = None;
        let number = self.open.as_ref().map(|open| open.number);
        if let Some(mut open) = self.open.take() {
            open.feed.taps.clear();
            open.session.close();
            self.closing.push(Closing {
                number: open.number,
                kind: ClosingKind::Preview,
                closed: open.closed,
                asked: Instant::now(),
            });
        }
        let inputs = self.inputs.preview_closed(number, Instant::now());
        self.run_inputs(inputs);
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
        self.run_inputs(commands);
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
    pub fn apps_capture_event(&mut self, tap: TapId, event: CaptureEvent) {
        match event {
            CaptureEvent::Opened { format } => log::info!("record tap {tap}: capture opened in {format}"),
            CaptureEvent::Error(error) => {
                log::warn!("record tap {tap}: capture failed ({error:?}); its track stays silent");
            }
            CaptureEvent::Closed => {
                if let Some(at) = self.apps_closing.iter().position(|c| c.number == tap) {
                    let closing = self.apps_closing.swap_remove(at);
                    log::info!(
                        "{} closed in {:.0} ms",
                        closing.name(),
                        closing.asked.elapsed().as_secs_f64() * 1e3
                    );
                }
            }
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
    }

    /// Closes the System or app capture of `tap`; false when the tap is the hub's.
    fn close_apps(&mut self, tap: TapId) -> bool {
        let Some(mut open) = self.apps.remove(&tap) else {
            return false;
        };
        open.capture.close();
        self.apps_closing.push(Closing {
            number: tap,
            kind: ClosingKind::Apps,
            closed: open.closed,
            asked: Instant::now(),
        });
        true
    }

    /// The recording stopped reading this tap; a capture stream no tap reads closes.
    pub fn drop_record_input(&mut self, tap: TapId) {
        if self.close_apps(tap) {
            self.taps.remove(&tap);
            return;
        }
        self.detach(tap);
        self.taps.remove(&tap);
        let commands = self.inputs.remove_tap(tap, Instant::now());
        self.run_inputs(commands);
    }

    /// An event of capture stream `number`.
    pub fn capture_event(&mut self, number: u64, event: CaptureEvent) {
        let now = Instant::now();
        match event {
            CaptureEvent::Opened { format } => log::info!("capture {number}: opened in {format}"),
            CaptureEvent::Error(error) => {
                log::info!("capture {number}: {error:?}");
                let commands = self.inputs.capture_error(number, &error, now);
                self.run_inputs(commands);
            }
            CaptureEvent::Closed => self.session_closed(number, ClosingKind::Capture),
            CaptureEvent::PartAdded(_) | CaptureEvent::PartRemoved(_) => {}
        }
        self.open_queued(now);
    }

    /// The hub's retries and release waits.
    pub fn tick_inputs(&mut self, now: Instant) {
        if self.inputs.next_wake().is_some_and(|at| now >= at) {
            let commands = self.inputs.tick(now);
            self.run_inputs(commands);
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
    fn detach(&self, tap: TapId) {
        if let Some(open) = &self.open {
            open.feed.taps.remove(tap);
        }
        for capture in self.captures.values() {
            capture.feed.0.remove(tap);
        }
    }

    /// Runs the hub's commands.
    fn run_inputs(&mut self, commands: Vec<inputs::Command>) {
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
                        self.closing.push(Closing {
                            number,
                            kind: ClosingKind::Capture,
                            closed: open.closed,
                            asked: Instant::now(),
                        });
                    }
                }
                inputs::Command::Route { tap, route } => {
                    self.detach(tap);
                    let Some(sender) = self.taps.get(&tap).map(RecordTap::sender) else {
                        continue;
                    };
                    match route {
                        Route::None => {}
                        Route::Preview => {
                            if let Some(open) = &self.open {
                                open.feed.taps.add(tap, sender);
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

    /// Quit (research R9): the open session closes and the audio threads get at most
    /// [`CLOSE_WAIT`] to release their devices; then the monitor stops. A close that does not come
    /// is logged and the quit goes on (the process exits after the settings are saved).
    pub fn quit(&mut self) {
        self.close();
        let apps: Vec<TapId> = self.apps.keys().copied().collect();
        for tap in apps {
            self.close_apps(tap);
        }
        self.closing.append(&mut self.apps_closing);
        self.taps.clear();
        let inputs = self.inputs.close_all();
        self.run_inputs(inputs);
        let closing = self.sounds.quit();
        self.closing.extend(closing);
        let deadline = Instant::now() + CLOSE_WAIT;
        let started = Instant::now();
        for closing in self.closing.drain(..) {
            let name = closing.name();
            if closing.closed.wait_until(deadline) {
                log::info!(
                    "{name} closed {:.0} ms into the quit",
                    started.elapsed().as_secs_f64() * 1e3
                );
            } else {
                log::warn!("{name} did not close within {CLOSE_WAIT:?}; quitting anyway");
            }
        }
        self.monitor = None;
    }
}

#[cfg(test)]
mod tests {
    use platform::audio::SampleFormat;

    use super::*;

    fn format(rate: u32, channels: u16) -> Format {
        Format {
            rate,
            channels,
            sample: SampleFormat::F32,
        }
    }

    fn current(feed: &Feed) -> Option<Arc<Bridge>> {
        feed.current()
    }

    #[test]
    fn the_bridge_is_made_from_the_calls_formats_once_both_sides_called() {
        let feed = Feed::new(1.0);
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        assert!(current(&feed).is_none(), "no output format yet");
        let mut out = [1.0; 64];
        feed.fill(&mut out, format(44100, 1));
        assert!(out.iter().all(|s| *s == 0.0), "silence before priming");
        let bridge = current(&feed).expect("both formats known");
        assert_eq!(
            bridge.input(),
            resample::Format {
                rate: 48000,
                channels: 2
            }
        );
        assert_eq!(
            bridge.output(),
            resample::Format {
                rate: 44100,
                channels: 1
            }
        );
        // Same formats keep the bridge; another output format makes a new one.
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        assert!(Arc::ptr_eq(&bridge, &current(&feed).unwrap()));
        feed.fill(&mut out, format(48000, 1));
        assert!(!Arc::ptr_eq(&bridge, &current(&feed).unwrap()));
    }

    #[test]
    fn an_input_reopen_starts_an_empty_bridge_with_the_new_format() {
        let feed = Feed::new(1.0);
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        feed.fill(&mut [0.0; 64], format(48000, 2));
        assert!(current(&feed).is_some());
        feed.restart_input();
        assert!(current(&feed).is_none());
        feed.fill(&mut [0.0; 64], format(48000, 2));
        assert!(current(&feed).is_none(), "waits for the new input's first call");
        feed.on_input(&[0.5; 32], format(32000, 1), Instant::now());
        assert_eq!(
            current(&feed).unwrap().input(),
            resample::Format {
                rate: 32000,
                channels: 1
            }
        );
    }

    #[test]
    fn the_voice_plays_over_the_output_with_or_without_a_bridge() {
        use ::audio::sound::{Decoded, GAIN, prepare};
        let mono = resample::Format {
            rate: 48000,
            channels: 1,
        };
        let feed = Feed::new(1.0);
        assert_eq!(feed.output_format(), None);
        let mut out = [1.0; 4];
        feed.fill(&mut out, format(48000, 1));
        assert_eq!(feed.output_format(), Some(mono));
        let voice = Arc::new(Voice::new(prepare(
            &Decoded {
                format: mono,
                samples: vec![1.0, -1.0],
            },
            mono,
        )));
        feed.set_voice(Arc::clone(&voice));
        voice.play();
        // An output-only feed: no input, so silence and the voice.
        feed.fill(&mut out, format(48000, 1));
        assert_eq!(out, [GAIN, -GAIN, 0.0, 0.0]);
        // A voice of another format adds nothing.
        voice.play();
        feed.fill(&mut out, format(44100, 1));
        assert_eq!(out, [0.0; 4]);
    }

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

    #[test]
    fn older_sessions_hold_a_new_one_back_at_most_the_close_wait() {
        assert_eq!(held_until(std::iter::empty()), None);
        let start = Instant::now();
        let later = start + Duration::from_millis(300);
        assert_eq!(held_until([start, later].into_iter()), Some(later + CLOSE_WAIT));
    }

    #[test]
    fn closed_wakes_a_waiter_and_a_missing_close_times_out() {
        let closed = Arc::new(Closed::default());
        assert!(!closed.wait_until(Instant::now() + Duration::from_millis(20)));
        let setter = Arc::clone(&closed);
        let thread = std::thread::spawn(move || setter.set());
        assert!(closed.wait_until(Instant::now() + CLOSE_WAIT));
        thread.join().unwrap();
    }
}
