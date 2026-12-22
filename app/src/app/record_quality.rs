//! The Record panel's Quality category (recording T059, FR-023–FR-026): the source, a device's
//! Mode and Color range (the preview's locked to the preview's, another remembered per device), a
//! screen's or window's Resolution and FPS, the Codec from the encoder table and the Bitrate with
//! its estimate. Every choice is saved and refused while recording (FR-004). The rows come from
//! app/src/record_panel.rs; they are built while the category shows.

use slint::Global;

use super::App;
use crate::record_panel::{self, QualityRows, QualitySource};
use crate::recording::{self, ShownName, VideoChoice};
use crate::ui::{MenuItem, Record, RecordCategory, RecordQuality, Texts};

/// What the Quality category asks (indexes into the rows last shown).
#[derive(Debug, Clone)]
pub enum QualityUi {
    Mode(usize),
    Range(usize),
    Resolution(usize),
    Fps(usize),
    Codec(usize),
    Auto(bool),
    /// The Mbps field's text.
    Mbps(String),
}

impl App {
    /// The Quality category shows (the panel open on it).
    fn quality_shows(&self) -> bool {
        self.ui.app.get_record_open() && Record::get(&self.ui.app).get_category() == RecordCategory::Quality
    }

    /// Shows the Quality rows when they changed; nothing is read while the category does not show.
    pub(super) fn show_record_quality(&mut self) {
        if !self.quality_shows() {
            self.record_quality = None;
            return;
        }
        let rows = self.quality_rows();
        if self.record_quality.as_ref() == Some(&rows) {
            return;
        }
        let record = Record::get(&self.ui.app);
        let texts = Texts::get(&self.ui.app);
        let index = |i: usize| i32::try_from(i).unwrap_or(0);
        let mut quality = RecordQuality {
            source_kind: -1,
            mbps: record_panel::mbps_text(rows.kbps).into(),
            estimate: format!("{:.1}", rows.gb_per_hour).into(),
            ..RecordQuality::default()
        };
        match &rows.source {
            QualitySource::Device {
                name,
                preview,
                modes,
                range,
                ..
            } => {
                quality.source_kind = 0;
                quality.source_name = name.as_str().into();
                quality.preview = *preview;
                quality.preview_lock = *preview;
                quality.device = true;
                quality.modes = model(modes.iter().map(|i| crate::ui::menu_item(i, &texts)).collect());
                let current = modes.iter().position(|i| i.current).map_or(-1, index);
                record.set_quality_mode(current);
                record.set_quality_range(match range {
                    capture::RangeChoice::Auto => 0,
                    capture::RangeChoice::Full => 1,
                    capture::RangeChoice::Limited => 2,
                });
            }
            QualitySource::Screen { name, height, fps } => {
                (quality.source_name, quality.source_number, quality.source_kind) = match name {
                    ShownName::Given(name) => (name.as_str().into(), 0, 0),
                    ShownName::ScreenNumber(n) => (Default::default(), i32::try_from(*n).unwrap_or(0), 0),
                    ShownName::Screen => (Default::default(), 0, 1),
                    ShownName::Window => (Default::default(), 0, 2),
                };
                quality.resolutions = model(
                    rows.resolutions
                        .iter()
                        .map(|choice| {
                            plain(match choice {
                                None if *height == 0 => texts.get_native(),
                                None => texts.invoke_native_height(height.to_string().into()),
                                Some(h) => format!("{h}p").into(),
                            })
                        })
                        .collect(),
                );
                quality.rates = model(
                    rows.rates
                        .iter()
                        .map(|choice| {
                            plain(match choice {
                                None if *fps == 0 => texts.get_native(),
                                None => texts.invoke_native_fps(fps.to_string().into()),
                                Some(f) => f.to_string().into(),
                            })
                        })
                        .collect(),
                );
                record.set_quality_resolution(index(rows.resolution));
                record.set_quality_fps(index(rows.rate));
            }
            QualitySource::None => {}
        }
        quality.codecs = model(
            rows.codecs
                .iter()
                .map(|e| MenuItem {
                    tag: match e.vendor {
                        record::encoders::Vendor::Software => texts.get_encoder_software(),
                        vendor => vendor_name(vendor).into(),
                    },
                    tag_kind: "rate".into(),
                    ..plain(codec_name(e.codec).into())
                })
                .collect(),
        );
        record.set_quality_codec(index(rows.codec));
        record.set_quality_auto(rows.auto);
        record.set_quality(quality);
        self.record_quality = Some(rows);
        self.request_redraw();
    }

