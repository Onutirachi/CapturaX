//! The recorder's wiring (recording T020): the Record panel's Start and Stop go into the
//! recording's state machine (app/src/recording.rs) and its commands run here: the `Recorder`
//! built from the plan, the footer's status, the copy into a plain MP4, the notices and the quit
//! that waits for the file. The sources attach through [`App::attach_sources`] and
//! [`App::recording_source`]: the video from a device (T026, app/src/app/device_source.rs) or a
//! screen, window or portal cast (T040, app/src/app/screen_source.rs), and the Audio list's inputs
//! (T025) whatever the video.

use std::path::Path;
use std::time::{Instant, SystemTime};

use platform::audio::CaptureTarget;
use record::encoders::{self, Codec, Encoder, Vendor};
use record::pipeline::{CopyHandle, RecordError, RecordEvent, Recorder};
use settings::AudioSourceKind;
use slint::Global;

use super::device_source::{HeldDevice, Prepared};
use super::screen_source::HeldScreen;
use super::{App, UserEvent};
use crate::inputs::TapId;
use crate::notices::EventNotice;
use crate::recording::{self, Command, Event, Recorded, Saved, StartFacts, VideoChoice};
use crate::stats::{RecordClock, RecordPlan, RecordSample};
use crate::ui::Record;

/// The Record panel's footer buttons (FR-003) and its choices.
#[derive(Debug, Clone, Copy)]
pub enum RecordUi {
    Start,
    Stop,
    /// **View in preview** / **Back to preview** (FR-015).
    View,
    /// A row of the Devices tab, by its index in the rows last shown (FR-007).
    Device(usize),
}

/// The encoder table's source (research R4): validated once per run on a worker, then less the
/// encoders that failed at Start.
#[derive(Debug, Default)]
pub struct Encoders {
    /// The presenting GPU's vendor, ranked first.
    preferred: Option<Vendor>,
    /// None until the probe started; `Some(None)` while it runs.
    validated: Option<Option<Vec<Encoder>>>,
}

/// While the table is probed, H.264 in software (T059: "H.264 Software while the table is
/// probing").
const PROBING: Encoder = Encoder {
    codec: Codec::H264,
    element: "x264enc",
    vendor: Vendor::Software,
};

impl Encoders {
    /// The table in effect: one per format (research R4).
    pub fn table(&self) -> Vec<Encoder> {
        match &self.validated {
            Some(Some(validated)) => encoders::order(validated, self.preferred),
            _ => vec![PROBING],
        }
    }

    /// The live's encoder: the table's H.264 entry (direct link FR-011), H.264 Software while the
    /// table is probed. None when no H.264 encoder is left.
    pub fn live(&self) -> Option<Encoder> {
        match &self.validated {
            Some(Some(validated)) => encoders::live_encoder(validated, self.preferred),
            _ => Some(PROBING),
        }
    }

    /// An encoder that failed at a start is left out for this run, for the recording and the live.
    pub fn mark_failed(&mut self, element: &str) {
        if let Some(Some(validated)) = &mut self.validated {
            encoders::mark_failed(validated, element);
        }
    }
}

/// The recorder that runs, with the number its events carry: events of a recorder already gone
/// are left out.
pub struct Running {
    serial: u64,
    pub recorder: Recorder,
    /// With `--stats`: the `[record]` line's plan, and its clock once the recording runs.
    stats: Option<(RecordPlan, Option<RecordClock>)>,
}

/// The recordings' state in the app.
#[derive(Default)]
pub struct Recordings {
    pub machine: recording::Recording,
    pub encoders: Encoders,
    pub running: Option<Running>,
    /// The device held for the recording, from Start (or its wait) to the end of stream.
    pub device: Option<HeldDevice>,
    /// The screen, window or portal cast held for the recording, from Start (or its wait) to the
    /// end of stream.
    pub screen: Option<HeldScreen>,
    /// The window picked on the Windows tab in this run (its `HWND`); never saved (FR-014).
    pub window: Option<u64>,
    /// The Audio list while that window is chosen (FR-018a): its app alone at first; never saved.
    pub window_audio: Option<crate::record_panel::WindowAudio>,
    /// The recording taps of the Audio list's inputs, with their source number in the plan.
    inputs: Vec<(usize, TapId)>,
    serial: u64,
    /// The copies into plain MP4s under way (FR-028), by number: dropped at quit, which cancels
    /// them and keeps the recorded files.
    copies: Vec<(u64, CopyHandle)>,
    /// **View in preview** shows the recording's source (FR-015, app/src/app/view.rs).
    pub viewing: bool,
    /// Set by `Command::Quit`: the main loop exits when it next waits.
    pub quit: bool,
    /// Set by `Command::OpenPanel`: the main loop shows the window when it next waits.
    pub show_window: bool,
}

