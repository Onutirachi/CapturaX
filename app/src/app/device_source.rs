//! The device source (recording T026): the source-attach hook for a capture device. The device is
//! held in the source hub as `Consumer::Recording` from Start until the recording stops, so the
//! preview may hide, switch device or join it meanwhile (data-model.md "Source hub"). A tap of
//! depth 2 feeds the recorder's video feeder with the capture times (research R1, R8), and each
//! input of the Audio list is recorded through the input hub (T025).
//!
//! Start needs the session's format and range in use: a device the hub has playing gives them at
//! once; any other is opened for the recording and Start waits for its `Playing` and range, at
//! most [`START_WAIT`]. A recorded session that reports an error is the source missing (FR-013a):
//! the feeder repeats the last frame, the hub reopens the session with its tap when the device is
//! listed again, and its first frame is the source back.

use std::sync::Arc;
use std::time::{Duration, Instant};

use capture::{Device, Mode, RangeChoice, SessionEvent};
use record::pipeline::InputMemory;

use super::App;
use crate::inputs::TapId;
use crate::recording::{Event, Refusal, SourceVideo};
use crate::sources::{Consumer, OnBuffer};

/// How long Start waits for a device opened for the recording to play.
const START_WAIT: Duration = Duration::from_secs(5);
/// The recording tap's queue: a frame waiting while the next comes; older ones are dropped
/// (research R1).
const TAP_DEPTH: u32 = 2;

/// The device the recording holds in the source hub.
pub struct HeldDevice {
    pub id: String,
    /// Start waits for the session to play until then.
    waiting: Option<Instant>,
    /// The recording taps of the Audio list's inputs, with their source number in the plan.
    inputs: Vec<(usize, TapId)>,
    /// The session reported an error while recording; its next first frame is the source back.
    missing: bool,
}

/// What the device source has for Start.
pub(super) enum Prepared {
    Ready(SourceVideo),
    /// The session opens: Start comes again when it plays.
    Waiting,
    /// Nothing to record.
    None,
}

impl App {
    /// The device to record, with the mode and range it opens in when the hub has no session for
    /// it: the preview's device (`recording.device` empty) or the chosen one, when listed. The
    /// preview's device records in the preview's mode and range (FR-024): the open ones, or while
    /// it is closed the stored ones it would open in; another device in the preview's default
    /// mode (spec #3 FR-008) until US4's T057.
    fn record_device(&self) -> Option<(Device, Mode, RangeChoice)> {
        let settings = self.store.get();
        if settings.recording.source != settings::RecordSource::Device {
            return None;
        }
        let previews = self.preview.device().or_else(|| self.preview.resting_device());
        let device = if settings.recording.device.is_empty() {
            previews.cloned()?
        } else {
            capture::device::find(&settings.recording.device, self.preview.devices())?.clone()
        };
        if let (Some(previewed), Some(source)) = (&self.previewed, &self.source)
            && previewed.device == device.id
        {
            let range = self.preview.range(&settings).0;
            return Some((device, source.mode.clone(), range));
        }
        let preview_s = previews.is_some_and(|p| p.id == device.id);
        let stored = settings.device(&device.id).filter(|_| preview_s);
        let mode = crate::preview::mode_to_open(&device, stored.map(|c| c.mode.as_str()))?;
        let range = stored.map_or(RangeChoice::Auto, |c| crate::preview::range_choice(c.color_range));
        Some((device, mode, range))
    }

    /// The source-attach hook's video for Start: the device is held for the recording (a
    /// previous one released) and its size, rate, format and range in use are read from the hub.
    pub(super) fn prepare_device(&mut self) -> Prepared {
        let Some((device, mode, range)) = self.record_device() else {
            self.release_device();
            return Prepared::None;
        };
        if self.recordings.device.as_ref().is_some_and(|held| held.id != device.id) {
            self.release_device();
        }
        if !self.sources.holds(&device.id, Consumer::Recording) {
            self.sources.acquire(&device, &mode, range, Consumer::Recording);
        }
        self.preview.set_recorded(Some(device.id.clone()));
        self.show_locks();
        let held = self.recordings.device.get_or_insert_with(|| HeldDevice {
            id: device.id.clone(),
            waiting: None,
            inputs: Vec::new(),
            missing: false,
        });
        held.waiting = None;
        match self.sources.playing(&device.id) {
            Some((mode, (format, _), range)) => Prepared::Ready(SourceVideo {
                width: mode.width,
                height: mode.height,
                fps: mode.fps_f64().round().max(1.0) as u32,
                format,
                range,
                memory: InputMemory::System,
            }),
            None => {
                log::info!("recording: waiting for {} to play", device.id);
                held.waiting = Some(Instant::now() + START_WAIT);
                Prepared::Waiting
            }
        }
    }

