//! The live's device source (direct link T030), the twin of app/src/app/device_source.rs: the
//! source-attach hook for a capture device. The device is held in the source hub as
//! `Consumer::Live` from Go live until the live ends, one session shared with the preview and the
//! recording (FR-008, research R12): the preview's device runs in the preview's mode, and the
//! toolbar's Mode and Color range lock while the live holds it. A tap of depth 2 feeds the live's
//! video feeder; a lower Resolution and FPS is made in the live's pipeline (research R10).
//!
//! Go live needs the session's format and range in use: a device the hub has playing gives them at
//! once; any other is opened for the live in the preview's mode and Go live waits for its
//! `Playing` and range, at most [`START_WAIT`], the footer reading Starting…. A device that
//! reports an error during the live is missing (FR-007): the feeder repeats the last frame, the
//! hub reopens the session with its tap when the device is listed again, and the live goes on.

use std::sync::Arc;
use std::time::{Duration, Instant};

use capture::{Device, Mode, RangeChoice, SessionEvent};
use record::pipeline::InputMemory;

use super::App;
use super::device_source::{Prepared, TAP_DEPTH};
use crate::features::preview::logic as preview;
use crate::live::{self, Event};
use crate::recording::SourceVideo;
use crate::services::screens::Consumer as Who;
use crate::services::sources::{Consumer, OnBuffer};

/// How long Go live waits for a device opened for the live to play.
const START_WAIT: Duration = Duration::from_secs(5);

/// The device the live holds in the source hub.
pub struct LiveDevice {
    pub id: String,
    /// Go live waits for the session to play until then.
    waiting: Option<Instant>,
    /// The session reported an error during the live; its next first frame is the device back.
    pub(super) missing: bool,
    /// The height and rate of the mode it runs in.
    native: live::Native,
}

impl App {
    /// The device to stream, with the mode and range it opens in when the hub has no session for
    /// it: the preview's device (`live.device` empty, FR-007) or the chosen one, when listed. A
    /// session the hub has open is joined as it runs (FR-008); otherwise the preview's device
    /// opens in the mode and range the preview would open it in, another device in the smallest of
    /// its modes that gives the live's Resolution and FPS (FR-010), also while only the live holds
    /// it: an Apply may open it in another mode (FR-006).
    pub(super) fn live_device(&self) -> Option<(Device, Mode, RangeChoice)> {
        let settings = self.store.get();
        let device = if settings.live.device.is_empty() {
            let preview = &self.router.facts().preview;
            preview.device().or_else(|| preview.resting_device()).cloned()?
        } else {
            capture::device::find(&settings.live.device, self.router.facts().preview.devices())?.clone()
        };
        let previews = settings.live.device.is_empty() || self.previews_device() == Some(device.id.as_str());
        if let Some((mode, range)) = self.sources.opened_in(&device.id)
            && (previews || !self.sources.alone(&device.id, Consumer::Live))
        {
            return Some((device, mode, range));
        }
        let stored = settings.device(&device.id);
        let mode = if previews {
            preview::mode_to_open(&device, stored.map(|c| c.mode.as_str()))?
        } else {
            live::open_mode(&device.modes, settings.live.resolution, settings.live.fps)?
        };
        let range = preview::range_choice(stored.map(|c| c.color_range).unwrap_or_default());
        Some((device, mode, range))
    }

    /// The source-attach hook's video for Go live: the device held for the live (a previous one
    /// released), its size, rate, format and range in use read from the hub, and the lower
    /// output when the live's Resolution or FPS asks for one (FR-010).
    pub(super) fn prepare_live_device(&mut self) -> Prepared {
        let Some((device, mode, range)) = self.live_device() else {
            self.release_live_device();
            return Prepared::None;
        };
        if self.lives.device.as_ref().is_some_and(|held| held.id != device.id) {
            self.release_live_device();
        }
        // Held by the live alone in another mode: an Apply changed the Resolution or the FPS.
        if self.sources.alone(&device.id, Consumer::Live)
            && self.sources.opened_in(&device.id).is_some_and(|(open, _)| open != mode)
        {
            log::info!("live: {} opens again in {}", device.id, mode.text());
            self.release_live_device();
        }
        if !self.sources.holds(&device.id, Consumer::Live) {
            self.sources.acquire(&device, &mode, range, Consumer::Live);
        }
        self.router
            .queue(preview::Event::Streamed(Some(device.id.clone())).into());
        let held = self.lives.device.get_or_insert_with(|| LiveDevice {
            id: device.id.clone(),
            waiting: None,
            missing: false,
            native: live::Native { height: 0, fps: 0 },
        });
        held.waiting = None;
        held.missing = false;
        match self.sources.playing(&device.id) {
            Some((running, (format, matrix), range)) => {
                let settings = self.store.get();
                held.native = live::Native {
                    height: running.height,
                    fps: crate::stream_panel::whole_fps(running),
                };
                self.lives.lower = live::lower_output(running, settings.live.resolution, settings.live.fps);
                log::info!("live: {} in {}, out {:?}", device.id, running.text(), self.lives.lower);
                Prepared::Ready(SourceVideo {
                    width: running.width,
                    height: running.height,
                    fps: running.fps_f64().round().max(1.0) as u32,
                    format,
                    range,
                    matrix: Some(matrix),
                    memory: InputMemory::System,
                })
            }
            None => {
                log::info!("live: waiting for {} to play", device.id);
                held.waiting = Some(Instant::now() + START_WAIT);
                Prepared::Waiting
            }
        }
    }

    /// Whether Go live waits for the live's device to play.
    pub(super) fn live_device_waiting(&self) -> bool {
        self.lives.device.as_ref().is_some_and(|held| held.waiting.is_some())
    }

