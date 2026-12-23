//! The recording's and the live's side of the device source (recording T026, direct link T030),
//! until they move (plan steps 9 and 10): which device each holds and in which mode, and what each
//! does when its device plays, fails, changes range, goes missing or comes back. The holds, the
//! wait for a device to play and the session's events are the `device_source` feature's
//! (app/src/features/device_source/); the hub's calls its executor's.
//!
//! The recording's device is held from Start until it stops, the live's from Go live until it ends,
//! one session shared with the preview (recording research R1, direct link FR-008, research R12):
//! the preview may hide, switch device or join it meanwhile. A tap of depth 2 feeds the recorder's
//! or the live's video feeder with the capture times (research R1, R8); a lower live Resolution and
//! FPS is made in the live's pipeline (direct link research R10).

use std::sync::Arc;

use capture::{Device, Mode, RangeChoice};
use record::pipeline::InputMemory;

use super::App;
use crate::features::device_source::Event as SourceEvent;
use crate::features::device_source::io::{self as source_io, Playing};
use crate::features::device_source::logic::{Change, Hold};
use crate::features::preview::logic as preview;
use crate::features::recording::logic::{Event, Refusal, SourceVideo};
use crate::features::view::logic::{Shows, Viewed};
use crate::live;
use crate::services::screens::Consumer as Who;
use crate::services::sources::{Consumer, OnBuffer};

/// What the video source has for Start or Go live.
pub(super) enum Prepared {
    Ready(SourceVideo),
    /// The source opens: Start or Go live comes again when it plays.
    Waiting,
    /// Nothing to record or stream.
    None,
}

/// The video a playing session gives the recorder or the live's pipeline.
fn video(playing: &Playing) -> SourceVideo {
    SourceVideo {
        width: playing.mode.width,
        height: playing.mode.height,
        fps: playing.mode.fps_f64().round().max(1.0) as u32,
        format: playing.format,
        range: playing.range,
        matrix: Some(playing.matrix),
        memory: InputMemory::System,
    }
}

impl App {
    /// The device `consumer` holds, as the device source publishes it.
    pub(super) fn device_hold(&self, consumer: Who) -> Option<&Hold> {
        self.router.facts().device_source.get(consumer)
    }

    /// The device to record, with the mode and range it opens in when the hub has no session for
    /// it: the preview's device (`recording.device` empty) or the chosen one, when listed. The
    /// preview's device records in the preview's mode and range (FR-024): the open ones, or while
    /// it is closed the stored ones it would open in; another device in its `record_mode` and
    /// `record_range` (`recording::device_open_choice`). The source kind is chosen before
    /// (`recording::video_choice`).
    fn record_device(&self) -> Option<(Device, Mode, RangeChoice)> {
        let settings = self.store.get();
        let preview = &self.router.facts().preview;
        let previews = preview.device().or_else(|| preview.resting_device());
        let device = if settings.recording.device.is_empty() {
            previews.cloned()?
        } else {
            capture::device::find(&settings.recording.device, preview.devices())?.clone()
        };
        if preview.previewed().is_some_and(|(held, _)| held == device.id)
            && let Some(source) = preview.source().filter(|source| source.id == device.id)
        {
            return Some((device, source.mode, preview.range().0));
        }
        let preview_s = previews.is_some_and(|p| p.id == device.id);
        let (stored, range) =
            crate::features::recording::logic::device_open_choice(settings.device(&device.id), preview_s);
        let mode = preview::mode_to_open(&device, stored)?;
        Some((device, mode, preview::range_choice(range)))
    }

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

    /// Holds `device` for `consumer` (one held before released) and tells the device source; the
    /// session's video when it already plays, none while it opens.
    fn hold_device(&mut self, consumer: Who, device: &Device, mode: &Mode, range: RangeChoice) -> Option<Playing> {
        if self.device_hold(consumer).is_some_and(|held| held.id != device.id) {
            self.release_device(consumer);
        }
        let playing = source_io::hold(&mut self.sources, device, mode, range, consumer);
        let native = playing.as_ref().map(|playing| live::Native {
            height: playing.mode.height,
            fps: crate::stream_panel::whole_fps(&playing.mode),
        });
        self.handle_now(
            SourceEvent::Held {
                consumer,
                id: device.id.clone(),
                native,
            }
            .into(),
        );
        playing
    }

