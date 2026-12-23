//! The Record panel's Quality category (recording T059, FR-023–FR-026): the source, a device's
//! Mode and Color range (the preview's locked to the preview's, another remembered per device), a
//! screen's or window's Resolution and FPS, the Codec from the encoder table and the Bitrate with
//! its estimate. Every choice is saved and refused while recording (FR-004). The rows come from
//! app/src/record_panel.rs; they are built while the category shows. The callbacks are bound with
//! the Stream panel's (`panels::ui::bind_shared`), Mode, Color range and Codec in `init`.

use slint::Global;

use super::App;
use crate::features::recording::logic::{self as recording, ShownName, VideoChoice};
use crate::panels::quality::{PanelRows, QualityRows, QualitySource, QualityUi};
use crate::panels::{self, Panel};
use crate::record_panel::{self, SourceQuality};
use crate::ui::{MenuItem, Record, RecordCategory, RecordQuality, Texts};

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
        let PanelRows::Record {
            modes,
            range,
            codecs,
            codec,
            gb_per_hour,
        } = &rows.panel
        else {
            return;
        };
        let record = Record::get(&self.ui.app);
        let texts = Texts::get(&self.ui.app);
        let index = |i: usize| i32::try_from(i).unwrap_or(0);
        let (source_name, source_number, source_kind) = panels::ui::source_name(&rows.source);
        let mut quality = RecordQuality {
            source_name,
            source_number,
            source_kind,
            mbps: panels::quality::mbps_text(rows.kbps).into(),
            estimate: format!("{gb_per_hour:.1}").into(),
            ..RecordQuality::default()
        };
        match &rows.source {
            QualitySource::Device { preview, .. } => {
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
            QualitySource::Screen { height, fps, .. } => {
                let rate_text = rows.source.rate_text();
                quality.resolutions = model(
                    rows.resolutions
                        .iter()
                        .map(|choice| {
                            plain(match choice {
                                None => panels::ui::native_height(&texts, *height),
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
                                None => panels::ui::native_fps(&texts, *fps, &rate_text),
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
            codecs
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
        record.set_quality_codec(index(*codec));
        record.set_quality_auto(rows.auto);
        record.set_quality(quality);
        self.record_quality = Some(rows);
        self.request_redraw();
    }

    /// The rows for the source the recording would take now (`recording::video_choice`).
    fn quality_rows(&self) -> QualityRows {
        let settings = self.recording_settings();
        let table = self.recording().table.clone();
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
            let source = QualitySource::Screen {
                name,
                width,
                height,
                fps,
            };
            (source.into(), (out.height, out.fps))
        };
        let (source, size): (SourceQuality, _) = match choice {
            None => (QualitySource::None.into(), (1080, 60)),
            Some(VideoChoice::Device) => match self.quality_device(&settings) {
                Some(quality) => {
                    let size = match &quality.source {
                        QualitySource::Device { mode: Some(m), .. } => (m.height, m.fps_f64().round().max(1.0) as u32),
                        _ => (1080, 60),
                    };
                    (quality, size)
                }
                None => (QualitySource::None.into(), (1080, 60)),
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
                let (name, (width, height)) = self.portal_source(Panel::Record).unwrap_or((ShownName::Screen, (0, 0)));
                screen_source(name, (width, height, 0))
            }
        };
        record_panel::quality_rows(source, &settings.recording, size, &table)
    }

    /// The device the recording takes (the chosen one, or the preview's) with the mode it records
    /// in; None when it is not listed.
    fn quality_device(&self, settings: &settings::Settings) -> Option<SourceQuality> {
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
        if self.recording().is_idle() {
            self.apply_quality(&rows, ui);
        }
        // A refused or changed choice: the rows again (a select marks the row picked itself).
        self.record_quality = None;
        self.show_record_quality();
        self.show_record_devices();
    }

    fn apply_quality(&mut self, rows: &QualityRows, ui: QualityUi) {
        let PanelRows::Record { modes, codecs, .. } = &rows.panel else {
            return;
        };
        match ui {
            QualityUi::Mode(index) => {
                let QualitySource::Device {
                    id,
                    name,
                    preview: false,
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
                if let Some(encoder) = codecs.get(index) {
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
                    && let Some(mbps) = crate::panels::quality::typed_mbps(&text, settings::RECORD_BITRATE_MBPS)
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

/// Wires the Quality category's callbacks only the Record panel has: Mode, Color range and Codec.
pub(super) fn init(record: &Record<'_>, send: &(impl Fn(super::UserEvent) + Clone + 'static)) {
    use super::UserEvent::RecordQuality as Q;
    let index = |i: i32| usize::try_from(i).ok();
    let on = send.clone();
    record.on_quality_mode_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Mode(i)))));
    let on = send.clone();
    record.on_quality_range_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Range(i)))));
    let on = send.clone();
    record.on_quality_codec_picked(move |i| index(i).into_iter().for_each(|i| on(Q(QualityUi::Codec(i)))));
}
