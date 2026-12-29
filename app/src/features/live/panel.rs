//! The Stream panel's side of the live's executor (direct link T031–T033; code structure T038):
//! what the logic's rows become in the panel (the Devices tab, the Audio category and its sheets,
//! the Quality category, the Title bar switch), and what the panel's rows need of the system (the
//! screens and windows and the device's session while Quality shows, the known apps, a typed or
//! picked executable's name). The rows are decided in [`super::logic::panel`].

use slint::{ComponentHandle as _, Global as _};

use super::logic::{Event, Listed, panel::Opened};
use crate::features::Shared;
use crate::features::recording::logic::AppTarget;
use crate::panels::audio::AudioRows;
use crate::panels::quality::{PanelRows, QualityRows, QualitySource};
use crate::panels::{self, Panel};
use crate::services::sources::Consumer;
use crate::ui::{MenuItem, RecordSheet, Stream, StreamCategory, Texts};

/// The Devices tab's rows (FR-007).
pub fn show_devices(rows: &[panels::DeviceRow], shared: &Shared<'_>) {
    let texts = Texts::get(&shared.ui.app);
    Stream::get(&shared.ui.app).set_devices(panels::ui::device_model(rows, &texts));
    shared.request_redraw();
}

/// The known apps of the list in effect `r`, with whether an icon changed since the Stream panel
/// last showed its rows.
pub fn list_audio(r: &settings::Recording, shared: &mut Shared<'_>) -> Event {
    let scale = shared.ui.app.window().scale_factor();
    let known = shared.apps.known(Panel::Stream, r, scale);
    let stale = shared.apps.take_stale(Panel::Stream);
    Event::KnownApps {
        known,
        stale,
        app_sound: platform::audio::app_sound(),
    }
}

/// The Audio category's rows and sheets (FR-009).
pub fn show_audio(rows: &AudioRows, shared: &Shared<'_>) {
    let stream = Stream::get(&shared.ui.app);
    stream.set_system(rows.system);
    stream.set_system_volume(i32::from(rows.system_volume));
    stream.set_excluded(rows.excluded.as_str().into());
    stream.set_sources_full(rows.full);
    stream.set_no_inputs(rows.inputs.is_empty());
    stream.set_app_sound(rows.app_sound);
    crate::ui::sync_rows(
        &stream.get_audio_sources(),
        rows.sources
            .iter()
            .map(|s| panels::ui::audio_source_row(shared.apps, s))
            .collect(),
        |m| stream.set_audio_sources(m),
    );
    crate::ui::sync_rows(
        &stream.get_app_rows(),
        rows.apps
            .iter()
            .map(|r| panels::ui::app_sheet_row(shared.apps, r))
            .collect(),
        |m| stream.set_app_rows(m),
    );
    crate::ui::sync_rows(&stream.get_input_rows(), panels::ui::input_sheet_rows(rows), |m| {
        stream.set_input_rows(m);
    });
    shared.request_redraw();
}

/// Moves a row of the shown Audio list at once (FR-009 of code structure: the callback only tells
/// it).
pub fn move_shown(from: usize, to: usize, shared: &Shared<'_>) {
    panels::ui::move_shown_source(&Stream::get(&shared.ui.app).get_audio_sources(), from, to);
}

/// What the Quality category needs while it shows (the panel open on it); None otherwise, so
/// nothing is read. `device`: the live's device, whose session in the capture hub is read.
pub fn list_screens(windows: bool, portal: bool, device: Option<&str>, shared: &Shared<'_>) -> Event {
    let shows =
        shared.ui.app.get_stream_open() && Stream::get(&shared.ui.app).get_category() == StreamCategory::Quality;
    if !shows {
        return Event::Screens(None);
    }
    let device = device.and_then(|id| {
        let (mode, _) = shared.sources.opened_in(id)?;
        Some(Opened {
            id: id.to_owned(),
            mode,
            alone: shared.sources.alone(id, Consumer::Live),
        })
    });
    Event::Screens(Some(Listed {
        screens: platform::capture::screens(),
        windows: if windows {
            platform::capture::windows()
        } else {
            Vec::new()
        },
        portal: portal && platform::screencast::ScreenCast::available(),
        capped: platform::capture::rate_capped(),
        device,
    }))
}

/// The app a typed or picked executable names, added or excluded as `target` says: the sheet that
/// opened the dialog is read now (Choose apps excludes, Add app adds).
pub fn resolve_app(text: &str, target: AppTarget, shared: &Shared<'_>) -> Event {
    let exclude = match target {
        AppTarget::Add => false,
        AppTarget::Exclude => true,
        AppTarget::Sheet => Stream::get(&shared.ui.app).get_sheet() == RecordSheet::Choose,
    };
    Event::AppResolved {
        app: crate::services::apps::typed_app(text),
        exclude,
    }
}

/// The Quality category's rows (FR-010): the source with the Preview tag on a preview's device,
/// Resolution and FPS from it, the Bitrate and its "≈ X Mbps/viewer".
pub fn show_quality(rows: &QualityRows, shared: &Shared<'_>) {
    let stream = Stream::get(&shared.ui.app);
    let texts = Texts::get(&shared.ui.app);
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
    stream.set_quality_warning(
        rows.reduced
            .map(|reduced| panels::ui::reduced_text(&texts, &reduced))
            .unwrap_or_default(),
    );
    stream.set_quality_rate_warning(panels::ui::capped_text(&texts, rows.capped));
    stream.set_quality_rates(slint::ModelRc::new(slint::VecModel::from(rates)));
    stream.set_quality_rate(index(rows.rate));
    stream.set_quality_auto(rows.auto);
    stream.set_quality_mbps(panels::quality::mbps_text(rows.kbps).into());
    stream.set_quality_per_viewer(format!("{per_viewer:.1}").into());
    shared.request_redraw();
}

/// The Title bar switch (FR-007).
pub fn show_title_bar(on: bool, shared: &Shared<'_>) {
    Stream::get(&shared.ui.app).set_title_bar(on);
}
