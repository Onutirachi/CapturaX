//! The streamer's wiring (direct link T026), the twin of app/src/app/recorder.rs: the Stream
//! panel's Go live and Stop go into the live's state machine (app/src/live.rs) and its commands
//! run here: the port bound and the server started on it, the live `Recorder` built on the
//! server's input, the footer's status, the notices and the quit that ends the live first.
//!
//! The sources attach through [`App::live_source`] and [`App::attach_live_sources`], the live's
//! source-attach hook: a device (T030, app/src/app/live_device.rs), a screen, window or portal
//! cast (T046, app/src/app/screen_source.rs as the screen hub's `Live` consumer) and the `Input`
//! sources of `live.sources` through the input hub (T030), System and the apps through captures of
//! their own (T049), as the recording's.

use std::time::{Duration, Instant};

use ::live::server::{BindError, Config, Server, ServerEvent};
use platform::audio::CaptureTarget;
use record::pipeline::{RecordError, RecordEvent, Recorder};
use settings::AudioSourceKind;
use slint::Global;

use super::device_source::Prepared;
use super::live_device::LiveDevice;
use super::screen_source::HeldScreen;
use super::{App, UserEvent};
use crate::features::notices::EventNotice;
use crate::inputs::TapId;
use crate::live::{self, Command, Event, GoFrom, StopFrom};
use crate::recording::{self, Recorded, SourceVideo, VideoChoice};
use crate::router;
use crate::screens::Consumer as ScreenConsumer;
use crate::stats::{LiveClock, LiveSample, RecordPlan};
use crate::ui::{Category, Prefs, Stream};

/// A Streaming row the settings open lit (FR-013, FR-033): its `Prefs.streaming-flag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingRow {
    Port = 0,
    PublicAddress = 1,
}

/// The Stream panel's footer buttons (FR-004), also in the dock's popover (FR-002).
#[derive(Debug, Clone)]
pub enum StreamUi {
    GoLive(GoFrom),
    Stop(StopFrom),
    /// The footer's **Apply** (FR-006).
    Apply,
    /// The footer's **View in preview** / **Back to preview** (FR-004).
    View,
    /// A device picked in the Source category's Devices tab (FR-007).
    Device(usize),
    /// A change in the Audio category (FR-009).
    Audio(super::stream_rows::AudioUi),
    /// A choice in the Quality category (FR-010).
    Quality(super::stream_rows::QualityUi),
    /// A change in the Access category (FR-012).
    Access(super::access::AccessUi),
}

/// The live `Recorder` that runs, with the number its events carry: events of a recorder already
/// gone are left out.
struct Running {
    serial: u64,
    recorder: Recorder,
    /// Its encoder's element, left out of the table when it fails.
    encoder: &'static str,
    /// With `--stats`: the `[live]` line's plan, and its clock from the live's start.
    stats: Option<(RecordPlan, Option<LiveClock>)>,
}

/// The live's state in the app.
#[derive(Default)]
pub struct Lives {
    pub machine: live::Live,
    /// The server and the number its events carry, from the bind to `StopServer`.
    server: Option<(u64, Server)>,
    running: Option<Running>,
    /// The video the source-attach hook chose at Go live, for the pipeline.
    video: Option<SourceVideo>,
    /// The output below the source's, when the Quality asks for one (FR-010).
    pub(super) lower: Option<live::Lower>,
    /// The password the server has: the applied one, whatever the settings hold when the pipeline
    /// is built.
    password: String,
    /// The pending changes the panel shows.
    shown_pending: live::Pending,
    /// **View in preview** showed the live when an Apply began: it shows the new source.
    viewed: bool,
    /// The device the live holds in the source hub.
    pub(super) device: Option<LiveDevice>,
    /// The screen, window or portal cast the live holds (T046).
    pub(super) screen: Option<HeldScreen>,
    /// The window picked for the live in this run, never saved (FR-007, recording FR-014); set
    /// by the Source category's Windows tab.
    pub(super) window: Option<u64>,
    /// The Audio list while that window is picked (FR-009, recording FR-018a): its app alone at
    /// first; never saved.
    pub(super) window_audio: Option<crate::record_panel::WindowAudio>,
    /// Where the last Go live was asked: a start that waits for its source comes back with it.
    pub(super) from: GoFrom,
    /// The live's taps of the Audio list's sources (inputs, System, apps), with their index in
    /// the mix.
    inputs: Vec<(usize, TapId)>,
    /// The sources the running pipeline mixes, in mix order: a volume reaches its source through
    /// it (FR-009); a source added since waits for Apply.
    pub(super) mixed: Vec<live::Mixed>,
    /// The port of the last start, for "Port <n> unavailable." (FR-033).
    port: u16,
    /// Servers and router openings closing on their own threads: the live has ended when none is
    /// left.
    stopping: usize,
    /// The live's router openings, from Go live to its end (FR-016).
    router: Option<router::Keeper>,
    /// The thread that last talked to the router (an earlier run's openings, or the live before):
    /// the next live's openings wait for it.
    router_before: Option<std::thread::JoinHandle<()>>,
    serial: u64,
    /// `platform::uptime` and the server's chunks at the last event, to notice a sleep (research
    /// R16 "Sleep").
    seen: (Duration, u64),
    /// Set by `Command::Quit`: the live allows the quit.
    pub quit: bool,
    /// Set by `Command::OpenPanel`: the main loop shows the window when it next waits.
    pub show_window: bool,
}