    /// Whether Go live waits for its source: a device to play, a screen, window or cast to give
    /// frames.
    pub(super) fn live_source_waiting(&self) -> bool {
        self.live_device_waiting() || self.live_screen_waiting()
    }

    /// When the wait for the device to play gives up.
    pub(super) fn live_device_wait_until(&self) -> Option<Instant> {
        self.lives.device.as_ref().and_then(|held| held.waiting)
    }

    /// The Live key while the source opens, or the portal's picker closed: the start is
    /// cancelled, without a notice (FR-032). During an Apply only the picker comes here: nothing
    /// is shared any more, the live ends.
    pub(super) fn cancel_live_wait(&mut self) {
        if self.lives.machine.is_live() {
            self.live_event(Event::SharingStopped);
            return;
        }
        log::info!("live: start cancelled while the source opens");
        self.release_live_device();
        self.release_live_screen();
        self.show_live();
    }

    /// What Resolution and FPS start from for the device the live holds (FR-010): the mode it runs
    /// in, or its largest when the live alone holds it and opened it in a lower one.
    pub(super) fn live_device_native(&self) -> Option<live::Native> {
        let held = self.lives.device.as_ref()?;
        let resting = self
            .router
            .facts()
            .preview
            .resting_device()
            .map(|device| device.id.as_str());
        let previews = [self.previews_device(), resting].contains(&Some(held.id.as_str()));
        if previews || !self.sources.alone(&held.id, Consumer::Live) {
            return Some(held.native);
        }
        let largest = capture::device::find(&held.id, self.router.facts().preview.devices())
            .and_then(|device| crate::stream_panel::largest_mode(&device.modes));
        Some(largest.map_or(held.native, |mode| live::Native {
            height: mode.height,
            fps: crate::stream_panel::whole_fps(mode),
        }))
    }

    /// The wait for the source ran out, or it failed to open: Go live is refused with "No source
    /// to stream" (FR-033); an Apply ends the live (FR-006).
    pub(super) fn live_source_not_playing(&mut self) {
        if self.lives.machine.is_live() {
            self.live_event(Event::SourceError("the chosen source did not open".into()));
            return;
        }
        self.release_live_device();
        self.release_live_screen();
        self.live_event(Event::GoLive {
            from: self.lives.from,
            source: false,
        });
        self.show_live();
    }

    /// Feeds the live `Recorder` just built: the device's tap into the video feeder.
    pub(super) fn attach_live_device(&mut self) {
        let (Some(recorder), Some(held)) = (self.live_recorder(), &self.lives.device) else {
            return;
        };
        let video = recorder.video();
        let on_buffer: OnBuffer = Arc::new(move |buffer, captured| video.push(buffer, captured));
        if !self.sources.tap(&held.id, Consumer::Live, TAP_DEPTH, on_buffer) {
            log::warn!("live: {} not held; no video", held.id);
        }
    }

    /// The device's tap stops pushing; the device stays held (Apply).
    pub(super) fn detach_live_device(&mut self) {
        if let Some(held) = &self.lives.device {
            self.sources.untap(&held.id, Consumer::Live);
        }
    }

    /// The frames the live's video tap dropped since it began (`[live]`'s `tapdrop`): the
    /// device's, or the screen's across its reopens.
    pub(super) fn live_tap_dropped(&self) -> Option<u64> {
        match &self.lives.device {
            Some(held) => Some(self.sources.tap_dropped(&held.id, Consumer::Live)),
            None => self.screen_tap_dropped(crate::services::screens::Consumer::Live),
        }
    }

    /// Drops the tap and releases the device: at the end, and when a start does not go live.
    pub(super) fn release_live_device(&mut self) {
        if self.lives.device.is_none() {
            return;
        }
        // The live's end returns to the preview (FR-004).
        self.end_view(Who::Live);
        let Some(held) = self.lives.device.take() else {
            return;
        };
        self.sources.release(&held.id, Consumer::Live);
        log::info!("live: {} released", held.id);
        self.lives.lower = None;
        self.router.queue(preview::Event::Streamed(None).into());
    }

    /// An event of the session of `device`, for the device the live holds: Go live's wait ends
    /// when it plays, the range in use goes to the live's pipeline, an error is the device
    /// missing and the next first frame the device back (FR-007).
    pub(super) fn streamed_session_event(&mut self, device: &str, event: &SessionEvent) {
        let Some(held) = self.lives.device.as_mut().filter(|held| held.id == device) else {
            return;
        };
        if held.waiting.is_some() {
            match event {
                SessionEvent::Playing { .. } | SessionEvent::Range(_) => {
                    if self.sources.playing(device).is_some() {
                        held.waiting = None;
                        self.live_source_ready();
                    }
                }
                SessionEvent::Error(error) => {
                    log::warn!("live: {device} did not open: {error:?}");
                    self.live_source_not_playing();
                }
                SessionEvent::FirstFrame => {}
            }
            return;
        }
        match event {
            // The range in use, inferred when Auto, comes after `Playing` and changes.
            SessionEvent::Range(range) => {
                if let Some(recorder) = self.live_recorder() {
                    log::info!("live: {device} range in use {range:?}");
                    recorder.set_input_range(*range);
                }
            }
            SessionEvent::Error(error) if !held.missing => {
                log::warn!("live: {device} missing: {error:?}; the last frame holds");
                held.missing = true;
                self.view_changed(Who::Live);
            }
            SessionEvent::FirstFrame if held.missing => {
                log::info!("live: {device} back");
                held.missing = false;
                self.view_changed(Who::Live);
            }
            _ => {}
        }
    }
}