impl App {
    /// The settings with the Audio list in effect: while a window is chosen, its own list
    /// (FR-018a).
    pub(super) fn recording_settings(&self) -> settings::Settings {
        let mut settings = self.store.get();
        settings.recording =
            crate::record_panel::audio_in_effect(&settings.recording, self.recordings.window_audio.as_ref());
        settings
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and
    /// the saved Audio list shows again (FR-018a).
    pub(super) fn drop_record_window(&mut self) {
        self.recordings.window = None;
        if self.recordings.window_audio.take().is_some() {
            self.show_record_audio();
        }
    }

    /// Validates the encoders once, with the presenting adapter's vendor (PCI id, 0 unknown).
    pub(super) fn probe_encoders(&mut self, vendor: u32) {
        let encoders = &mut self.recordings.encoders;
        if encoders.validated.is_some() {
            return;
        }
        encoders.preferred = Vendor::from_pci_id(vendor);
        encoders.validated = Some(None);
        let proxy = self.proxy.clone();
        encoders::probe_encoders(encoders.preferred, move |validated| {
            let _ = proxy.send_event(UserEvent::Encoders(validated));
        });
    }

    pub(super) fn encoders_ready(&mut self, validated: Vec<Encoder>) {
        self.recordings.encoders.validated = Some(Some(validated));
        self.show_record_quality();
    }

    pub(super) fn record_ui(&mut self, ui: RecordUi) {
        match ui {
            RecordUi::Start => self.start_recording(),
            RecordUi::Stop => self.recording_event(Event::Stop(recording::StopFrom::Button)),
            RecordUi::View => self.toggle_view(),
            RecordUi::Device(index) => self.pick_record_device(index),
        }
    }

    /// The Record hotkey (FR-035): starts when nothing records, else stops (or cancels a start,
    /// also one waiting for its device).
    pub(super) fn record_key_pressed(&mut self) {
        if self.source_waiting() {
            log::info!("recording: start cancelled while the source opens");
            self.release_sources();
        } else if self.recordings.machine.is_idle() {
            self.start_recording();
        } else {
            self.recording_event(Event::Stop(recording::StopFrom::Hotkey));
        }
    }

    /// **Start**, the hotkey or a notice's **Try again** (FR-035b): the checks and the plan from
    /// what is measured now (data-model.md "Recording"). A source that is opening comes back here
    /// once it plays.
    pub(super) fn start_recording(&mut self) {
        if !self.recordings.machine.is_idle() || self.source_waiting() {
            return;
        }
        let source = match self.recording_source() {
            Prepared::Ready(video) => Some(video),
            Prepared::Waiting => return,
            Prepared::None => None,
        };
        let settings = self.recording_settings();
        let folder = recording::folder(&settings.recording.folder);
        let folder_ready = match std::fs::create_dir_all(&folder) {
            Ok(()) => true,
            Err(e) => {
                log::warn!("recording: cannot create {}: {e}", folder.display());
                false
            }
        };
        let table = self.recordings.encoders.table();
        let time = crate::screenshot::LocalTime::at(SystemTime::now());
        let facts = StartFacts {
            settings: &settings.recording,
            folder: &folder,
            folder_ready,
            free: platform::free_space(&folder),
            source,
            encoders: &table,
            now: record::name::LocalTime {
                year: time.year,
                month: time.month,
                day: time.day,
                hour: time.hour,
                minute: time.minute,
                second: time.second,
            },
        };
        let plan = recording::plan(&facts, Path::exists);
        if let Err(refusal) = &plan {
            log::info!("recording: start refused: {refusal:?}");
        }
        self.recording_event(Event::Start(plan));
    }

    /// The source-attach hook's video: the chosen source's size, rate, format and range, held
    /// for the recording (another kind held before is released); `Waiting` while it opens.
    fn recording_source(&mut self) -> Prepared {
        let settings = self.store.get();
        let portal = settings.recording.source == settings::RecordSource::Screen
            && platform::screencast::ScreenCast::available();
        let screens = platform::capture::screens();
        let windows = match self.recordings.window {
            Some(_) => platform::capture::windows(),
            None => Vec::new(),
        };
        let choice = recording::video_choice(&settings.recording, &screens, self.recordings.window, &windows, portal);
        match choice {
            None => {
                log::info!("recording: the chosen window is gone");
                self.release_sources();
                Prepared::None
            }
            Some(VideoChoice::Device) => {
                self.release_screen();
                self.prepare_device()
            }
            Some(choice) => {
                self.release_device();
                self.prepare_screen(crate::screens::Consumer::Recording, choice, &screens)
            }
        }
    }

    /// Whether Start waits for its video source to open.
    pub(super) fn source_waiting(&self) -> bool {
        self.device_waiting() || self.screen_waiting()
    }

    /// **Start** reads "Starting…" while a start is under way: the source opening, or the
    /// pipeline waiting for its first frame (FR-003). Checked on every loop turn.
    pub(super) fn show_record_starting(&self) {
        let starting = self.source_waiting() || self.recordings.machine.is_starting();
        let record = Record::get(&self.ui.app);
        if record.get_starting() != starting {
            record.set_starting(starting);
            self.request_redraw();
        }
    }

    /// The `[record]` line's `src` (contracts/stats.md).
    fn recording_kind(&self) -> &'static str {
        self.screen_kind(crate::screens::Consumer::Recording)
            .unwrap_or("device")
    }