impl Lives {
    /// The live `Recorder` that runs; none while an Apply changes it.
    pub(super) fn recorder(&self) -> Option<&Recorder> {
        self.running.as_ref().map(|running| &running.recorder)
    }
}

impl App {
    /// The settings on Streaming with `row` lit until the pointer passes over it or the panel
    /// closes (FR-013, FR-033); the panel takes the place of the Stream panel.
    pub(super) fn open_streaming_settings(&mut self, row: StreamingRow) {
        let prefs = Prefs::get(&self.ui.app);
        prefs.set_settings_category(Category::Streaming);
        prefs.set_streaming_flag(row as i32);
        self.ui.app.set_settings_open(true);
        self.request_redraw();
    }

    pub(super) fn stream_ui(&mut self, ui: StreamUi) {
        match ui {
            StreamUi::GoLive(from) => self.go_live(from),
            StreamUi::Stop(from) => self.live_event(Event::Stop(from)),
            StreamUi::Apply => self.apply_live(),
            StreamUi::View => self.toggle_view(crate::screens::Consumer::Live),
            StreamUi::Device(index) => self.pick_stream_device(index),
            StreamUi::Audio(ui) => self.stream_audio_ui(ui),
            StreamUi::Quality(ui) => self.stream_quality_ui(ui),
            StreamUi::Access(ui) => self.access_ui(ui),
        }
        self.show_pending();
    }

    /// **Go live**, the Live key or a notice's **Try again** (FR-019, FR-033): the source is
    /// chosen now, with the saved choices; a start or a live under way takes the event as is (the
    /// key cancels or stops it). A source that opens for the live (a device, a screen, a window,
    /// a cast) comes back here once it gives frames; meanwhile the Live key cancels and the
    /// other buttons are ignored.
    pub(super) fn go_live(&mut self, from: GoFrom) {
        if self.lives.machine.is_idle() && self.live_source_waiting() {
            if from == GoFrom::Hotkey {
                self.cancel_live_wait();
            }
            return;
        }
        let source = if self.lives.machine.is_idle() {
            self.lives.from = from;
            self.lives.video = match self.live_source() {
                Prepared::Ready(video) => Some(video),
                Prepared::Waiting => {
                    self.show_live();
                    return;
                }
                Prepared::None => None,
            };
            self.lives.video.is_some()
        } else {
            true
        };
        self.live_event(Event::GoLive { from, source });
    }

    /// **Apply** (FR-006): the live restarts with the saved choices, its server, its router openings
    /// and its time kept. Nothing pending: nothing happens; the chosen source not available: a
    /// notice, the live goes on.
    pub(super) fn apply_live(&mut self) {
        let changed = self.live_pending().contains(&true);
        let source = self.live_source_available();
        log::info!("live: apply (changed {changed}, source available {source})");
        self.live_event(Event::Apply { changed, source });
    }

    /// The categories whose saved choices wait for Apply; none without a live.
    pub(super) fn live_pending(&self) -> live::Pending {
        self.lives.machine.pending(&self.live_choices())
    }

    /// The panel's orange dots and the footer's **Apply** (FR-006), set when they changed. Called
    /// after each choice, and each second during a live for what changes by itself (the preview's
    /// input joining the Audio list, a portal pick's new token).
    pub(super) fn show_pending(&mut self) {
        let pending = if self.lives.machine.is_live() {
            self.live_pending()
        } else {
            live::Pending::default()
        };
        if self.lives.shown_pending == pending {
            return;
        }
        self.lives.shown_pending = pending;
        let stream = Stream::get(&self.ui.app);
        stream.set_pending(slint::ModelRc::new(slint::VecModel::from(pending.to_vec())));
        stream.set_can_apply(pending.contains(&true));
        self.request_redraw();
    }