    /// The source-attach hook's video for Start: the device held for the recording and its size,
    /// rate, format and range in use read from the hub.
    pub(super) fn prepare_device(&mut self) -> Prepared {
        let Some((device, mode, range)) = self.record_device() else {
            self.release_device(Who::Recording);
            return Prepared::None;
        };
        match self.hold_device(Who::Recording, &device, &mode, range) {
            Some(playing) => Prepared::Ready(video(&playing)),
            None => Prepared::Waiting,
        }
    }

    /// The source-attach hook's video for Go live: the device held for the live, its size, rate,
    /// format and range in use read from the hub, and the lower output when the live's Resolution
    /// or FPS asks for one (FR-010).
    pub(super) fn prepare_live_device(&mut self) -> Prepared {
        let Some((device, mode, range)) = self.live_device() else {
            self.release_device(Who::Live);
            return Prepared::None;
        };
        // Held by the live alone in another mode: an Apply changed the Resolution or the FPS.
        if self.device_hold(Who::Live).is_some_and(|held| held.id == device.id)
            && self.sources.alone(&device.id, Consumer::Live)
            && self.sources.opened_in(&device.id).is_some_and(|(open, _)| open != mode)
        {
            log::info!("live: {} opens again in {}", device.id, mode.text());
            self.release_device(Who::Live);
        }
        let Some(playing) = self.hold_device(Who::Live, &device, &mode, range) else {
            return Prepared::Waiting;
        };
        let settings = self.store.get();
        self.lives.lower = live::lower_output(&playing.mode, settings.live.resolution, settings.live.fps);
        log::info!(
            "live: {} in {}, out {:?}",
            device.id,
            playing.mode.text(),
            self.lives.lower
        );
        Prepared::Ready(video(&playing))
    }

    /// Whether Start or Go live waits for `consumer`'s device to play.
    pub(super) fn device_waiting(&self, consumer: Who) -> bool {
        self.device_hold(consumer).is_some_and(|held| held.waiting.is_some())
    }

    /// Whether Go live waits for its source: a device to play, a screen, window or cast to give
    /// frames.
    pub(super) fn live_source_waiting(&self) -> bool {
        self.device_waiting(Who::Live) || self.screen_waiting(Who::Live)
    }

    /// The Live key while the source opens, or the portal's picker closed: the start is
    /// cancelled, without a notice (FR-032). During an Apply only the picker comes here: nothing
    /// is shared any more, the live ends.
    pub(super) fn cancel_live_wait(&mut self) {
        if self.lives.machine.is_live() {
            self.live_event(live::Event::SharingStopped);
            return;
        }
        log::info!("live: start cancelled while the source opens");
        self.release_device(Who::Live);
        self.release_screen(Who::Live);
        self.show_live();
    }