    /// The source-attach hook's `[record]` numbers: the video tap's drops and each source's
    /// follower ratio, in track order (None for a source with no tap).
    fn recording_sample(&self, sources: usize) -> (u64, Vec<Option<f64>>) {
        let mut ratios = vec![None; sources];
        if let Some(sound) = &self.sound {
            for &(index, tap) in &self.recordings.inputs {
                if let Some(ratio) = ratios.get_mut(index) {
                    *ratio = sound.tap_ratio(tap);
                }
            }
        }
        let dropped = self
            .device_tap_dropped()
            .or_else(|| self.screen_tap_dropped(crate::screens::Consumer::Recording));
        (dropped.unwrap_or(0), ratios)
    }

    /// With `--stats`, the `[record]` line every 5 s while recording or finishing (contracts/
    /// stats.md); when the next one is due.
    pub(super) fn print_record_stats(&mut self, now: Instant) -> Option<Instant> {
        let status = self.recordings.machine.status(now);
        let (plan, clock) = self.recordings.running.as_mut()?.stats.as_mut()?;
        let Some(status) = status else {
            *clock = None;
            return None;
        };
        let clock = clock.get_or_insert_with(|| RecordClock::new(now));
        if !clock.due(now) {
            return Some(clock.next());
        }
        let sources = plan.tracks.len();
        let (tapdrop, ratios) = self.recording_sample(sources);
        let running = self.recordings.running.as_mut()?;
        let sample = RecordSample {
            elapsed: status.elapsed,
            recorder: running.recorder.stats(),
            tapdrop,
            ratios,
        };
        let (plan, clock) = running.stats.as_mut()?;
        let clock = clock.as_mut()?;
        crate::render::print_stats(&clock.line(now, plan, &sample));
        Some(clock.next())
    }

    /// The source-attach hook: the chosen sources feed the recorder just built (`OpenSources`):
    /// the video source, and each of the plan's audio sources into its input: an input through
    /// the hub, System and the apps through captures of their own.
    fn attach_sources(&mut self) {
        self.attach_device();
        self.attach_screen();
        let Some(running) = &self.recordings.running else {
            return;
        };
        let recorder = &running.recorder;
        let settings = self.recording_settings();
        let Some(sound) = &mut self.sound else {
            return;
        };
        for (index, recorded) in recording::recorded_sources(&settings.recording).enumerate() {
            let Some(input) = recorder.audio(index) else {
                continue;
            };
            let zero = recorder.zero();
            let tap = match recorded {
                Recorded::System => {
                    let exclude = recording::system_exclude(&settings.recording);
                    sound.record_apps(CaptureTarget::System { exclude }, input, zero, recorded.parts())
                }
                Recorded::Source(source) => match source.kind {
                    AudioSourceKind::Input => sound.record_input(&source.id, input, zero),
                    AudioSourceKind::App => {
                        sound.record_apps(CaptureTarget::App(source.id.clone()), input, zero, recorded.parts())
                    }
                },
            };
            if let Some(tap) = tap {
                self.recordings.inputs.push((index, tap));
            }
        }
    }

