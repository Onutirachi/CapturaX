//! The Stream panel's rows (direct link T031–T033), the twin of the Record panel's wiring: the
//! models of app/src/stream_panel.rs shown in the panel's global `Stream`, and the picks made
//! there saved in `[live]`. Nothing locks during a live (FR-006): a pick is saved at once; Apply
//! (US4) decides when it reaches a live that runs. The callbacks are bound with the Record
//! panel's (`panels::ui::bind_shared`).

use slint::Global;

use super::App;
use crate::features::live::logic::Mixed;
use crate::features::recording::logic::{self as recording, ShownName, VideoChoice};
use crate::panels::audio::{self as list, AudioRows, AudioUi, InputChoice};
use crate::panels::quality::{PanelRows, QualityRows, QualitySource, QualityUi};
use crate::panels::{self, DeviceRow, Panel};
use crate::stream_panel;
use crate::ui::{MenuItem, RecordSheet, Stream, Texts};

/// The rows last shown, whose picks index them.
#[derive(Default)]
pub struct StreamRows {
    devices: Option<Vec<DeviceRow>>,
    audio: Option<AudioRows>,
    quality: Option<QualityRows>,
}

impl StreamRows {
    /// The Audio rows are shown again at the next show (an app's icon changed).
    pub(super) fn forget_audio(&mut self) {
        self.audio = None;
    }
}

impl App {
    /// Shows the Source category's device rows when they changed (FR-007): a device came or left,
    /// the preview's device or its mode changed, a choice was saved. Called with the Record
    /// panel's rows, which change on the same events.
    pub(super) fn show_stream_devices(&mut self) {
        self.show_stream_quality();
        self.show_pending();
        let rows = crate::stream_panel::device_rows(
            self.router.facts().preview.devices(),
            self.previews_device(),
            self.lives.window.is_some(),
            &self.store.get(),
        );
        if self.stream_rows.devices.as_ref() == Some(&rows) {
            return;
        }
        let texts = Texts::get(&self.ui.app);
        Stream::get(&self.ui.app).set_devices(panels::ui::device_model(&rows, &texts));
        self.stream_rows.devices = Some(rows);
        self.request_redraw();
    }

    /// A device picked in the Devices tab: saved as the live's source, the preview's device as
    /// empty so the live follows the preview's device (FR-007).
    pub(super) fn pick_stream_device(&mut self, index: usize) {
        let Some(id) = self
            .stream_rows
            .devices
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map(|row| row.id.clone())
        else {
            return;
        };
        let device = panels::device_choice(&id, self.previews_device());
        self.drop_live_window();
        self.store.update(|s| {
            s.live.source = settings::RecordSource::Device;
            s.live.device = device;
        });
        self.show_stream_devices();
        self.show_source_cards();
    }