    /// The rows for the source the recording would take now (`recording::video_choice`).
    fn quality_rows(&self) -> QualityRows {
        let settings = self.recording_settings();
        let table = self.recordings.encoders.table();
        let portal = settings.recording.source == settings::RecordSource::Screen
            && platform::screencast::ScreenCast::available();
        let screens = platform::capture::screens();
        let windows = match self.recordings.window {
            Some(_) => platform::capture::windows(),
            None => Vec::new(),
        };
        let choice = recording::video_choice(&settings.recording, &screens, self.recordings.window, &windows, portal);
        // A size not known yet (a portal source before it plays): the estimate takes 1080p.
        let screen_source = |name: ShownName, (width, height, fps): (u32, u32, u32)| {
            let (w, h) = if height == 0 { (1920, 1080) } else { (width, height) };
            let own = recording::screen_video(w, h, fps, record::pipeline::InputMemory::System);
            let out = recording::narrowed(own, settings.recording.resolution, settings.recording.fps);
            (QualitySource::Screen { name, height, fps }, (out.height, out.fps))
        };
        let (source, size) = match choice {
            None => (QualitySource::None, (1080, 60)),
            Some(VideoChoice::Device) => match self.quality_device(&settings) {
                Some((source, mode)) => {
                    let size = mode.map_or((1080, 60), |m| (m.height, m.fps_f64().round().max(1.0) as u32));
                    (source, size)
                }
                None => (QualitySource::None, (1080, 60)),
            },
            Some(VideoChoice::Screen(screen)) => {
                let name = screens
                    .iter()
                    .position(|s| s.path == screen.path)
                    .and_then(|i| recording::screen_names(&screens).into_iter().nth(i))
                    .unwrap_or(ShownName::Screen);
                screen_source(name, (screen.width, screen.height, screen.refresh_hz))
            }
            Some(VideoChoice::Window(window)) => {
                let fps = recording::window_fps(&window, &screens);
                screen_source(recording::window_name(&window), (window.width, window.height, fps))
            }
            Some(VideoChoice::Portal) => {
                let (name, (width, height)) = self
                    .portal_source(crate::panel_common::Panel::Record)
                    .unwrap_or((ShownName::Screen, (0, 0)));
                screen_source(name, (width, height, 0))
            }
        };
        record_panel::quality_rows(source, &settings.recording, size, &table)
    }

    /// The device the recording takes (the chosen one, or the preview's) and the mode it records
    /// in; None when it is not listed.
    fn quality_device(&self, settings: &settings::Settings) -> Option<(QualitySource, Option<capture::Mode>)> {
        let preview = &self.router.facts().preview;
        let previews = preview.device().or_else(|| preview.resting_device());
        let device = if settings.recording.device.is_empty() {
            previews?
        } else {
            capture::device::find(&settings.recording.device, preview.devices())?
        };
        let preview_s = previews.is_some_and(|p| p.id == device.id);
        Some(record_panel::device_quality(device, preview_s, settings))
    }

    pub(super) fn record_quality_ui(&mut self, ui: QualityUi) {
        let Some(rows) = self.record_quality.clone() else {
            return;
        };
        if self.recordings.machine.is_idle() {
            self.apply_quality(&rows, ui);
        }
        // A refused or changed choice: the rows again (a select marks the row picked itself).
        self.record_quality = None;
        self.show_record_quality();
        self.show_record_devices();
    }

