//! `App`'s side of the recording (`crate::features::recording`) until the live and the Record
//! panel move (code structure T036, plan step 10): Start's source, prepared with the device and
//! screen holds the recording shares with the live (T026, app/src/app/device_source.rs; T040,
//! app/src/app/screen_source.rs), handed to the recording with the settings in effect; the sources
//! attached to the recorder just built and let go when the recording asks; the Record hotkey; the
//! window picked in this run with its Audio list; what follows a recording outside the Record
//! panel; and the `[record]` line, until the stats printer is shared (T037).

use std::time::Instant;

use slint::Global;

use super::App;
use super::device_source::Prepared;
use crate::features::inputs::TapId;
use crate::features::recording::logic::{self as recording, Event, VideoChoice};
use crate::stats::{RecordClock, RecordSample};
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

/// What `App` keeps of the recording until the Record panel and the live move: the window picked
/// in this run with its Audio list, and the recording's audio taps.
#[derive(Default)]
pub struct Recordings {
    /// The window picked on the Windows tab in this run (its `HWND`); never saved (FR-014).
    pub window: Option<u64>,
    /// The Audio list while that window is chosen (FR-018a): its app alone at first; never saved.
    pub window_audio: Option<crate::panels::audio::WindowAudio>,
    /// The recording taps of the Audio list's inputs, with their source number in the plan.
    inputs: Vec<(usize, TapId)>,
}

impl App {
    /// Where the recording is, as it publishes it.
    pub(super) fn recording(&self) -> &recording::Published {
        &self.router.facts().recording
    }

