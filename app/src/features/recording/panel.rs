//! The Record panel's side of the recording's executor (recording T029, T053, T059; code structure
//! T036): what the logic's rows become in the panel (the Devices tab, the Audio category and its
//! sheets, the Quality category, the Title bar switch), and what the panel's rows need of the system
//! (the screens and windows while Quality shows, the known apps, a typed or picked executable's
//! name). The rows are decided in [`super::logic::panel`].

use slint::{ComponentHandle as _, Global as _};

use super::logic::{AppTarget, Event, Listed};
use crate::features::Shared;
use crate::panels::audio::AudioRows;
use crate::panels::quality::{PanelRows, QualityRows, QualitySource};
use crate::panels::{self, Panel};
use crate::ui::{MenuItem, Record, RecordCategory, RecordQuality, RecordSheet, Texts};

/// The Devices tab's rows (FR-007).
pub fn show_devices(rows: &[panels::DeviceRow], shared: &Shared<'_>) {
    let texts = Texts::get(&shared.ui.app);
    Record::get(&shared.ui.app).set_devices(panels::ui::device_model(rows, &texts));
    shared.request_redraw();
}

/// The known apps of the list in effect `r`, with whether an icon changed since the Record panel
/// last showed its rows.
pub fn list_audio(r: &settings::Recording, shared: &mut Shared<'_>) -> Event {
    let scale = shared.ui.app.window().scale_factor();
    let known = shared.apps.known(Panel::Record, r, scale);
    let stale = shared.apps.take_stale(Panel::Record);
    Event::KnownApps {
        known,
        stale,
        app_sound: platform::audio::app_sound(),
    }
}

/// The Audio category's rows and sheets (FR-016, FR-017).
pub fn show_audio(rows: &AudioRows, shared: &Shared<'_>) {
    let record = Record::get(&shared.ui.app);
    record.set_system(rows.system);
    record.set_system_volume(i32::from(rows.system_volume));
    record.set_system_track(rows.system_track.map_or(0, |track| i32::try_from(track).unwrap_or(0)));
    record.set_excluded(rows.excluded.as_str().into());
    record.set_sources_full(rows.full);
    record.set_no_inputs(rows.inputs.is_empty());
    record.set_app_sound(rows.app_sound);
    crate::ui::sync_rows(
        &record.get_audio_sources(),
        rows.sources
            .iter()
            .map(|s| panels::ui::audio_source_row(shared.apps, s))
            .collect(),
        |m| record.set_audio_sources(m),
    );
    crate::ui::sync_rows(&record.get_input_rows(), panels::ui::input_sheet_rows(rows), |m| {
        record.set_input_rows(m)
    });
    crate::ui::sync_rows(
        &record.get_app_rows(),
        rows.apps
            .iter()
            .map(|r| panels::ui::app_sheet_row(shared.apps, r))
            .collect(),
        |m| record.set_app_rows(m),
    );
    shared.request_redraw();
}

/// Moves a row of the shown Audio list at once (FR-009: the callback only tells it).
pub fn move_shown(from: usize, to: usize, shared: &Shared<'_>) {
    panels::ui::move_shown_source(&Record::get(&shared.ui.app).get_audio_sources(), from, to);
}

/// What the Quality category needs while it shows (the panel open on it); None otherwise, so
/// nothing is read.
pub fn list_screens(windows: bool, portal: bool, shared: &Shared<'_>) -> Event {
    let shows =
        shared.ui.app.get_record_open() && Record::get(&shared.ui.app).get_category() == RecordCategory::Quality;
    if !shows {
        return Event::Screens(None);
    }
    Event::Screens(Some(Listed {
        screens: platform::capture::screens(),
        windows: if windows {
            platform::capture::windows()
        } else {
            Vec::new()
        },
        portal: portal && platform::screencast::ScreenCast::available(),
        capped: platform::capture::rate_capped(),
    }))
}

/// The app a typed or picked executable names, added or excluded as `target` says: the sheet that
/// opened the dialog is read now (Choose apps excludes, Add app adds).
pub fn resolve_app(text: &str, target: AppTarget, shared: &Shared<'_>) -> Event {
    let exclude = match target {
        AppTarget::Add => false,
        AppTarget::Exclude => true,
        AppTarget::Sheet => Record::get(&shared.ui.app).get_sheet() == RecordSheet::Choose,
    };
    Event::AppResolved {
        app: crate::services::apps::typed_app(text),
        exclude,
    }
}

/// The Quality category's rows (FR-023 to FR-026).
pub fn show_quality(rows: &QualityRows, shared: &Shared<'_>) {
    let PanelRows::Record {
        modes,
        color,
        streamed,
        codecs,
        codec,
        gb_per_hour,
    } = &rows.panel
    else {
        return;
    };
    let record = Record::get(&shared.ui.app);
    let texts = Texts::get(&shared.ui.app);
    let index = |i: usize| i32::try_from(i).unwrap_or(0);
    let (source_name, source_number, source_kind) = panels::ui::source_name(&rows.source);
    let mut quality = RecordQuality {
        source_name,
        source_number,
        source_kind,
        mbps: panels::quality::mbps_text(rows.kbps).into(),
        estimate: format!("{gb_per_hour:.1}").into(),
        warning: rows
            .reduced
            .map(|reduced| panels::ui::reduced_text(&texts, &reduced))
            .unwrap_or_default(),
        rate_warning: panels::ui::capped_text(&texts, rows.capped),
        ..RecordQuality::default()
    };
    match &rows.source {
        QualitySource::Device { preview, .. } => {
            quality.preview = *preview;
            quality.preview_lock = *preview;
            quality.live_lock = *streamed;
            quality.device = true;
            quality.modes = model(
                modes
                    .iter()
                    .map(|i| crate::features::preview::ui::menu_item(i, &texts))
                    .collect(),
            );
            let current = modes.iter().position(|i| i.current).map_or(-1, index);
            record.set_quality_mode(current);
            record.set_quality_standard(crate::features::preview::ui::standard_index(color.standard));
            record.set_quality_range(match color.range {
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
                ..plain(panels::quality::codec_name(e.codec).into())
            })
            .collect(),
    );
    record.set_quality_codec(index(*codec));
    record.set_quality_auto(rows.auto);
    record.set_quality(quality);
    shared.request_redraw();
}

/// The Title bar switch (FR-009).
pub fn show_title_bar(on: bool, shared: &Shared<'_>) {
    Record::get(&shared.ui.app).set_title_bar(on);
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

/// A hardware encoder's tag (FR-025).
fn vendor_name(vendor: record::encoders::Vendor) -> &'static str {
    match vendor {
        record::encoders::Vendor::Nvidia => "NVIDIA",
        record::encoders::Vendor::Amd => "AMD",
        record::encoders::Vendor::Intel => "Intel",
        record::encoders::Vendor::Software => "Software",
    }
}