    /// Shows the Quality rows when they changed (FR-010): the device, screen or window the live
    /// would stream and the size and rate its first items give, `live.resolution`, `live.fps` and
    /// `live.bitrate`.
    pub(super) fn show_stream_quality(&mut self) {
        let settings = self.store.get();
        let screens = platform::capture::screens();
        let windows = match self.lives.window {
            Some(_) => platform::capture::windows(),
            None => Vec::new(),
        };
        let portal =
            settings.live.source == settings::RecordSource::Screen && platform::screencast::ScreenCast::available();
        let choice = recording::video_choice(&settings.live, &screens, self.lives.window, &windows, portal);
        let device = matches!(choice, Some(VideoChoice::Device))
            .then(|| self.live_device())
            .flatten();
        let preview = self.previews_device().map(str::to_owned);
        let source = match (device, &choice) {
            // The first items (FR-010): the preview's device as it runs, with the Preview tag;
            // another device as a session runs it, else its largest mode (also while only the
            // live holds it: Apply opens it again, FR-006).
            (Some((device, mode, _)), _) => {
                let previews = settings.live.device.is_empty() || preview.as_deref() == Some(device.id.as_str());
                let mode = if previews
                    || (self.sources.opened_in(&device.id).is_some()
                        && !self.sources.alone(&device.id, crate::services::sources::Consumer::Live))
                {
                    mode
                } else {
                    stream_panel::largest_mode(&device.modes).cloned().unwrap_or(mode)
                };
                QualitySource::Device {
                    id: device.id.clone(),
                    name: device.name.clone(),
                    preview: previews,
                    mode: Some(mode),
                }
            }
            // A screen or window: its own size and rate (T048), Native first.
            (None, Some(VideoChoice::Screen(screen))) => QualitySource::Screen {
                name: screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|i| recording::screen_names(&screens).into_iter().nth(i))
                    .unwrap_or(ShownName::Screen),
                width: screen.width,
                height: screen.height,
                fps: screen.refresh_hz,
            },
            (None, Some(VideoChoice::Window(window))) => QualitySource::Screen {
                name: recording::window_name(window),
                width: window.width,
                height: window.height,
                fps: recording::window_fps(window, &screens),
            },
            (None, Some(VideoChoice::Portal)) => {
                let (name, (width, height)) = self.portal_source(Panel::Stream).unwrap_or((ShownName::Screen, (0, 0)));
                QualitySource::Screen {
                    name,
                    width,
                    height,
                    fps: 0,
                }
            }
            (None, Some(VideoChoice::Device) | None) => QualitySource::None,
        };
        let rows = stream_panel::quality_rows(source, &settings.live);
        if self.stream_rows.quality.as_ref() == Some(&rows) {
            return;
        }
        let stream = Stream::get(&self.ui.app);
        let texts = Texts::get(&self.ui.app);
        let (preview, size) = match &rows.source {
            QualitySource::Device {
                preview,
                mode: Some(mode),
                ..
            } => (*preview, Some((mode.width, mode.height))),
            _ => (false, None),
        };
        let rate_text = rows.source.rate_text();
        let tagged = |text: String| MenuItem {
            text: text.into(),
            tag: if preview {
                texts.get_preview_tag()
            } else {
                Default::default()
            },
            tag_kind: "rate".into(),
            ..MenuItem::default()
        };
        let plain = |text: slint::SharedString| MenuItem {
            text,
            ..MenuItem::default()
        };
        let resolutions: Vec<MenuItem> = rows
            .resolutions
            .iter()
            .map(|choice| match (choice, &rows.source, size) {
                // A screen or window: "Native (1080p)", or "Native" while its size is not known.
                (None, QualitySource::Screen { height, .. }, _) => plain(panels::ui::native_height(&texts, *height)),
                (None, _, Some((width, height))) => tagged(format!("{width} × {height}")),
                (None, _, None) => plain(Default::default()),
                (Some(height), ..) => plain(format!("{height}p").into()),
            })
            .collect();
        let rates: Vec<MenuItem> = rows
            .rates
            .iter()
            .map(|choice| match (choice, &rows.source) {
                (None, QualitySource::Screen { fps, .. }) => plain(panels::ui::native_fps(&texts, *fps, &rate_text)),
                (None, _) => tagged(rate_text.clone()),
                (Some(fps), _) => plain(fps.to_string().into()),
            })
            .collect();
        let index = |i: usize| i32::try_from(i).unwrap_or(0);
        let (name, number, kind) = panels::ui::source_name(&rows.source);
        let per_viewer = match rows.panel {
            PanelRows::Stream { per_viewer } => per_viewer,
            PanelRows::Record { .. } => 0.0,
        };
        stream.set_quality_name(name);
        stream.set_quality_number(number);
        stream.set_quality_kind(kind);
        stream.set_quality_preview(preview);
        stream.set_quality_resolutions(slint::ModelRc::new(slint::VecModel::from(resolutions)));
        stream.set_quality_resolution(index(rows.resolution));
        stream.set_quality_rates(slint::ModelRc::new(slint::VecModel::from(rates)));
        stream.set_quality_rate(index(rows.rate));
        stream.set_quality_auto(rows.auto);
        stream.set_quality_mbps(panels::quality::mbps_text(rows.kbps).into());
        stream.set_quality_per_viewer(format!("{per_viewer:.1}").into());
        self.stream_rows.quality = Some(rows);
        self.request_redraw();
    }

    /// A choice in the Quality category, saved at once (nothing locks during a live, FR-006; it
    /// reaches a running live at Apply, US4).
    pub(super) fn stream_quality_ui(&mut self, ui: QualityUi) {
        let Some(rows) = self.stream_rows.quality.clone() else {
            return;
        };
        match ui {
            // The source's item (None) or a lower one.
            QualityUi::Resolution(index) => {
                let height = rows.resolutions.get(index).copied().flatten();
                self.store.update(|s| s.live.resolution = height);
            }
            QualityUi::Fps(index) => {
                let fps = rows.rates.get(index).copied().flatten();
                self.store.update(|s| s.live.fps = fps);
            }
            QualityUi::Auto(on) => {
                // Off: the field starts from the automatic value, kept within 1–50.
                let mbps = (!on).then(|| (rows.kbps.div_ceil(1000)).clamp(1, 50));
                self.store.update(|s| s.live.bitrate = mbps);
            }
            QualityUi::Mbps(text) => {
                if let Some(mbps) =
                    crate::panels::quality::typed_mbps(&text, settings::LIVE_BITRATE_MBPS).filter(|_| !rows.auto)
                {
                    self.store.update(|s| s.live.bitrate = Some(mbps));
                }
            }
            // The Record panel's only: the Stream panel has no Mode, Color range or Codec.
            QualityUi::Mode(_) | QualityUi::Range(_) | QualityUi::Codec(_) => return,
        }
        // A refused or changed choice: the rows again (a select marks the row picked itself).
        self.stream_rows.quality = None;
        self.show_stream_quality();
    }

    /// The inputs of the computer now, for the Audio lists (none without sound).
    pub(super) fn input_choices(&self) -> Vec<InputChoice> {
        self.router
            .facts()
            .preview_audio
            .inputs()
            .iter()
            .map(|e| InputChoice {
                id: e.id.clone(),
                name: e.name.clone(),
            })
            .collect()
    }

    /// Shows the Audio category when it changed: an input came or left, a choice was saved. The
    /// first time the preview plays an input with its device, that input joins the list (US1 #1).
    /// Called with the Record panel's audio, which changes on the same events.
    pub(super) fn show_stream_audio(&mut self) {
        let inputs = self.input_choices();
        let paired = self.router.facts().preview_audio.preview_input().map(str::to_string);
        if !self.store.get().live.paired_added && paired.is_some() {
            let mut live = self.store.get().live;
            if stream_panel::add_paired(&mut live, paired.as_deref(), &inputs) {
                log::info!("live: the preview's input {paired:?} joins the Audio list");
                self.store.update(|s| s.live = live);
            }
        }
        let known = self.live_known_apps();
        let settings = self.store.get();
        let rows = stream_panel::audio_rows(&inputs, &known, &settings, self.lives.window_audio.as_ref());
        if self.stream_rows.audio.as_ref() == Some(&rows) {
            return;
        }
        let stream = Stream::get(&self.ui.app);
        stream.set_system(rows.system);
        stream.set_system_volume(i32::from(rows.system_volume));
        stream.set_excluded(rows.excluded.as_str().into());
        stream.set_sources_full(rows.full);
        stream.set_no_inputs(rows.inputs.is_empty());
        crate::ui::sync_rows(
            &stream.get_audio_sources(),
            rows.sources
                .iter()
                .map(|s| panels::ui::audio_source_row(&self.apps, s))
                .collect(),
            |m| stream.set_audio_sources(m),
        );
        crate::ui::sync_rows(
            &stream.get_app_rows(),
            rows.apps
                .iter()
                .map(|r| panels::ui::app_sheet_row(&self.apps, r))
                .collect(),
            |m| stream.set_app_rows(m),
        );
        crate::ui::sync_rows(&stream.get_input_rows(), panels::ui::input_sheet_rows(&rows), |m| {
            stream.set_input_rows(m);
        });
        self.stream_rows.audio = Some(rows);
        self.request_redraw();
    }

    /// A change in the Audio category, saved in `[live]` at once; nothing locks during a live
    /// (FR-006). A volume also reaches a running live at once (FR-009); the rest waits for Apply.
    /// Any edit of the list counts as the user's: the paired input is not added by itself after.
    pub(super) fn stream_audio_ui(&mut self, ui: AudioUi) {
        match ui {
            AudioUi::System(on) => self.edit_live_audio(false, |r| r.system = on),
            AudioUi::SystemVolume(volume) => {
                let volume = volume.min(100);
                self.edit_live_audio(false, |r| r.system_volume = volume);
                self.live_volume(&Mixed::System, volume);
            }
            AudioUi::Volume(index, volume) => {
                let volume = volume.min(100);
                let mut source = None;
                self.edit_live_audio(false, |r| {
                    if let Some(s) = r.sources.get_mut(index) {
                        s.volume = volume;
                        source = Some(Mixed::Source(s.kind, s.id.clone()));
                    }
                });
                if let Some(source) = source {
                    self.live_volume(&source, volume);
                }
            }
            AudioUi::Remove(index) => self.edit_live_audio(true, |r| {
                list::remove_source(r, index);
            }),
            // The shown row moves at once, so the dropped row stays where it was dropped (FR-009 of
            // code structure: the callback only tells it).
            AudioUi::Move(from, to) => {
                panels::ui::move_shown_source(&Stream::get(&self.ui.app).get_audio_sources(), from, to);
                self.edit_live_audio(false, |r| {
                    list::move_source(r, from, to);
                });
            }
            AudioUi::AddInput(index) => {
                let Some(row) = self.stream_rows.audio.as_ref().and_then(|rows| rows.inputs.get(index)) else {
                    return;
                };
                let (input, listed) = (row.input.clone(), row.listed);
                self.edit_live_audio(true, |r| {
                    if listed {
                        list::remove_listed(r, settings::AudioSourceKind::Input, &input.id);
                    } else {
                        list::add_input(r, &input);
                    }
                });
            }
            AudioUi::AddApp(index) => {
                let Some(row) = self.stream_rows.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return;
                };
                let (app, listed) = (row.app.clone(), row.own_track);
                self.edit_live_audio(true, |r| {
                    if listed {
                        list::remove_listed(r, settings::AudioSourceKind::App, &app.key);
                    } else {
                        list::add_app(r, &app);
                    }
                });
            }
            AudioUi::TypedApp(text) => {
                if let Some(app) = crate::services::apps::typed_app(&text) {
                    self.edit_live_audio(true, |r| {
                        list::add_app(r, &app);
                    });
                }
            }
            AudioUi::InSystem(index, on) => {
                let Some(row) = self.stream_rows.audio.as_ref().and_then(|rows| rows.apps.get(index)) else {
                    return;
                };
                let key = row.app.key.clone();
                self.edit_live_audio(false, |r| {
                    list::set_in_system(r, &key, on);
                });
            }
            AudioUi::ExcludedApp(text) => {
                if let Some(app) = crate::services::apps::typed_app(&text) {
                    self.edit_live_audio(false, |r| {
                        list::exclude_app(r, &app);
                    });
                }
            }
            AudioUi::Browse => self.browse_live_app(),
            AudioUi::Picked(picked) => {
                self.apps.dialog_closed();
                let Some(app) = picked.and_then(|path| crate::services::apps::typed_app(&path.to_string_lossy()))
                else {
                    return;
                };
                // The sheet that opened the dialog: Choose apps excludes, Add app adds.
                if Stream::get(&self.ui.app).get_sheet() == RecordSheet::Choose {
                    self.edit_live_audio(false, |r| {
                        list::exclude_app(r, &app);
                    });
                } else {
                    self.edit_live_audio(true, |r| {
                        list::add_app(r, &app);
                    });
                }
            }
        }
    }

    /// An Audio change made on the live's list (`stream_panel::edit_audio`): saved in `[live]`,
    /// or while a window is picked made to its own list (FR-009, recording FR-018a). `listed`:
    /// the user edited the list, so the paired input is not added by itself after (US1 #1).
    fn edit_live_audio(&mut self, listed: bool, edit: impl FnOnce(&mut settings::Recording)) {
        let window = self.lives.window_audio.as_mut();
        let saved_list = window.is_none();
        self.store.update(|s| {
            stream_panel::edit_audio(s, window, edit);
            if listed && saved_list {
                s.live.paired_added = true;
            }
        });
        self.show_stream_audio();
    }

    /// A volume reaches the running live at once (FR-009, D8), when the source is in its mix.
    fn live_volume(&mut self, source: &Mixed, volume: u8) {
        let index = stream_panel::mix_index(&self.live().mixed, source);
        if let (Some(index), Some(recorder)) = (index, self.live_recorder()) {
            recorder.set_volume(index, f32::from(volume) / 100.0);
            let applied = crate::features::live::Event::VolumeApplied {
                mixed: source.clone(),
                volume,
            };
            self.router.queue(applied.into());
        }
    }

    /// Escape over a sheet of the Audio category closes the sheet, not the panel. True when it
    /// did.
    pub(super) fn close_stream_sheet(&mut self) -> bool {
        let stream = Stream::get(&self.ui.app);
        if !self.ui.app.get_stream_open() || stream.get_sheet() == RecordSheet::None {
            return false;
        }
        stream.set_sheet(RecordSheet::None);
        self.request_redraw();
        true
    }
}