    /// The settings with the Audio list in effect: while a window is chosen, its own list
    /// (FR-018a).
    pub(super) fn recording_settings(&self) -> settings::Settings {
        let mut settings = self.store.get();
        settings.recording =
            crate::panels::audio::audio_in_effect(&settings.recording, self.recordings.window_audio.as_ref());
        settings
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and
    /// the saved Audio list shows again (FR-018a).
    pub(super) fn drop_record_window(&mut self) {
        self.recordings.window = None;
        self.windows_picked();
        if self.recordings.window_audio.take().is_some() {
            self.show_record_audio();
        }
    }

    pub(super) fn record_ui(&mut self, ui: RecordUi) {
        match ui {
            RecordUi::Start => self.start_recording(),
            RecordUi::Stop => self.recording_event(Event::Stop(recording::StopFrom::Button)),
            RecordUi::View => self.toggle_view(crate::services::screens::Consumer::Recording),
            RecordUi::Device(index) => self.pick_record_device(index),
        }
    }

    /// The Record hotkey (FR-035): starts when nothing records, else stops (or cancels a start,
    /// also one waiting for its device).
    pub(super) fn record_key_pressed(&mut self) {
        if self.source_waiting() {
            log::info!("recording: start cancelled while the source opens");
            self.release_sources();
        } else if self.recording().is_idle() {
            self.start_recording();
        } else {
            self.recording_event(Event::Stop(recording::StopFrom::Hotkey));
        }
    }

    /// **Start**, the hotkey or a notice's **Try again** (FR-035b): the source prepared, then the
    /// recording measures and plans (data-model.md "Recording"). A source that is opening comes
    /// back here once it plays.
    pub(super) fn start_recording(&mut self) {
        if !self.recording().is_idle() || self.source_waiting() {
            return;
        }
        let source = match self.recording_source() {
            Prepared::Ready(video) => Some(video),
            Prepared::Waiting => return,
            Prepared::None => None,
        };
        let settings = Box::new(self.recording_settings().recording);
        self.recording_event(Event::Begin { source, settings });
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
                self.release_screen(crate::services::screens::Consumer::Recording);
                self.prepare_device()
            }
            Some(choice) => {
                self.release_device(crate::services::screens::Consumer::Recording);
                self.prepare_screen(crate::services::screens::Consumer::Recording, choice, &screens)
            }
        }
    }

    /// Whether Start waits for its video source to open.
    pub(super) fn source_waiting(&self) -> bool {
        self.device_waiting(crate::services::screens::Consumer::Recording)
            || self.screen_waiting(crate::services::screens::Consumer::Recording)
    }

    /// **Start** reads "Starting…" while a start is under way: the source opening, or the
    /// pipeline waiting for its first frame (FR-003). Checked on every loop turn.
    pub(super) fn show_record_starting(&self) {
        let starting = self.source_waiting() || self.recording().is_starting();
        let record = Record::get(&self.ui.app);
        if record.get_starting() != starting {
            record.set_starting(starting);
            self.request_redraw();
        }
    }

    /// The source-attach hook's `[record]` numbers: the video tap's drops and each source's
    /// follower ratio, in track order (None for a source with no tap).
    fn recording_sample(&self, sources: usize) -> (u64, Vec<Option<f64>>) {
        let mut ratios = vec![None; sources];
        for &(index, tap) in &self.recordings.inputs {
            if let Some(ratio) = ratios.get_mut(index) {
                *ratio = self.features.tap_ratio(tap);
            }
        }
        let dropped = self
            .device_tap_dropped(crate::services::screens::Consumer::Recording)
            .or_else(|| self.screen_tap_dropped(crate::services::screens::Consumer::Recording));
        (dropped.unwrap_or(0), ratios)
    }

    /// With `--stats`, the `[record]` line every 5 s while recording or finishing (contracts/
    /// stats.md); when the next one is due.
    pub(super) fn print_record_stats(&mut self, now: Instant) -> Option<Instant> {
        let status = self.recording().status(now);
        let running = self.features.recording_io().running()?;
        let (plan, clock) = running.stats.as_mut()?;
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
        let running = self.features.recording_io().running()?;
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

    /// The recording built its recorder (`RecordingBuilt`): the chosen sources feed it: the video
    /// source, and each of the plan's audio sources into its input: an input through the hub,
    /// System and the apps through captures of their own.
    pub(super) fn attach_sources(&mut self) {
        if self.features.recording_ref().recorder().is_none() {
            return;
        }
        self.attach_device(crate::services::screens::Consumer::Recording);
        self.attach_screen(crate::services::screens::Consumer::Recording);
        let settings = self.recording_settings();
        let Some(recorder) = self.features.recording_ref().recorder() else {
            return;
        };
        let zero = recorder.zero();
        let sources: Vec<_> = recording::recorded_sources(&settings.recording)
            .enumerate()
            .filter_map(|(index, recorded)| Some((index, recorded, recorder.audio(index)?)))
            .collect();
        for (index, recorded, input) in sources {
            let exclude = || recording::system_exclude(&settings.recording);
            if let Some(tap) = self.start_tap(recorded, exclude, input, zero) {
                self.recordings.inputs.push((index, tap));
            }
        }
    }

    /// Releases what [`Self::recording_source`] and [`Self::attach_sources`] hold: before the end
    /// of stream, and when a start does not record.
    pub(super) fn release_sources(&mut self) {
        for (_, tap) in std::mem::take(&mut self.recordings.inputs) {
            self.drop_tap(tap);
        }
        self.release_device(crate::services::screens::Consumer::Recording);
        self.release_screen(crate::services::screens::Consumer::Recording);
    }

    /// The recording lets its sources go (`RecordingReleasing`): released, then told, so what
    /// waited for it runs.
    pub(super) fn recording_releasing(&mut self) {
        self.release_sources();
        self.recording_event(Event::Released);
    }

    /// Tray **Quit**, or the window closed to quit: the file is finished first (at most 5 s) and
    /// the live ended (at most 3 s, direct link FR-020); the app quits once both allow it.
    pub(super) fn quit(&mut self) {
        self.recording_event(Event::Quit);
        self.live_event(crate::live::Event::Quit);
    }

    /// Hands an event to the recording at once, where today's code needs its answer before it
    /// goes on.
    pub(super) fn recording_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }

    /// A recording began or ended (`RecordingChanged`): the end returns to the preview (FR-015),
    /// "Recording continues" under a hidden preview, the recorded device's check, the tray.
    pub(super) fn recording_changed(&mut self, recording: bool) {
        if !recording {
            self.end_view(crate::services::screens::Consumer::Recording);
        }
        self.show_view();
        self.show_preview_state();
        self.show_record_devices();
        self.show_activity();
    }
}