    /// What Resolution and FPS start from for the device the live holds (FR-010): the mode it runs
    /// in, or its largest when the live alone holds it and opened it in a lower one.
    pub(super) fn live_device_native(&self) -> Option<live::Native> {
        let held = self.device_hold(Who::Live)?;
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

    /// The recording's device did not play: Start is refused.
    fn device_not_playing(&mut self) {
        self.release_device(Who::Recording);
        self.recording_event(Event::Start(Err(Refusal::NoSource)));
    }

    /// The wait for the live's source ran out, or it failed to open: Go live is refused with "No
    /// source to stream" (FR-033); an Apply ends the live (FR-006).
    pub(super) fn live_source_not_playing(&mut self) {
        if self.lives.machine.is_live() {
            self.live_event(live::Event::SourceError("the chosen source did not open".into()));
            return;
        }
        self.release_device(Who::Live);
        self.release_screen(Who::Live);
        self.live_event(live::Event::GoLive {
            from: self.lives.from,
            source: false,
        });
        self.show_live();
    }

    /// Feeds the recorder or the live's `Recorder` just built: the device's tap into its video
    /// feeder.
    pub(super) fn attach_device(&mut self, consumer: Who) {
        let video = match consumer {
            Who::Recording => self
                .features
                .recording_ref()
                .recorder()
                .map(|recorder| recorder.video()),
            Who::Live => self.live_recorder().map(|recorder| recorder.video()),
        };
        let (Some(video), Some(id)) = (video, self.device_hold(consumer).map(|held| held.id.clone())) else {
            return;
        };
        let on_buffer: OnBuffer = Arc::new(move |buffer, captured| video.push(buffer, captured));
        if !source_io::tap(&mut self.sources, &id, consumer, on_buffer) {
            log::warn!("{}: {id} not held; no video", consumer.name());
        }
    }

    /// The live's device tap stops pushing; the device stays held (Apply).
    pub(super) fn detach_live_device(&mut self) {
        if let Some(id) = self.device_hold(Who::Live).map(|held| held.id.clone()) {
            source_io::untap(&mut self.sources, &id, Who::Live);
        }
    }

    /// The frames `consumer`'s device tap dropped since it began (`tapdrop` of `[record]` and
    /// `[live]`).
    pub(super) fn device_tap_dropped(&self, consumer: Who) -> Option<u64> {
        let held = self.device_hold(consumer)?;
        Some(source_io::tap_dropped(&self.sources, &held.id, consumer))
    }

    /// The frames the live's video tap dropped since it began (`[live]`'s `tapdrop`): the
    /// device's, or the screen's across its reopens.
    pub(super) fn live_tap_dropped(&self) -> Option<u64> {
        self.device_tap_dropped(Who::Live)
            .or_else(|| self.screen_tap_dropped(Who::Live))
    }

    /// Drops the tap and releases `consumer`'s device: before the recording's end of stream (the
    /// tap pushes nothing after it), at the live's end, and when a start does not go on.
    pub(super) fn release_device(&mut self, consumer: Who) {
        if self.device_hold(consumer).is_none() {
            return;
        }
        // The end returns to the preview (direct link FR-004).
        self.end_view(consumer);
        let Some(id) = self.device_hold(consumer).map(|held| held.id.clone()) else {
            return;
        };
        source_io::release(&mut self.sources, &id, consumer);
        if consumer == Who::Live {
            self.lives.lower = None;
        }
        self.handle_now(SourceEvent::Released(consumer).into());
    }

    /// What changed for `consumer`'s held device (the device source's `HeldDeviceChanged`): Start
    /// or Go live goes on once it plays or is refused, the range in use goes to the recorder or the
    /// live's pipeline, and a missing or back device shows in **View in preview** and, while
    /// recording, in the recording's state (recording FR-013a, direct link FR-007).
    pub(super) fn held_device_changed(&mut self, consumer: Who, change: Change) {
        match (consumer, change) {
            (Who::Recording, Change::Plays) => self.start_recording(),
            (Who::Live, Change::Plays) => self.live_source_ready(),
            (Who::Recording, Change::Failed) => self.device_not_playing(),
            (Who::Live, Change::Failed) => self.live_source_not_playing(),
            (Who::Recording, Change::Range(range)) => {
                if let (Some(recorder), Some(held)) =
                    (self.features.recording_ref().recorder(), self.device_hold(consumer))
                {
                    log::info!("recording: {} range in use {range:?}", held.id);
                    recorder.set_input_range(range);
                }
            }
            (Who::Live, Change::Range(range)) => {
                if let (Some(recorder), Some(held)) = (self.live_recorder(), self.device_hold(consumer)) {
                    log::info!("live: {} range in use {range:?}", held.id);
                    recorder.set_input_range(range);
                }
            }
            (Who::Recording, Change::Missing) => {
                self.recording_event(Event::SourceMissing);
                self.view_changed(consumer);
            }
            (Who::Recording, Change::Back) => {
                self.recording_event(Event::SourceBack);
                self.view_changed(consumer);
            }
            (Who::Live, Change::Missing | Change::Back) => self.view_changed(consumer),
        }
    }

    /// The device the recording or the live holds.
    pub(super) fn held_device(&self, consumer: Who) -> Option<&str> {
        self.device_hold(consumer).map(|held| held.id.as_str())
    }

    /// What **View in preview** shows of the device the recording or the live holds: its
    /// session's frames, or its disconnected state while missing (recording FR-013a).
    pub(super) fn device_viewed(&self, consumer: Who) -> Option<Viewed> {
        let held = self.device_hold(consumer)?;
        let number = self.sources.number(&held.id)?;
        let mode = self.sources.playing(&held.id).map(|(mode, _, _)| mode.clone());
        let (width, height, fps) = mode.map_or((0, 0, 0), |m| (m.width, m.height, m.fps_f64().round() as u32));
        Some(Viewed {
            number,
            width,
            height,
            fps,
            name: self.router.facts().preview.name(&held.id),
            shows: if held.missing { Shows::Missing } else { Shows::Video },
        })
    }

    /// The video area's line under "Preview hidden" while the recording holds a device (spec #6
    /// FR-008): "Recording continues".
    pub(super) fn recording_continues(&self) -> bool {
        self.device_hold(Who::Recording).is_some() && self.recording().is_recording()
    }
}