    fn apply_quality(&mut self, rows: &QualityRows, ui: QualityUi) {
        match ui {
            QualityUi::Mode(index) => {
                let QualitySource::Device {
                    id,
                    name,
                    preview: false,
                    modes,
                    ..
                } = &rows.source
                else {
                    return;
                };
                if let Some(crate::features::preview::logic::Pick::Mode(choice)) =
                    modes.get(index).and_then(|i| i.pick.as_ref())
                {
                    log::info!("recording: {id} records in {choice}");
                    self.store
                        .update(|s| s.touch_device(id, name).record_mode = choice.to_string());
                }
            }
            QualityUi::Range(index) => {
                let QualitySource::Device {
                    id,
                    name,
                    preview: false,
                    ..
                } = &rows.source
                else {
                    return;
                };
                let range = match index {
                    1 => settings::ColorRange::Full,
                    2 => settings::ColorRange::Limited,
                    _ => settings::ColorRange::Auto,
                };
                self.store.update(|s| s.touch_device(id, name).record_range = range);
            }
            QualityUi::Resolution(index) => {
                if let Some(&choice) = rows.resolutions.get(index) {
                    self.store.update(|s| s.recording.resolution = choice);
                }
            }
            QualityUi::Fps(index) => {
                if let Some(&choice) = rows.rates.get(index) {
                    self.store.update(|s| s.recording.fps = choice);
                }
            }
            QualityUi::Codec(index) => {
                if let Some(encoder) = rows.codecs.get(index) {
                    let codec = match encoder.codec {
                        record::encoders::Codec::H264 => settings::RecordCodec::H264,
                        record::encoders::Codec::Hevc => settings::RecordCodec::Hevc,
                        record::encoders::Codec::Av1 => settings::RecordCodec::Av1,
                    };
                    self.store.update(|s| s.recording.codec = codec);
                }
            }
            QualityUi::Auto(on) => {
                let bitrate = (!on).then(|| record_panel::manual_from_auto(rows.kbps));
                self.store.update(|s| s.recording.bitrate = bitrate);
            }
            QualityUi::Mbps(text) => {
                if !rows.auto
                    && let Some(mbps) = crate::panel_common::typed_mbps(&text, settings::RECORD_BITRATE_MBPS)
                {
                    self.store.update(|s| s.recording.bitrate = Some(mbps));
                }
            }
        }
    }
}

fn model(items: Vec<MenuItem>) -> slint::ModelRc<MenuItem> {
    slint::ModelRc::new(slint::VecModel::from(items))
}

fn plain(text: slint::SharedString) -> MenuItem {
    MenuItem {
        text,
        ..MenuItem::default()
    }
}

/// A format as Codec names it (FR-025).
fn codec_name(codec: record::encoders::Codec) -> &'static str {
    match codec {
        record::encoders::Codec::H264 => "H.264",
        record::encoders::Codec::Hevc => "HEVC",
        record::encoders::Codec::Av1 => "AV1",
    }
}

/// A hardware encoder's tag (FR-025).
fn vendor_name(vendor: record::encoders::Vendor) -> &'static str {
    match vendor {
        record::encoders::Vendor::Nvidia => "NVIDIA",
        record::encoders::Vendor::Amd => "AMD",
        record::encoders::Vendor::Intel => "Intel",
        record::encoders::Vendor::Software => "Software",
    }
}

/// Wires the Quality category's callbacks.
pub(super) fn init(record: &Record<'_>, send: &(impl Fn(super::UserEvent) + Clone + 'static)) {
    use super::UserEvent::RecordQuality as Q;
    let index = |i: i32| usize::try_from(i).ok();
    let on = send.clone();
    record.on_quality_mode_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Mode(i)))));
    let on = send.clone();
    record.on_quality_range_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Range(i)))));
    let on = send.clone();
    record.on_quality_resolution_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Resolution(i)))));
    let on = send.clone();
    record.on_quality_fps_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Fps(i)))));
    let on = send.clone();
    record.on_quality_codec_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Codec(i)))));
    let on = send.clone();
    record.on_quality_auto_toggled(move |on_| on(Q(QualityUi::Auto(on_))));
    let on = send.clone();
    record.on_quality_mbps_typed(move |text| on(Q(QualityUi::Mbps(text.into()))));
}