    /// The choices a live would run with now.
    fn live_choices(&self) -> live::Choices {
        let live = self.live_settings();
        let portal = live.source == settings::RecordSource::Screen && platform::screencast::ScreenCast::available();
        let facts = &self.router.facts().preview;
        let preview = facts
            .device()
            .or_else(|| facts.resting_device())
            .map(|device| device.id.as_str());
        let native = self
            .held(ScreenConsumer::Live)
            .map(|held| held.native())
            .or_else(|| self.live_device_native())
            .unwrap_or(live::Native { height: 0, fps: 0 });
        live::Choices {
            streamed: live::Streamed::chosen(&live, self.lives.window, preview, portal),
            native,
            live,
        }
    }

    /// Whether the chosen source can be opened for an Apply: not a closed window, nor a device or
    /// a screen that is unplugged (its last frame went with the old pipeline).
    fn live_source_available(&self) -> bool {
        let settings = self.store.get();
        if self.lives.window.is_none()
            && settings.live.source == settings::RecordSource::Screen
            && self.live_screen_missing()
            && self.lives.machine.streams_screen(&settings.live.screen)
        {
            return false;
        }
        match self.live_choice(&platform::capture::screens()) {
            None => false,
            Some(VideoChoice::Device) => self.live_device().is_some_and(|(device, _, _)| {
                let held = self.lives.device.as_ref();
                !held.is_some_and(|held| held.missing && held.id == device.id)
            }),
            Some(VideoChoice::Portal) => {
                !settings.live.portal_token.is_empty() || self.panel_cast_open(crate::panel_common::Panel::Stream)
            }
            Some(VideoChoice::Screen(_) | VideoChoice::Window(_)) => true,
        }
    }

    /// `SwapSources` (Apply): the sources not used any more released and the chosen one opened;
    /// None while it opens, [`Self::live_source_ready`] comes back here.
    fn swap_sources(&mut self) -> Option<Event> {
        match self.live_source() {
            Prepared::Ready(video) => {
                self.lives.video = Some(video);
                // The view follows: the new source, or the session opened again.
                if std::mem::take(&mut self.lives.viewed) && self.viewing().is_none() {
                    self.start_view(ScreenConsumer::Live);
                } else {
                    self.view_changed(ScreenConsumer::Live);
                }
                Some(Event::SourcesReady)
            }
            Prepared::Waiting => None,
            Prepared::None => Some(Event::SourceError("the chosen source is gone".into())),
        }
    }

    /// The source that opened for the live gives frames: Go live goes on, or the Apply.
    pub(super) fn live_source_ready(&mut self) {
        if !self.lives.machine.is_live() {
            self.go_live(self.lives.from);
            return;
        }
        if let Some(event) = self.swap_sources() {
            self.live_event(event);
        }
    }

    /// The source-attach hook's video: the chosen source's size, rate, format and range, held for
    /// the live (another kind held before released); `Waiting` while it opens. The window picked
    /// in this run comes first, else the saved kind (`recording::video_choice`, FR-007).
    fn live_source(&mut self) -> Prepared {
        let screens = platform::capture::screens();
        match self.live_choice(&screens) {
            None => {
                log::info!("live: the chosen window is gone");
                self.release_live_device();
                self.release_live_screen();
                Prepared::None
            }
            Some(VideoChoice::Device) => {
                self.release_live_screen();
                self.prepare_live_device()
            }
            Some(choice) => {
                self.release_live_device();
                self.prepare_live_screen(choice, &screens)
            }
        }
    }

    /// The live's video source as chosen now, among `screens` and the open windows.
    fn live_choice(&self, screens: &[platform::capture::Screen]) -> Option<VideoChoice> {
        let settings = self.store.get();
        let portal =
            settings.live.source == settings::RecordSource::Screen && platform::screencast::ScreenCast::available();
        let windows = match self.lives.window {
            Some(_) => platform::capture::windows(),
            None => Vec::new(),
        };
        recording::video_choice(&settings.live, screens, self.lives.window, &windows, portal)
    }