    /// Releases what [`Self::recording_source`] and [`Self::attach_sources`] hold: before the end
    /// of stream, and when a start does not record.
    pub(super) fn release_sources(&mut self) {
        let inputs = std::mem::take(&mut self.recordings.inputs);
        if let Some(sound) = &mut self.sound {
            for (_, tap) in inputs {
                sound.drop_record_input(tap);
            }
        }
        self.release_device();
        self.release_screen();
    }

    /// The recorder's event `event` of recorder `serial`.
    pub(super) fn recorder_event(&mut self, serial: u64, event: RecordEvent) {
        if self.recordings.running.as_ref().is_none_or(|r| r.serial != serial) {
            log::debug!("recording: {event:?} of an old recorder left out");
            return;
        }
        let event = match event {
            RecordEvent::Started => Event::Started,
            RecordEvent::Size(size) => Event::Size(size),
            RecordEvent::Failed(error) => {
                log::warn!("recording: failed: {error}");
                Event::Failed(error)
            }
            RecordEvent::Finished => Event::Finished,
        };
        self.recording_event(event);
    }

    /// A copy into a plain MP4 ended (FR-028).
    pub(super) fn copied(&mut self, serial: u64, saved: Saved, result: Result<(), RecordError>) {
        self.recordings.copies.retain(|(s, _)| *s != serial);
        match result {
            Ok(()) => log::info!("recording: {} copied into a plain MP4", saved.path.display()),
            Err(e) => log::warn!("recording: {} not copied ({e}); kept as recorded", saved.path.display()),
        }
        self.recording_event(Event::Copied(saved));
    }

    /// Tray **Quit**, or the window closed to quit: the file is finished first (at most 5 s) and
    /// the live ended (at most 3 s, direct link FR-020); the app quits once both allow it.
    pub(super) fn quit(&mut self) {
        self.recording_event(Event::Quit);
        self.live_event(crate::live::Event::Quit);
    }

    /// Hands an event to the recording's state machine and runs its commands; an event a command
    /// gives back (the recorder refused to start) is handled after them.
    pub(super) fn recording_event(&mut self, event: Event) {
        let mut events = std::collections::VecDeque::from([event]);
        while let Some(event) = events.pop_front() {
            for command in self.recordings.machine.handle(event, Instant::now()) {
                if let Some(next) = self.run_recording(command) {
                    events.push_back(next);
                }
            }
        }
    }

