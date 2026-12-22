//! The Stream panel's rows (direct link T031–T033), the twin of the Record panel's wiring: the
//! models of app/src/stream_panel.rs shown in the panel's global `Stream`, and the picks made
//! there saved in `[live]`. Nothing locks during a live (FR-006): a pick is saved at once; Apply
//! (US4) decides when it reaches a live that runs.

use slint::{ComponentHandle, Global};

use super::{App, UserEvent, streamer::StreamUi};
use crate::live::Mixed;
use crate::panel_common::Panel;
use crate::panel_common::{self, DeviceRow};
use crate::record_panel::{self, AudioRows, InputChoice};
use crate::recording::{self, ShownName, VideoChoice};
use crate::stream_panel::{self, QualityFrom, QualityRows, QualitySource};
use crate::ui::{AudioSheetRow, MenuItem, RecordDevice, RecordSheet, Stream, Texts, Ui};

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

/// A choice in the Quality category (FR-010).
#[derive(Debug, Clone)]
pub enum QualityUi {
    /// An item of Resolution: 0 the source's, then the heights below it.
    Resolution(usize),
    /// An item of FPS: 0 the source's, then the rates below it.
    Fps(usize),
    Auto(bool),
    /// The Mbps field's text.
    Mbps(String),
}

/// A change asked in the Audio category (FR-009), as the Record panel's (recording FR-016 to
/// FR-020).
#[derive(Debug, Clone)]
pub enum AudioUi {
    System(bool),
    SystemVolume(u8),
    Volume(usize, u8),
    Remove(usize),
    /// A source dragged by its grip, or moved with Alt+Up/Alt+Down: from, to.
    Move(usize, usize),
    /// A row of the Add device sheet: added, or taken out when in the list.
    AddInput(usize),
    /// A row of the Add app sheet, as `AddInput`.
    AddApp(usize),
    /// Add app's field: an executable name or path.
    TypedApp(String),
    /// Choose apps' switch on a row of the apps: on = in System.
    InSystem(usize, bool),
    /// Choose apps' field: the app joins switched off.
    ExcludedApp(String),
    /// Browse… in Add app or Choose apps: the dialog opens.
    Browse,
    /// The dialog's answer: the executable picked, None when cancelled.
    Picked(Option<std::path::PathBuf>),
}