    /// A screen, window or cast for the live, through the screen hub; once ready, the output
    /// below the session's when the live's Resolution or FPS asks for one (FR-010, research R10,
    /// R12): the session's size and rate are the live's Native.
    fn prepare_live_screen(&mut self, choice: VideoChoice, screens: &[platform::capture::Screen]) -> Prepared {
        let prepared = self.prepare_screen(ScreenConsumer::Live, choice, screens);
        if let Prepared::Ready(video) = &prepared {
            let settings = self.store.get();
            self.lives.lower = live::lower_video(video, settings.live.resolution, settings.live.fps);
            log::info!(
                "live: {} in {}x{}@{}, out {:?}",
                self.live_kind(),
                video.width,
                video.height,
                video.fps,
                self.lives.lower
            );
        }
        prepared
    }

    /// A screen picked in the Source category's Screens tab (FR-007): saved as the live's
    /// source, the picked window forgotten.
    pub(super) fn pick_live_screen(&mut self, path: &str) {
        self.drop_live_window();
        self.store.update(|s| {
            s.live.source = settings::RecordSource::Screen;
            s.live.screen = path.to_owned();
        });
    }

    /// A window picked in the Windows tab: the live's source for this run, never saved; the saved
    /// choice becomes the device, so the next run starts on it (FR-007, as recording FR-014). The
    /// Audio list becomes the window's app alone, unsaved; another window starts again from its
    /// own app (FR-009, recording FR-018a).
    pub(super) fn pick_live_window(&mut self, handle: u64, app_key: &str) {
        let same = self.lives.window == Some(handle);
        self.lives.window = Some(handle);
        self.store.update(|s| s.live.source = settings::RecordSource::Device);
        if !same {
            let name = self.running_app_name(app_key);
            let view = crate::stream_panel::audio_view(&self.store.get(), None);
            self.lives.window_audio = crate::record_panel::window_audio(&view, app_key, name.as_deref());
            self.show_stream_audio();
        }
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and
    /// the saved Audio list shows again (FR-009, recording FR-018a).
    pub(super) fn drop_live_window(&mut self) {
        self.lives.window = None;
        if self.lives.window_audio.take().is_some() {
            self.show_stream_audio();
        }
    }

    /// The live settings with the Audio list in effect: while a window is picked, its own list.
    pub(super) fn live_settings(&self) -> settings::Live {
        crate::stream_panel::live_in_effect(&self.store.get().live, self.lives.window_audio.as_ref())
    }

    /// The `[live]` line's `src` (contracts/stats.md).
    fn live_kind(&self) -> &'static str {
        self.screen_kind(ScreenConsumer::Live).unwrap_or("device")
    }

