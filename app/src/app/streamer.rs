//! `App`'s side of the live (`crate::features::live`) until the source glue, the Stream panel and
//! Access leave it (code structure T038): the Stream panel's footer buttons, Go live's and an
//! Apply's source, prepared with the device and screen holds the live shares with the recording
//! (direct link T030, T046; app/src/app/device_source.rs, app/src/app/screen_source.rs) and handed
//! to the live with the choices it was prepared with; the sources attached to the pipeline just
//! built, their feeding stopped for an Apply and let go when the live asks; the pending changes;
//! "Starting…" and the port's lock; and what follows the live's footer outside the Stream panel.
//!
//! The sources attach through the live's source-attach hook ([`App::attach_live_sources`]): the
//! device's or the screen's tap, and the `Input` sources of `live.sources` through the inputs
//! feature, System and the apps through captures of their own (T049), as the recording's.

use std::time::Instant;

use record::pipeline::Recorder;
use slint::Global;

use super::App;
use super::device_source::Prepared;
use crate::features::inputs::TapId;
use crate::features::live::logic::{self as live, Event, GoFrom, Release};
use crate::features::recording::logic::{self as recording, VideoChoice};
use crate::services::screens::Consumer as ScreenConsumer;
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
    Stop(live::StopFrom),
    /// The footer's **Apply** (FR-006).
    Apply,
    /// The footer's **View in preview** / **Back to preview** (FR-004).
    View,
    /// A device picked in the Source category's Devices tab (FR-007).
    Device(usize),
    /// A change in the Audio category (FR-009).
    Audio(crate::panels::audio::AudioUi),
    /// A choice in the Quality category (FR-010).
    Quality(crate::panels::quality::QualityUi),
    /// A change in the Access category (FR-012).
    Access(super::access::AccessUi),
}

/// What `App` keeps of the live until the source glue and the Stream panel move.
#[derive(Default)]
pub struct Lives {
    /// The output below the source's, when the Quality asks for one (FR-010).
    pub(super) lower: Option<live::Lower>,
    /// The pending changes the panel shows.
    shown_pending: live::Pending,
    /// **View in preview** showed the live when an Apply began: it shows the new source.
    viewed: bool,
    /// The window picked for the live in this run, never saved (FR-007, recording FR-014); set
    /// by the Source category's Windows tab.
    pub(super) window: Option<u64>,
    /// The Audio list while that window is picked (FR-009, recording FR-018a): its app alone at
    /// first; never saved.
    pub(super) window_audio: Option<crate::panels::audio::WindowAudio>,
    /// Where the last Go live was asked: a start that waits for its source comes back with it.
    pub(super) from: GoFrom,
    /// The live's taps of the Audio list's sources (inputs, System, apps), with their index in
    /// the mix.
    inputs: Vec<(usize, TapId)>,
}

impl Lives {
    /// The live's audio taps, with their index in the mix.
    pub(super) fn taps(&self) -> &[(usize, TapId)] {
        &self.inputs
    }
}