    fn run_recording(&mut self, command: Command) -> Option<Event> {
        match command {
            Command::Refuse(refusal) => {
                if self.recordings.running.is_none() {
                    self.release_sources();
                }
                self.event_notice(EventNotice::RecordingRefused(refusal));
            }
            Command::BuildPipeline(plan) => {
                self.recordings.serial += 1;
                let serial = self.recordings.serial;
                let proxy = self.proxy.clone();
                let stats = self
                    .options
                    .stats
                    .then(|| (RecordPlan::new(self.recording_kind(), &plan), None));
                match Recorder::start(plan, move |event| {
                    let _ = proxy.send_event(UserEvent::Recorder { serial, event });
                }) {
                    Ok(recorder) => {
                        self.recordings.running = Some(Running {
                            serial,
                            recorder,
                            stats,
                        });
                    }
                    Err(e) => {
                        log::warn!("recording: not started: {e}");
                        return Some(Event::Failed(e));
                    }
                }
            }
            Command::OpenSources => {
                if self.recordings.running.is_some() {
                    self.attach_sources();
                }
            }
            Command::ShowStatus => self.show_recording(),
            Command::SendEos => {
                // The taps push nothing after the end of stream.
                self.release_sources();
                if let Some(running) = &self.recordings.running {
                    running.recorder.stop();
                }
            }
            Command::Discard { path } => {
                self.release_recorder();
                match std::fs::remove_file(&path) {
                    Ok(()) => log::info!("recording: {} removed (not started)", path.display()),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => log::warn!("recording: {} not removed: {e}", path.display()),
                }
            }
            Command::Release => self.release_recorder(),
            Command::StartFailed(error) => self.event_notice(EventNotice::RecordingNotStarted(error)),
            Command::EncoderFailed(element) => {
                log::warn!("recording: {element} left out for this run");
                self.recordings.encoders.mark_failed(element);
                // Codec shows the format's next encoder, or loses the format (FR-025).
                self.show_record_quality();
            }
            Command::Copy { path, saved } => self.copy(&path, saved),
            Command::ShowSaved(saved) => self.event_notice(EventNotice::RecordingSaved(saved)),
            Command::OpenPanel => {
                // The tray's Record when idle (T064): the window with the panel.
                self.ui.app.set_record_open(true);
                self.recordings.show_window = true;
            }
            Command::ClosePanel => self.ui.app.set_record_open(false),
            Command::PlaySound(effect) => {
                if let Some(sound) = &mut self.sound {
                    sound.play(effect, &self.store.get());
                }
            }
            Command::Quit => self.recordings.quit = true,
        }
        None
    }

    /// Drops the recorder (a recorder dropped without its end of stream keeps every fragment
    /// written, F22) and releases the sources.
    fn release_recorder(&mut self) {
        self.release_sources();
        self.recordings.running = None;
    }

    /// FR-028: the copy into a plain MP4, its handle kept until done; the notice follows it, also
    /// when it cannot start.
    fn copy(&mut self, path: &Path, saved: Saved) {
        self.recordings.serial += 1;
        let serial = self.recordings.serial;
        let free = path.parent().and_then(platform::free_space);
        let proxy = self.proxy.clone();
        let done = saved.clone();
        match record::pipeline::copy_to_plain(path, free, move |result| {
            let _ = proxy.send_event(UserEvent::Copied {
                serial,
                saved: done,
                result,
            });
        }) {
            Ok(handle) => self.recordings.copies.push((serial, handle)),
            Err(e) => self.copied(serial, saved, Err(e)),
        }
    }

    /// The footer, the dock and the recording bubble (FR-003, FR-034): recording, its elapsed
    /// time and its size. The bubble's text is empty when not recording, so it slides out.
    pub(super) fn show_recording(&mut self) {
        let record = Record::get(&self.ui.app);
        let recording = self.recordings.machine.is_recording();
        let changed = record.get_recording() != recording;
        record.set_recording(recording);
        let status = self.recordings.machine.status(Instant::now());
        if let Some(status) = status {
            record.set_elapsed(recording::elapsed_text(status.elapsed).into());
            record.set_size(recording::size_text(status.size).into());
        }
        let bubble = status
            .filter(|_| recording)
            .map(|status| recording::bubble_text(self.store.get().overlay.recording, status))
            .unwrap_or_default();
        self.ui.app.set_info_recording(bubble.into());
        if changed {
            // The recording's end returns to the preview (FR-015).
            if !recording {
                self.end_view();
            }
            self.show_view();
            // "Recording continues" under a hidden preview.
            self.show_preview_state();
            // The recorded device's check.
            self.show_record_devices();
            // The tray's icon and Record item (FR-037, FR-038).
            if let Some(tray) = &self.tray {
                tray.set_recording(recording);
            }
            if let Some(window) = &self.window {
                let description = crate::ui::Texts::get(&self.ui.app).get_taskbar_recording();
                platform::taskbar::set_taskbar_recording(window, recording, &description);
            }
        }
        self.request_redraw();
    }

    /// At quit: a recorder still running keeps what it wrote (F22) and the copies under way are
    /// cancelled, the recorded files kept (data-model.md).
    pub(super) fn drop_recordings(&mut self) {
        if self.recordings.running.is_some() {
            log::warn!("recording: quit before the file was finished; it keeps what was written");
        }
        self.release_recorder();
        self.recordings.copies.clear();
    }
}