    /// The pages show "Window minimized" over the last frame, or the live again (FR-007).
    pub(super) fn live_set_minimized(&self, minimized: bool) {
        if let Some((_, server)) = &self.lives.server {
            server.set_minimized(minimized);
        }
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    pub(super) fn live_set_viewer_limit(&self, limit: u32) {
        if let Some((_, server)) = &self.lives.server {
            server.set_viewer_limit(limit);
        }
    }

    /// The live `Recorder` that runs.
    pub(super) fn live_recorder(&self) -> Option<&Recorder> {
        self.lives.recorder()
    }

    /// The source-attach hook: the chosen video source and the Audio list feed the live
    /// `Recorder` just built (`OpenSources`, and again after a restart): the device's or the
    /// screen's tap, and each source of [`live::live_sources`]: an input through the input hub,
    /// shared with the preview and the recording (research R12); System and the apps through
    /// captures of their own, per output as the recording's (process loopback per app on Windows,
    /// CapturaX's own sink on Linux), System leaving out `live.exclude` and the live's app sources.
    fn attach_live_sources(&mut self) {
        self.attach_live_device();
        self.attach_live_screen();
        self.drop_live_inputs();
        let in_effect = self.live_settings();
        let (Some(running), Some(sound)) = (&self.lives.running, &mut self.sound) else {
            return;
        };
        let recorder = &running.recorder;
        for (index, recorded) in live::live_sources(&in_effect).enumerate() {
            let Some(input) = recorder.audio(index) else {
                continue;
            };
            let zero = recorder.zero();
            let tap = match recorded {
                Recorded::System => {
                    let exclude = live::live_exclude(&in_effect);
                    sound.record_apps(CaptureTarget::System { exclude }, input, zero, recorded.parts())
                }
                Recorded::Source(source) => match source.kind {
                    AudioSourceKind::Input => sound.record_input(&source.id, input, zero, &mut self.audio),
                    AudioSourceKind::App => {
                        sound.record_apps(CaptureTarget::App(source.id.clone()), input, zero, recorded.parts())
                    }
                },
            };
            if let Some(tap) = tap {
                self.lives.inputs.push((index, tap));
            }
        }
    }

    /// Drops the live's audio taps; a capture stream no tap reads any more closes.
    fn drop_live_inputs(&mut self) {
        let inputs = std::mem::take(&mut self.lives.inputs);
        if let Some(sound) = &mut self.sound {
            for (_, tap) in inputs {
                sound.drop_record_input(tap, &mut self.audio);
            }
        }
    }

    /// With `--stats`, the `[live]` line every 5 s while live (direct link contracts/stats.md);
    /// when the next one is due.
    pub(super) fn print_live_stats(&mut self, now: Instant) -> Option<Instant> {
        let status = self.lives.machine.status(now);
        let (plan, clock) = self.lives.running.as_mut()?.stats.as_mut()?;
        let Some(status) = status else {
            *clock = None;
            return None;
        };
        let clock = clock.get_or_insert_with(|| LiveClock::new(now));
        if !clock.due(now) {
            return Some(clock.next());
        }
        let mut ratios = vec![None; plan.tracks.len()];
        if let Some(sound) = &self.sound {
            for &(index, tap) in &self.lives.inputs {
                if let Some(ratio) = ratios.get_mut(index) {
                    *ratio = sound.tap_ratio(tap);
                }
            }
        }
        let tapdrop = self.live_tap_dropped().unwrap_or(0);
        let server = self.lives.server.as_ref()?.1.stats();
        let running = self.lives.running.as_mut()?;
        let sample = LiveSample {
            elapsed: status.elapsed,
            recorder: running.recorder.stats(),
            tapdrop,
            ratios,
            server,
        };
        let (plan, clock) = running.stats.as_mut()?;
        let clock = clock.as_mut()?;
        crate::render::print_stats(&clock.line(now, plan, &sample));
        Some(clock.next())
    }

    /// Releases what [`Self::live_source`] and [`Self::attach_live_sources`] hold, at the end
    /// and when a start does not become a live.
    fn release_live_sources(&mut self) {
        self.drop_live_inputs();
        self.release_live_device();
        self.release_live_screen();
    }

    /// Hands an event to the live's state machine and runs its commands; an event a command gives
    /// back (the bind's answer, a pipeline that did not start) is handled after them. Once every
    /// server has stopped while ending, `Ended` follows. Back to idle, nothing stays held: a
    /// start refused before the bind (its port) gives no `Release`, but the source was held at Go
    /// live. A sleep of the PC since the last event goes in first.
    pub(super) fn live_event(&mut self, event: Event) {
        let mut events = std::collections::VecDeque::from([event]);
        let chunks = self
            .lives
            .server
            .as_ref()
            .map_or(0, |(_, server)| server.stats().chunks);
        let seen = (platform::uptime(), chunks);
        let before = std::mem::replace(&mut self.lives.seen, seen);
        let (gap, chunks) = (seen.0.saturating_sub(before.0), seen.1.saturating_sub(before.1));
        if !self.lives.machine.is_idle() && live::slept(gap, chunks) {
            log::info!("live: the PC slept: {} s with {chunks} chunk(s)", gap.as_secs());
            events.push_front(Event::Sleep);
        }
        while let Some(event) = events.pop_front() {
            for command in self.lives.machine.handle(event, Instant::now()) {
                if let Some(next) = self.run_live(command) {
                    events.push_back(next);
                }
            }
            if events.is_empty() && self.live_settled() {
                events.push_back(Event::Ended);
            }
        }
        if self.lives.machine.is_idle() && self.lives.running.is_none() && !self.live_source_waiting() {
            self.release_live_sources();
            self.lives.video = None;
        }
    }

    /// The end is done: ending, and no server or router opening left closing.
    fn live_settled(&self) -> bool {
        matches!(self.lives.machine.state(), live::State::Ending) && self.lives.stopping == 0
    }

    fn run_live(&mut self, command: Command) -> Option<Event> {
        match command {
            Command::Refuse(refusal) => {
                log::info!("live: not started: {refusal:?}");
                self.event_notice(EventNotice::LiveRefused {
                    refusal,
                    port: self.lives.port,
                });
            }
            Command::StartServer => {
                self.router.queue(crate::features::notices::Event::LiveStarted.into());
                return Some(self.start_server());
            }
            Command::OpenSources => {
                if self.lives.running.is_some() {
                    self.attach_live_sources();
                }
            }
            Command::BuildPipeline => return self.build_live_pipeline(),
            Command::OpenRouter => self.open_router(),
            Command::RemoveOpenings => {
                if let Some(keeper) = self.lives.router.take() {
                    self.lives.stopping += 1;
                    self.lives.router_before = Some(keeper.stop());
                }
            }
            Command::RestartServer => self.restart_server(),
            Command::DropPipeline => {
                // The taps push nothing after the end of stream.
                self.drop_live_inputs();
                self.detach_live_device();
                self.detach_live_screen();
                self.drop_pipeline();
            }
            Command::SwapSources => {
                self.lives.viewed = self.viewing() == Some(ScreenConsumer::Live);
                return self.swap_sources();
            }
            Command::StopServer => self.stop_server(),
            Command::Release => self.release_live(),
            Command::ShowStatus => self.show_live(),
            Command::ShowEnded(reason) => {
                self.router
                    .queue(crate::features::notices::Event::LiveEnded(reason).into());
            }
            Command::OpenPanel => {
                self.ui.app.set_stream_open(true);
                self.lives.show_window = true;
            }
            Command::ClosePanel => self.ui.app.set_stream_open(false),
            Command::PlaySound(effect) => {
                if let Some(sound) = &mut self.sound {
                    sound.play(effect, &mut self.audio, &self.store.get());
                }
            }
            Command::Quit => self.lives.quit = true,
        }
        None
    }

    /// `StartServer`: the `[streaming]` port bound (an OS call, constitution IV), then the server
    /// on it with the `[live]` password and viewer limit.
    fn start_server(&mut self) -> Event {
        let settings = self.store.get();
        let port = settings.streaming.port;
        self.lives.port = port;
        let listener = match platform::net::listen(port) {
            Ok(listener) => listener,
            Err(e) => {
                log::warn!("live: port {port} not bound: {e}");
                // Access shows the port closed (FR-013).
                self.gather_access(false);
                return Event::Bound(Err(BindError::from(e)));
            }
        };
        self.lives.serial += 1;
        let serial = self.lives.serial;
        let proxy = self.proxy.clone();
        self.lives.password.clone_from(&settings.live.password);
        let config = Config {
            password: settings.live.password.clone(),
            viewer_limit: settings.live.viewer_limit,
            look: live::look(&settings.preview),
            // The delay measurement aid's `/api/time` (research R18, quickstart SC-004).
            debug_time: std::env::var_os("CAPTURAX_LIVE_DEBUG").is_some_and(|value| value == "1"),
        };
        let server = Server::start(listener, config, move |event| {
            let _ = proxy.send_event(UserEvent::LiveServer { serial, event });
        });
        log::info!("live: serving on port {port}");
        self.lives.server = Some((serial, server));
        // Access gathers at Go live; the lookup waits for the router (`open_router`, FR-013).
        self.access_live_started(Instant::now());
        Event::Bound(Ok(()))
    }

    /// `BuildPipeline`: the live `Recorder` on the server's input, with the live's encoder from
    /// the shared table.
    fn build_live_pipeline(&mut self) -> Option<Event> {
        let (Some(video), Some((_, server))) = (self.lives.video, &self.lives.server) else {
            return Some(Event::SourceError("no source".into()));
        };
        let Some(encoder) = self.recordings.encoders.live() else {
            log::warn!("live: no H.264 encoder");
            return Some(Event::EncoderFailed);
        };
        let mut applied = self.live_choices();
        // What really runs: the server's password and the held cast's pick.
        applied.live.password.clone_from(&self.lives.password);
        if let Some(token) = self.held(ScreenConsumer::Live).and_then(|held| held.portal_token()) {
            applied.streamed = live::Streamed::Portal(token.to_owned());
        }
        let in_effect = applied.live.clone();
        self.lives.machine.set_applied(applied);
        self.lives.mixed = live::mixed(&in_effect);
        let plan = live::plan(
            &video,
            self.lives.lower,
            encoder,
            in_effect.bitrate,
            live::live_tracks(&in_effect),
            server.input(),
        );
        log::info!(
            "live: plan {}x{}@{} from {}x{}, {} kb/s, {} audio source(s), {}",
            plan.width,
            plan.height,
            plan.fps,
            video.width,
            video.height,
            plan.bitrate_kbps,
            plan.sources.len(),
            encoder.element
        );
        self.lives.serial += 1;
        let serial = self.lives.serial;
        let proxy = self.proxy.clone();
        let stats = self
            .options
            .stats
            .then(|| (RecordPlan::new(self.live_kind(), &plan), None));
        match Recorder::start(plan, move |event| {
            let _ = proxy.send_event(UserEvent::LiveRecorder { serial, event });
        }) {
            Ok(recorder) => {
                self.lives.running = Some(Running {
                    serial,
                    recorder,
                    encoder: encoder.element,
                    stats,
                });
                None
            }
            Err(e) => {
                log::warn!("live: pipeline not started: {e}");
                Some(self.live_failure(encoder.element, e))
            }
        }
    }

    /// A pipeline error as the machine's event; a failed encoder leaves the table for this run
    /// (shared with the recording, recording research R4).
    fn live_failure(&mut self, element: &'static str, error: RecordError) -> Event {
        match error {
            RecordError::EncoderFailed => {
                log::warn!("live: {element} left out for this run");
                self.recordings.encoders.mark_failed(element);
                // The Record panel's Codec shows the format's next encoder.
                self.show_record_quality();
                Event::EncoderFailed
            }
            other => Event::SourceError(other.to_string()),
        }
    }

    /// `RestartServer` (Apply, FR-006): the pages get `restarting` and wait for the new run, with
    /// the saved password (a changed one is asked for again) and the preview's look.
    fn restart_server(&mut self) {
        let settings = self.store.get();
        if let Some((_, server)) = &self.lives.server {
            server.restart(settings.live.password.clone(), live::look(&settings.preview));
            self.lives.password.clone_from(&settings.live.password);
        }
    }

    /// The live `Recorder` gets its end of stream and is dropped without waiting (research R16).
    fn drop_pipeline(&mut self) {
        if let Some(running) = self.lives.running.take() {
            running.recorder.stop();
        }
    }

    /// `StopServer` (FR-020): `ended` to the pages and every connection closed, on a thread of its
    /// own (up to 1 s); `Ended` follows once it is done.
    fn stop_server(&mut self) {
        let Some((_, server)) = self.lives.server.take() else {
            return;
        };
        self.lives.stopping += 1;
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("live-stop".into()).spawn(move || {
            server.stop();
            let _ = proxy.send_event(UserEvent::LiveStopped);
        });
        if let Err(e) = spawned {
            // The thread's closure, and the server with it, was dropped: stopped here.
            log::warn!("live: no thread to stop the server ({e}); stopped in place");
            self.lives.stopping -= 1;
        }
    }

    /// `OpenRouter` (FR-016): the port and the IPv6 inbound opened on the router, when the settings
    /// let the app use UPnP; nothing waits for it (FR-019) but Access, which looks the address up
    /// only when no router gives it.
    fn open_router(&mut self) {
        self.start_keeper();
        self.access_live_router(self.lives.router.is_some());
    }

    fn start_keeper(&mut self) {
        if !self.store.get().streaming.upnp {
            return;
        }
        let Some(ipv4) = platform::net::local_ipv4() else {
            log::info!("live: no local IPv4: no router to open");
            return;
        };
        let pc = router::Pc {
            port: self.lives.port,
            ipv4,
            ipv6: platform::net::global_ipv6(),
        };
        let proxy = self.proxy.clone();
        self.lives.router = router::Keeper::start(pc, self.lives.router_before.take(), move |event| {
            let _ = proxy.send_event(UserEvent::Router(event));
        });
    }

    /// At the app's start: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016), even with UPnP now off in the settings: the app made them.
    pub fn clean_router(&mut self) {
        let proxy = self.proxy.clone();
        let left = self.store.get().live.openings;
        self.lives.router_before = router::clean(left, platform::net::local_ipv4(), move |event| {
            let _ = proxy.send_event(UserEvent::Router(event));
        });
    }

    /// An opening made or closed: the settings' list is saved at once, for the cleanup after a
    /// crash. What the router says goes to Access, while the live runs.
    pub(super) fn router_event(&mut self, event: router::Event) {
        match event {
            router::Event::Ended => {
                log::info!("live: router openings closed");
                self.live_part_stopped();
            }
            router::Event::Found(state) => {
                if self.lives.router.is_some() {
                    self.access_router_state(state);
                }
            }
            router::Event::Opened(_) | router::Event::Closed(_) => {
                self.store.update(|s| router::record(&mut s.live.openings, &event));
                self.store.flush();
            }
        }
    }

    /// The server or the router openings finished closing; the live ends with the last.
    fn live_part_stopped(&mut self) {
        self.lives.stopping = self.lives.stopping.saturating_sub(1);
        if self.live_settled() {
            self.live_event(Event::Ended);
        }
    }

    /// A server finished stopping.
    pub(super) fn live_stopped(&mut self) {
        log::info!("live: server stopped");
        self.live_part_stopped();
        if self.lives.server.is_none() {
            self.access_live_ended();
        }
    }

    /// `Release`: the live `Recorder` gets its end of stream and is dropped, the sources released.
    fn release_live(&mut self) {
        self.release_live_sources();
        self.drop_pipeline();
        self.lives.video = None;
    }

    /// The server's event of server `serial`.
    pub(super) fn live_server_event(&mut self, serial: u64, event: ServerEvent) {
        if self.lives.server.as_ref().is_none_or(|(s, _)| *s != serial) {
            log::debug!("live: {event:?} of an old server left out");
            return;
        }
        match event {
            ServerEvent::Serving => {
                log::info!("live: first key chunk served");
                self.live_event(Event::Serving);
            }
            ServerEvent::Viewers(viewers) => {
                log::info!("live: {viewers} viewer(s)");
                self.live_event(Event::Viewers(viewers));
            }
        }
    }

    /// The live's server holds the port.
    pub(super) fn live_server_bound(&self) -> bool {
        self.lives.server.is_some()
    }

    /// The live recorder's event `event` of recorder `serial`.
    pub(super) fn live_recorder_event(&mut self, serial: u64, event: RecordEvent) {
        let Some(running) = self.lives.running.as_ref().filter(|r| r.serial == serial) else {
            log::debug!("live: {event:?} of an old pipeline left out");
            return;
        };
        match event {
            RecordEvent::Failed(error) => {
                log::warn!("live: pipeline failed: {error}");
                let element = running.encoder;
                let event = self.live_failure(element, error);
                self.live_event(event);
            }
            RecordEvent::Started => log::info!("live: first bytes muxed"),
            RecordEvent::Size(_) | RecordEvent::Finished => {}
        }
    }

    /// The footer, the dock and the live bubble (FR-001, FR-004, FR-038): live, starting, the
    /// elapsed time and the viewers; the tray and the taskbar (FR-037).
    pub(super) fn show_live(&mut self) {
        let stream = Stream::get(&self.ui.app);
        let machine = &self.lives.machine;
        stream.set_live(machine.is_live());
        let starting = machine.is_starting() || (machine.is_idle() && self.live_source_waiting());
        stream.set_starting(starting);
        // The port is the live's until its server has closed (FR-030).
        Prefs::get(&self.ui.app).set_streaming_port_locked(starting || !machine.is_idle());
        let status = machine.status(Instant::now());
        if let Some(status) = status {
            stream.set_elapsed(crate::recording::elapsed_text(status.elapsed).into());
            stream.set_viewers(i32::try_from(status.viewers).unwrap_or(i32::MAX));
        }
        // The bubble shows only during a live (FR-038).
        let bubble = status
            .map(|status| live::bubble_text(self.store.get().overlay.live, status))
            .unwrap_or_default();
        self.ui.app.set_info_live(bubble.into());
        let viewers = status.map(|status| status.viewers.to_string()).unwrap_or_default();
        self.ui.app.set_info_live_viewers(viewers.into());
        self.show_activity();
        // **View in preview** shows during a live (FR-004).
        self.show_view();
        self.show_pending();
        self.request_redraw();
    }

    /// When the main loop must wake for the live: the device's wait, a start's limit or a quit's.
    pub(super) fn live_wake(&self) -> Option<Instant> {
        let machine = &self.lives.machine;
        [self.live_device_wait_until(), machine.start_by(), machine.quit_by()]
            .into_iter()
            .flatten()
            .min()
    }

    /// The device's wait ran out (Go live refused), or a start's or a quit's limit reached (a
    /// `Tick` hands it to the machine).
    pub(super) fn tick_live(&mut self, now: Instant) {
        if self.live_device_wait_until().is_some_and(|at| now >= at) {
            log::warn!("live: the device did not play in time");
            self.live_source_not_playing();
        }
        let machine = &self.lives.machine;
        let due = [machine.start_by(), machine.quit_by()].into_iter().flatten().min();
        if due.is_some_and(|at| now >= at) {
            self.live_event(Event::Tick);
        }
    }

    /// At quit: whatever still runs is stopped in place (the server within 1 s, the router openings
    /// within 2 s).
    pub(super) fn drop_lives(&mut self) {
        if !self.lives.machine.is_idle() {
            log::warn!("live: quit before the live had ended");
        }
        self.release_live();
        self.lives.server = None;
        if let Some(keeper) = self.lives.router.take() {
            keeper.quit();
        }
    }
}