impl App {
    /// Where the live is, as it publishes it.
    pub(super) fn live(&self) -> &live::Published {
        &self.router.facts().live
    }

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
            StreamUi::View => self.toggle_view(ScreenConsumer::Live),
            StreamUi::Device(index) => self.pick_stream_device(index),
            StreamUi::Audio(ui) => self.stream_audio_ui(ui),
            StreamUi::Quality(ui) => self.stream_quality_ui(ui),
            StreamUi::Access(ui) => self.access_ui(ui),
        }
        self.show_pending();
    }

    /// Hands an event to the live at once, where today's code needs its answer before it goes on.
    pub(super) fn live_event(&mut self, event: Event) {
        self.handle_now(event.into());
    }

    /// **Go live**, the Live key or a notice's **Try again** (FR-019, FR-033): the source is
    /// chosen now, with the saved choices; a start or a live under way takes the event as is (the
    /// key cancels or stops it). A source that opens for the live (a device, a screen, a window,
    /// a cast) comes back here once it gives frames; meanwhile the Live key cancels and the
    /// other buttons are ignored.
    pub(super) fn go_live(&mut self, from: GoFrom) {
        if self.live().machine.is_idle() && self.live_source_waiting() {
            if from == GoFrom::Hotkey {
                self.cancel_live_wait();
            }
            return;
        }
        let source = if self.live().machine.is_idle() {
            self.lives.from = from;
            match self.live_source() {
                Prepared::Ready(video) => Some(Box::new(self.prepared(video))),
                Prepared::Waiting => return,
                Prepared::None => None,
            }
        } else {
            None
        };
        self.live_event(Event::Go { from, source });
    }

    /// The source as the live gets it: `video`, the lower output, and the choices it runs with.
    fn prepared(&self, video: recording::SourceVideo) -> live::Source {
        let mut choices = self.live_choices();
        // What really runs: the held cast's pick.
        if let Some(token) = self
            .screen_hold(ScreenConsumer::Live)
            .and_then(|held| held.portal_token())
        {
            choices.streamed = live::Streamed::Portal(token.to_owned());
        }
        live::Source {
            video,
            lower: self.lives.lower,
            choices,
        }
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
        self.live().machine.pending(&self.live_choices())
    }

    /// The panel's orange dots and the footer's **Apply** (FR-006), set when they changed. Called
    /// after each choice, and each second during a live for what changes by itself (the preview's
    /// input joining the Audio list, a portal pick's new token).
    pub(super) fn show_pending(&mut self) {
        let pending = if self.live().machine.is_live() {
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
            .screen_hold(ScreenConsumer::Live)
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
            && self.screen_missing(ScreenConsumer::Live)
            && self.live().machine.streams_screen(&settings.live.screen)
        {
            return false;
        }
        match self.live_choice(&platform::capture::screens()) {
            None => false,
            Some(VideoChoice::Device) => self.live_device().is_some_and(|(device, _, _)| {
                let held = self.device_hold(ScreenConsumer::Live);
                !held.is_some_and(|held| held.missing && held.id == device.id)
            }),
            Some(VideoChoice::Portal) => {
                !settings.live.portal_token.is_empty() || self.panel_cast_open(crate::panels::Panel::Stream)
            }
            Some(VideoChoice::Screen(_) | VideoChoice::Window(_)) => true,
        }
    }

    /// `SwapSources` (Apply, `LiveSwap`): **View in preview** noted, then the chosen source.
    pub(super) fn swap_live_sources(&mut self) {
        self.lives.viewed = self.viewing() == Some(ScreenConsumer::Live);
        if let Some(event) = self.swap_sources() {
            self.live_event(event);
        }
    }

    /// The sources not used any more released and the chosen one opened; None while it opens,
    /// [`Self::live_source_ready`] comes back here.
    fn swap_sources(&mut self) -> Option<Event> {
        match self.live_source() {
            Prepared::Ready(video) => {
                let source = self.prepared(video);
                // The view follows: the new source, or the session opened again.
                if std::mem::take(&mut self.lives.viewed) && self.viewing().is_none() {
                    self.start_view(ScreenConsumer::Live);
                } else {
                    self.view_changed(ScreenConsumer::Live);
                }
                Some(Event::Swapped(Box::new(source)))
            }
            Prepared::Waiting => None,
            Prepared::None => Some(Event::SourceError("the chosen source is gone".into())),
        }
    }

    /// The source that opened for the live gives frames: Go live goes on, or the Apply.
    pub(super) fn live_source_ready(&mut self) {
        if !self.live().machine.is_live() {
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
                self.release_device(ScreenConsumer::Live);
                self.release_screen(ScreenConsumer::Live);
                Prepared::None
            }
            Some(VideoChoice::Device) => {
                self.release_screen(ScreenConsumer::Live);
                self.prepare_live_device()
            }
            Some(choice) => {
                self.release_device(ScreenConsumer::Live);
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
                self.screen_kind(ScreenConsumer::Live).unwrap_or("device"),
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
        self.windows_picked();
        self.store.update(|s| s.live.source = settings::RecordSource::Device);
        if !same {
            let name = self.apps.running_name(app_key);
            let view = crate::stream_panel::audio_view(&self.store.get(), None);
            self.lives.window_audio = crate::panels::audio::window_audio(&view, app_key, name.as_deref());
            self.show_stream_audio();
        }
    }

    /// A screen, a device or the portal's cast chosen: the window picked before is dropped, and
    /// the saved Audio list shows again (FR-009, recording FR-018a).
    pub(super) fn drop_live_window(&mut self) {
        self.lives.window = None;
        self.windows_picked();
        if self.lives.window_audio.take().is_some() {
            self.show_stream_audio();
        }
    }

    /// The live settings with the Audio list in effect: while a window is picked, its own list.
    pub(super) fn live_settings(&self) -> settings::Live {
        crate::stream_panel::live_in_effect(&self.store.get().live, self.lives.window_audio.as_ref())
    }

    /// The pages show "Window minimized" over the last frame, or the live again (FR-007).
    pub(super) fn live_set_minimized(&self, minimized: bool) {
        self.features.live_ref().set_minimized(minimized);
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    pub(super) fn live_set_viewer_limit(&self, limit: u32) {
        self.features.live_ref().set_viewer_limit(limit);
    }

    /// The live `Recorder` that runs.
    pub(super) fn live_recorder(&self) -> Option<&Recorder> {
        self.features.live_ref().recorder()
    }

    /// The live's server holds the port.
    pub(super) fn live_server_bound(&self) -> bool {
        self.features.live_ref().bound()
    }

    /// The live built its pipeline (`LiveBuilt`, and again after an Apply): the chosen video
    /// source and the Audio list feed it: the device's or the screen's tap, and each source of
    /// [`live::live_sources`]: an input through the inputs feature, shared with the preview and
    /// the recording (research R12); System and the apps through captures of their own, per output
    /// as the recording's (process loopback per app on Windows, CapturaX's own sink on Linux),
    /// System leaving out `live.exclude` and the live's app sources.
    pub(super) fn attach_live_sources(&mut self) {
        if self.live_recorder().is_none() {
            return;
        }
        self.attach_device(ScreenConsumer::Live);
        self.attach_screen(ScreenConsumer::Live);
        self.drop_live_inputs();
        let in_effect = self.live_settings();
        let Some(recorder) = self.live_recorder() else {
            return;
        };
        let zero = recorder.zero();
        let sources: Vec<_> = live::live_sources(&in_effect)
            .enumerate()
            .filter_map(|(index, recorded)| Some((index, recorded, recorder.audio(index)?)))
            .collect();
        for (index, recorded, input) in sources {
            let exclude = || live::live_exclude(&in_effect);
            if let Some(tap) = self.start_tap(recorded, exclude, input, zero) {
                self.lives.inputs.push((index, tap));
            }
        }
    }

    /// Drops the live's audio taps; a capture stream no tap reads any more closes.
    fn drop_live_inputs(&mut self) {
        for (_, tap) in std::mem::take(&mut self.lives.inputs) {
            self.drop_tap(tap);
        }
    }

    /// Releases what [`Self::live_source`] and [`Self::attach_live_sources`] hold, at the end,
    /// when a start does not become a live, and at the exit.
    pub(super) fn release_live_sources(&mut self) {
        self.drop_live_inputs();
        self.release_device(ScreenConsumer::Live);
        self.release_screen(ScreenConsumer::Live);
    }

    /// The live lets its sources go (`LiveReleasing`): an Apply stops their feeding (the taps push
    /// nothing after the end of stream), the end lets them go; then told, so what waited for it
    /// runs.
    pub(super) fn live_releasing(&mut self, release: Release) {
        match release {
            Release::Feeding => {
                self.drop_live_inputs();
                self.detach_live_device();
                self.detach_screen(ScreenConsumer::Live);
            }
            Release::All => self.release_live_sources(),
        }
        self.live_event(Event::Released);
    }

    /// The port was bound (`LiveBound`): Access gathers at Go live, the lookup waiting for the
    /// router (FR-013); or refused: Access shows the port closed.
    pub(super) fn live_bound(&mut self, bound: bool) {
        if bound {
            self.access_live_started(Instant::now());
        } else {
            self.gather_access(false);
        }
    }

    /// The live's footer was shown (`LiveShown`): the tray and the taskbar (FR-037), **View in
    /// preview** (FR-004) and the pending changes follow.
    pub(super) fn live_shown(&mut self) {
        self.show_activity();
        self.show_view();
        self.show_pending();
        self.request_redraw();
    }

    /// **Go live** reads "Starting…" while a start is under way: the source opening, or the
    /// server waiting for its first key chunk (FR-004); the port is the live's until its server
    /// has closed (FR-030). Checked on every loop turn.
    pub(super) fn show_live_starting(&self) {
        let machine = &self.live().machine;
        let starting = machine.is_starting() || (machine.is_idle() && self.live_source_waiting());
        let locked = starting || !machine.is_idle();
        let stream = Stream::get(&self.ui.app);
        let prefs = Prefs::get(&self.ui.app);
        if stream.get_starting() != starting || prefs.get_streaming_port_locked() != locked {
            stream.set_starting(starting);
            prefs.set_streaming_port_locked(locked);
            self.request_redraw();
        }
    }

    /// At the app's start: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016).
    pub fn clean_router(&mut self) {
        self.live_event(Event::Clean);
    }
}