    /// Whether Start waits for the recorded device to play.
    pub(super) fn device_waiting(&self) -> bool {
        self.recordings
            .device
            .as_ref()
            .is_some_and(|held| held.waiting.is_some())
    }

    /// When the wait for the device to play gives up.
    pub(super) fn device_wait_until(&self) -> Option<Instant> {
        self.recordings.device.as_ref().and_then(|held| held.waiting)
    }

    /// The wait for the device ran out: Start is refused.
    pub(super) fn tick_device(&mut self, now: Instant) {
        if self.device_wait_until().is_some_and(|at| now >= at) {
            log::warn!("recording: the device did not play within {START_WAIT:?}");
            self.device_not_playing();
        }
    }

    fn device_not_playing(&mut self) {
        self.release_device();
        self.recording_event(Event::Start(Err(Refusal::NoSource)));
    }

    /// Feeds the recorder just built: the device's tap into the video feeder, each input of the
    /// plan's tracks into its audio input.
    pub(super) fn attach_device(&mut self) {
        let (Some(running), Some(held)) = (&self.recordings.running, &mut self.recordings.device) else {
            return;
        };
        let recorder = &running.recorder;
        let video = recorder.video();
        let on_buffer: OnBuffer = Arc::new(move |buffer, captured| video.push(buffer, captured));
        if !self.sources.tap(&held.id, Consumer::Recording, TAP_DEPTH, on_buffer) {
            log::warn!("recording: {} not held; no video", held.id);
        }
        let settings = self.store.get();
        let Some(sound) = &mut self.sound else {
            return;
        };
        for (index, source) in crate::recording::recorded_sources(&settings.recording).enumerate() {
            let Some(input) = recorder.audio(index) else {
                continue;
            };
            if let Some(tap) = sound.record_input(&source.id, input, recorder.zero()) {
                held.inputs.push((index, tap));
            }
        }
    }

    /// The `[record]` line's tap drops of the held device and each of the plan's `sources`
    /// follower ratio, in track order (None for a source with no tap).
    pub(super) fn device_record_sample(&self, sources: usize) -> (u64, Vec<Option<f64>>) {
        let mut ratios = vec![None; sources];
        let Some(held) = &self.recordings.device else {
            return (0, ratios);
        };
        if let Some(sound) = &self.sound {
            for &(index, tap) in &held.inputs {
                if let Some(ratio) = ratios.get_mut(index) {
                    *ratio = sound.tap_ratio(tap);
                }
            }
        }
        (self.sources.tap_dropped(&held.id, Consumer::Recording), ratios)
    }

    /// Drops the taps and releases the device: before the end of stream (the taps push nothing
    /// after it), and when a start does not record.
    pub(super) fn release_device(&mut self) {
        let Some(held) = self.recordings.device.take() else {
            return;
        };
        if let Some(sound) = &mut self.sound {
            for (_, tap) in held.inputs {
                sound.drop_record_input(tap);
            }
        }
        self.sources.release(&held.id, Consumer::Recording);
        log::info!("recording: {} released", held.id);
        self.preview.set_recorded(None);
        self.show_locks();
    }

    /// An event of session `number` of `device`, for the device the recording holds: the wait of
    /// Start ends when it plays, the range in use goes to the recorder, an error is the source
    /// missing, the next first frame the source back (FR-013a).
    pub(super) fn recorded_session_event(&mut self, device: &str, event: &SessionEvent) {
        let Some(held) = self.recordings.device.as_mut().filter(|held| held.id == device) else {
            return;
        };
        if held.waiting.is_some() {
            match event {
                SessionEvent::Playing { .. } | SessionEvent::Range(_) => {
                    if self.sources.playing(device).is_some() {
                        held.waiting = None;
                        self.start_recording();
                    }
                }
                SessionEvent::Error(error) => {
                    log::warn!("recording: {device} did not open: {error:?}");
                    self.device_not_playing();
                }
                SessionEvent::FirstFrame => {}
            }
            return;
        }
        // The range in use, inferred when Auto, comes after `Playing` and changes (FR-027).
        if let (SessionEvent::Range(range), Some(running)) = (event, &self.recordings.running) {
            log::info!("recording: {device} range in use {range:?}");
            running.recorder.set_input_range(*range);
        }
        if !self.recordings.machine.is_recording() {
            return;
        }
        match event {
            SessionEvent::Error(error) if !held.missing => {
                log::warn!("recording: {device} missing: {error:?}");
                held.missing = true;
                self.recording_event(Event::SourceMissing);
            }
            SessionEvent::FirstFrame if held.missing => {
                log::info!("recording: {device} back");
                held.missing = false;
                self.recording_event(Event::SourceBack);
            }
            _ => {}
        }
    }

    /// The video area's line under "Preview hidden" while the recording holds a device (spec #6
    /// FR-008): "Recording continues".
    pub(super) fn recording_continues(&self) -> bool {
        self.recordings.device.is_some() && self.recordings.machine.is_recording()
    }
}