/// The Audio category's callbacks; a moved row moves in the shown list at once, so the dropped
/// row stays where it was dropped.
pub(super) fn bind_audio(stream: &Stream<'_>, ui: &Ui, send: impl Fn(UserEvent) + Clone + 'static) {
    let volume = |value: i32| u8::try_from(value.clamp(0, 100)).unwrap_or(100);
    let audio = move |send: &dyn Fn(UserEvent), ui: AudioUi| send(UserEvent::StreamUi(StreamUi::Audio(ui)));
    let on = send.clone();
    stream.on_system_toggled(move |v| audio(&on, AudioUi::System(v)));
    let on = send.clone();
    stream.on_system_volume_changed(move |value| audio(&on, AudioUi::SystemVolume(volume(value))));
    let on = send.clone();
    stream.on_source_volume_changed(move |index, value| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::Volume(index, volume(value)));
        }
    });
    let on = send.clone();
    stream.on_source_removed(move |index| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::Remove(index));
        }
    });
    let on = send.clone();
    let weak = ui.app.as_weak();
    stream.on_source_moved(move |from, to| {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        if let Some(app) = weak.upgrade() {
            super::record_audio::move_shown_source(&app.global::<Stream>().get_audio_sources(), from, to);
        }
        audio(&on, AudioUi::Move(from, to));
    });
    let on = send.clone();
    stream.on_input_added(move |index| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::AddInput(index));
        }
    });
    let on = send.clone();
    stream.on_app_added(move |index| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::AddApp(index));
        }
    });
    let on = send.clone();
    stream.on_app_typed(move |text| audio(&on, AudioUi::TypedApp(text.into())));
    let on = send.clone();
    stream.on_app_browse(move || audio(&on, AudioUi::Browse));
    let on = send.clone();
    stream.on_app_switched(move |index, on_| {
        if let Ok(index) = usize::try_from(index) {
            audio(&on, AudioUi::InSystem(index, on_));
        }
    });
    let on = send.clone();
    stream.on_app_excluded(move |text| audio(&on, AudioUi::ExcludedApp(text.into())));
    let quality = move |send: &dyn Fn(UserEvent), ui: QualityUi| send(UserEvent::StreamUi(StreamUi::Quality(ui)));
    let on = send.clone();
    stream.on_quality_resolution_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            quality(&on, QualityUi::Resolution(index));
        }
    });
    let on = send.clone();
    stream.on_quality_rate_picked(move |index| {
        if let Ok(index) = usize::try_from(index) {
            quality(&on, QualityUi::Fps(index));
        }
    });
    let on = send.clone();
    stream.on_quality_auto_toggled(move |v| quality(&on, QualityUi::Auto(v)));
    stream.on_quality_mbps_typed(move |text| quality(&send, QualityUi::Mbps(text.into())));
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
        let model: Vec<RecordDevice> = rows
            .iter()
            .map(|row| RecordDevice {
                item: MenuItem {
                    checked: row.item.current,
                    ..crate::ui::menu_item(&row.item, &texts)
                },
                preview: row.preview,
            })
            .collect();
        Stream::get(&self.ui.app).set_devices(slint::ModelRc::new(slint::VecModel::from(model)));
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
        let device = panel_common::device_choice(&id, self.previews_device());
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
        // The first items (FR-010): the preview's device as it runs, with the Preview tag; another
        // device as a session runs it, else its largest mode (also while only the live holds it:
        // Apply opens it again, FR-006).
        let source = device.as_ref().map(|(device, mode, _)| {
            let previews = settings.live.device.is_empty() || preview.as_deref() == Some(device.id.as_str());
            if previews {
                (device, mode.clone(), QualitySource::Preview)
            } else if self.sources.opened_in(&device.id).is_some()
                && !self.sources.alone(&device.id, crate::sources::Consumer::Live)
            {
                (device, mode.clone(), QualitySource::Device)
            } else {
                let largest = stream_panel::largest_mode(&device.modes)
                    .cloned()
                    .unwrap_or_else(|| mode.clone());
                (device, largest, QualitySource::Device)
            }
        });
        // A screen or window: its own size and rate (T048), Native first.
        let screen = match &choice {
            Some(VideoChoice::Screen(screen)) => {
                let name = screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|i| recording::screen_names(&screens).into_iter().nth(i))
                    .unwrap_or(ShownName::Screen);
                Some((name, (screen.width, screen.height, screen.refresh_hz)))
            }
            Some(VideoChoice::Window(window)) => Some((
                recording::window_name(window),
                (window.width, window.height, recording::window_fps(window, &screens)),
            )),
            Some(VideoChoice::Portal) => {
                let (name, (width, height)) = self.portal_source(Panel::Stream).unwrap_or((ShownName::Screen, (0, 0)));
                Some((name, (width, height, 0)))
            }
            Some(VideoChoice::Device) | None => None,
        };
        let from = match (&source, &screen) {
            (Some((device, mode, kind)), _) => QualityFrom::Device(device, mode, *kind),
            (None, Some((name, (width, height, fps)))) => QualityFrom::Screen {
                name,
                width: *width,
                height: *height,
                fps: *fps,
            },
            (None, None) => QualityFrom::None,
        };
        let rows = stream_panel::quality_rows(from, &settings.live);
        if self.stream_rows.quality.as_ref() == Some(&rows) {
            return;
        }
        let stream = Stream::get(&self.ui.app);
        let texts = Texts::get(&self.ui.app);
        let tagged = |text: String| MenuItem {
            text: text.into(),
            tag: if rows.preview {
                texts.get_preview_tag()
            } else {
                Default::default()
            },
            tag_kind: "rate".into(),
            ..MenuItem::default()
        };
        let plain = |text: String| MenuItem {
            text: text.into(),
            ..MenuItem::default()
        };
        let resolutions: Vec<MenuItem> = rows
            .resolutions
            .iter()
            .map(|choice| match choice {
                // A screen or window: "Native (1080p)", or "Native" while its size is not known.
                None if rows.source == Some(QualitySource::Screen) => plain(if rows.height == 0 {
                    texts.get_native().into()
                } else {
                    texts.invoke_native_height(rows.height.to_string().into()).into()
                }),
                None => tagged(format!("{} × {}", rows.width, rows.height)),
                Some(height) => plain(format!("{height}p")),
            })
            .collect();
        let rates: Vec<MenuItem> = rows
            .rates
            .iter()
            .map(|choice| match choice {
                None if rows.source == Some(QualitySource::Screen) => plain(if rows.fps == 0 {
                    texts.get_native().into()
                } else {
                    texts.invoke_native_fps(rows.fps_text.as_str().into()).into()
                }),
                None => tagged(rows.fps_text.clone()),
                Some(fps) => plain(fps.to_string()),
            })
            .collect();
        let index = |i: usize| i32::try_from(i).unwrap_or(0);
        // The source's name; "Screen N", "Screen" and "Window" are translated in Slint.
        let (name, number, kind) = match (&rows.name, &rows.screen) {
            (Some(name), _) => (name.as_str().into(), 0, 0),
            (None, Some(ShownName::Given(name))) => (name.as_str().into(), 0, 0),
            (None, Some(ShownName::ScreenNumber(n))) => (Default::default(), index(*n), 0),
            (None, Some(ShownName::Screen)) => (Default::default(), 0, 1),
            (None, Some(ShownName::Window)) => (Default::default(), 0, 2),
            (None, None) => (Default::default(), 0, -1),
        };
        stream.set_quality_name(name);
        stream.set_quality_number(number);
        stream.set_quality_kind(kind);
        stream.set_quality_preview(rows.preview);
        stream.set_quality_resolutions(slint::ModelRc::new(slint::VecModel::from(resolutions)));
        stream.set_quality_resolution(index(rows.resolution));
        stream.set_quality_rates(slint::ModelRc::new(slint::VecModel::from(rates)));
        stream.set_quality_rate(index(rows.rate));
        stream.set_quality_auto(rows.auto);
        stream.set_quality_mbps(crate::record_panel::mbps_text(rows.kbps).into());
        stream.set_quality_per_viewer(format!("{:.1}", rows.per_viewer).into());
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
                    crate::panel_common::typed_mbps(&text, settings::LIVE_BITRATE_MBPS).filter(|_| !rows.auto)
                {
                    self.store.update(|s| s.live.bitrate = Some(mbps));
                }
            }
        }
        // A refused or changed choice: the rows again (a select marks the row picked itself).
        self.stream_rows.quality = None;
        self.show_stream_quality();
    }

    /// The inputs of the computer now, for the Audio lists.
    pub(super) fn input_choices(&self) -> Vec<InputChoice> {
        self.sound
            .as_ref()
            .map(|sound| {
                sound
                    .controller()
                    .inputs()
                    .iter()
                    .map(|e| InputChoice {
                        id: e.id.clone(),
                        name: e.name.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Shows the Audio category when it changed: an input came or left, a choice was saved. The
    /// first time the preview plays an input with its device, that input joins the list (US1 #1).
    /// Called with the Record panel's audio, which changes on the same events.
    pub(super) fn show_stream_audio(&mut self) {
        let inputs = self.input_choices();
        let paired = self
            .sound
            .as_ref()
            .and_then(|sound| sound.controller().preview_input(&self.store.get()));
        if !self.store.get().live.paired_added && paired.is_some() {
            let mut live = self.store.get().live;
            if stream_panel::add_paired(&mut live, paired.as_deref(), &inputs) {
                log::info!("live: the preview's input {paired:?} joins the Audio list");
                self.store.update(|s| s.live = live);
            }
        }
        let (_, known) = self.known_app_lists();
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
            rows.sources.iter().map(|s| self.audio_source_row(s)).collect(),
            |m| stream.set_audio_sources(m),
        );
        crate::ui::sync_rows(
            &stream.get_app_rows(),
            rows.apps.iter().map(|r| self.app_sheet_row(r)).collect(),
            |m| stream.set_app_rows(m),
        );
        crate::ui::sync_rows(
            &stream.get_input_rows(),
            rows.inputs
                .iter()
                .map(|r| AudioSheetRow {
                    name: r.input.name.as_str().into(),
                    input: true,
                    added: r.listed,
                    ..Default::default()
                })
                .collect(),
            |m| stream.set_input_rows(m),
        );
        self.stream_rows.audio = Some(rows);
        self.request_redraw();
    }

    /// A change in the Audio category, saved in `[live]` at once; nothing locks during a live
    /// (FR-006). A volume also reaches a running live at once (FR-009); the rest waits for Apply.
    /// Any edit of the list counts as the user's: the paired input is not added by itself after.
    pub(super) fn stream_audio_ui(&mut self, ui: AudioUi) {
        use record_panel as list;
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
            AudioUi::Move(from, to) => self.edit_live_audio(false, |r| {
                list::move_source(r, from, to);
            }),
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
                if let Some(app) = super::record_audio::typed_app(&text) {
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
                if let Some(app) = super::record_audio::typed_app(&text) {
                    self.edit_live_audio(false, |r| {
                        list::exclude_app(r, &app);
                    });
                }
            }
            AudioUi::Browse => self.browse_app(Panel::Stream),
            AudioUi::Picked(picked) => {
                self.app_dialog_closed();
                let Some(app) = picked.and_then(|path| super::record_audio::typed_app(&path.to_string_lossy())) else {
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
        let index = stream_panel::mix_index(&self.lives.mixed, source);
        if let (Some(index), Some(recorder)) = (index, self.live_recorder()) {
            recorder.set_volume(index, f32::from(volume) / 100.0);
            self.lives.machine.volume_applied(source, volume);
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
