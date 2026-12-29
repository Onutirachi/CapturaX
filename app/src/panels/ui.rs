//! The Slint side the Record and Stream panels share (hygiene B3): their globals `Record` and
//! `Stream` have the same Audio, Quality and source tab callbacks and rows, but Slint globals
//! cannot share an interface, so one macro binds the callbacks on either, and the rows both show
//! are made here once.

use slint::{Model, ModelRc, SharedString, VecModel};

use super::DeviceRow;
use super::audio::{self, AppRow, AudioRows, KnownState, SourceRow};
use super::quality::{QualitySource, Reduced};
use crate::features::recording::logic::ShownName;
use crate::ui::{AudioSheetRow, MenuItem, RecordAudioSource, RecordDevice, Texts};

/// Binds the callbacks the Record and Stream panels share on the panel's global (`Record` or
/// `Stream`, named by `$panel`, which is also its [`super::Panel`]): the Audio category's, the
/// Quality category's Resolution, FPS and Bitrate, and the source tabs' cards and cast. Each
/// callback only builds an event: `audio`, `quality` and `tabs` turn the panel's
/// [`super::audio::AudioUi`], [`super::quality::QualityUi`] and source tabs' `TabsUi` into the
/// app's event, and `send` sends it (FR-009 of code structure: a moved source row is moved in the
/// shown list by whoever handles the event, [`move_shown_source`]).
macro_rules! bind_shared {
    ($panel:ident, $app:expr, $send:expr, audio: $audio:expr, quality: $quality:expr, tabs: $tabs:expr $(,)?) => {{
        use slint::Global as _;
        use $crate::features::source_tabs::ui::TabsUi;
        use $crate::panels::Panel;
        use $crate::panels::audio::AudioUi;
        use $crate::panels::quality::QualityUi;
        let app = $app;
        let global = $crate::ui::$panel::get(app);
        let send = $send;
        let (audio, quality, tabs) = ($audio, $quality, $tabs);
        let index = |value: i32| usize::try_from(value).ok();
        let volume = |value: i32| u8::try_from(value.clamp(0, 100)).unwrap_or(100);
        // Audio.
        let on = send.clone();
        global.on_system_toggled(move |on_| on(audio(AudioUi::System(on_))));
        let on = send.clone();
        global.on_system_volume_changed(move |value| on(audio(AudioUi::SystemVolume(volume(value)))));
        let on = send.clone();
        global.on_source_volume_changed(move |i, value| {
            if let Some(i) = index(i) {
                on(audio(AudioUi::Volume(i, volume(value))));
            }
        });
        let on = send.clone();
        global.on_source_removed(move |i| index(i).into_iter().for_each(|i| on(audio(AudioUi::Remove(i)))));
        let on = send.clone();
        global.on_source_moved(move |from, to| {
            if let (Some(from), Some(to)) = (index(from), index(to)) {
                on(audio(AudioUi::Move(from, to)));
            }
        });
        let on = send.clone();
        global.on_input_added(move |i| index(i).into_iter().for_each(|i| on(audio(AudioUi::AddInput(i)))));
        let on = send.clone();
        global.on_app_added(move |i| index(i).into_iter().for_each(|i| on(audio(AudioUi::AddApp(i)))));
        let on = send.clone();
        global.on_app_typed(move |text| on(audio(AudioUi::TypedApp(text.into()))));
        let on = send.clone();
        global.on_app_browse(move || on(audio(AudioUi::Browse)));
        let on = send.clone();
        global.on_app_switched(move |i, on_| {
            if let Some(i) = index(i) {
                on(audio(AudioUi::InSystem(i, on_)));
            }
        });
        let on = send.clone();
        global.on_app_excluded(move |text| on(audio(AudioUi::ExcludedApp(text.into()))));
        // Quality.
        let on = send.clone();
        global.on_quality_resolution_picked(move |i| {
            index(i).into_iter().for_each(|i| on(quality(QualityUi::Resolution(i))))
        });
        let on = send.clone();
        global.on_quality_fps_picked(move |i| index(i).into_iter().for_each(|i| on(quality(QualityUi::Fps(i)))));
        let on = send.clone();
        global.on_quality_auto_toggled(move |on_| on(quality(QualityUi::Auto(on_))));
        let on = send.clone();
        global.on_quality_mbps_typed(move |text| on(quality(QualityUi::Mbps(text.into()))));
        // The source tabs.
        let on = send.clone();
        global.on_screen_picked(move |i| {
            index(i)
                .into_iter()
                .for_each(|i| on(tabs(TabsUi::Screen(Panel::$panel, i))))
        });
        let on = send.clone();
        global.on_window_picked(move |i| {
            index(i)
                .into_iter()
                .for_each(|i| on(tabs(TabsUi::Window(Panel::$panel, i))))
        });
        let on = send.clone();
        global.on_title_bar_toggled(move |on_| on(tabs(TabsUi::TitleBar(Panel::$panel, on_))));
        let on = send.clone();
        global.on_cast_choose(move || on(tabs(TabsUi::Choose(Panel::$panel))));
        global.on_cast_picked(move || send(tabs(TabsUi::CastPicked(Panel::$panel))));
    }};
}
pub(crate) use bind_shared;

/// The Devices tab's model: each row as the toolbar's device menu shows it, the chosen one
/// checked, with its **Preview** tag.
pub fn device_model(rows: &[DeviceRow], texts: &Texts) -> ModelRc<RecordDevice> {
    let model: Vec<RecordDevice> = rows
        .iter()
        .map(|row| RecordDevice {
            item: MenuItem {
                checked: row.item.current,
                ..crate::features::preview::ui::menu_item(&row.item, texts)
            },
            preview: row.preview,
        })
        .collect();
    ModelRc::new(VecModel::from(model))
}

/// A source row of either panel's Audio list, an app with its icon or letter.
pub fn audio_source_row(apps: &crate::services::apps::Apps, s: &SourceRow) -> RecordAudioSource {
    let app = s.kind == settings::AudioSourceKind::App;
    RecordAudioSource {
        name: s.name.as_str().into(),
        app,
        icon: if app { apps.image(&s.id) } else { Default::default() },
        // Shown when the app has no icon of its own.
        letter: if app {
            audio::initial(&s.name).into()
        } else {
            Default::default()
        },
        volume: i32::from(s.volume),
        track: i32::try_from(s.track).unwrap_or(0),
    }
}

/// A row of either panel's Add app and Choose apps sheets.
pub fn app_sheet_row(apps: &crate::services::apps::Apps, r: &AppRow) -> AudioSheetRow {
    AudioSheetRow {
        name: r.app.name.as_str().into(),
        input: false,
        icon: apps.image(&r.app.key),
        letter: audio::initial(&r.app.name).into(),
        state: match r.state {
            KnownState::Playing => "playing",
            KnownState::Open => "open",
            KnownState::Closed => "closed",
        }
        .into(),
        added: r.own_track,
        in_system: r.in_system,
    }
}

/// The **Add device** sheet's rows: every input, those in the list checked.
pub fn input_sheet_rows(rows: &AudioRows) -> Vec<AudioSheetRow> {
    rows.inputs
        .iter()
        .map(|r| AudioSheetRow {
            name: r.input.name.as_str().into(),
            input: true,
            added: r.listed,
            ..Default::default()
        })
        .collect()
}

/// The Quality category's source as the panel names it: the name, the screen number and the kind
/// (0 named, 1 "Screen", 2 "Window", -1 none; "Screen N", "Screen" and "Window" are translated in
/// Slint).
pub fn source_name(source: &QualitySource) -> (SharedString, i32, i32) {
    match source {
        QualitySource::Device { name, .. }
        | QualitySource::Screen {
            name: ShownName::Given(name),
            ..
        } => (name.as_str().into(), 0, 0),
        QualitySource::Screen {
            name: ShownName::ScreenNumber(n),
            ..
        } => (SharedString::default(), i32::try_from(*n).unwrap_or(0), 0),
        QualitySource::Screen {
            name: ShownName::Screen,
            ..
        } => (SharedString::default(), 0, 1),
        QualitySource::Screen {
            name: ShownName::Window,
            ..
        } => (SharedString::default(), 0, 2),
        QualitySource::None => (SharedString::default(), 0, -1),
    }
}

/// "~60 FPS: limit of Windows 11 23H2 and earlier" when `capped` (compatibility FR-030), else empty.
pub fn capped_text(texts: &Texts, capped: bool) -> SharedString {
    if capped {
        texts.get_capture_capped()
    } else {
        SharedString::default()
    }
}

/// "Video reduced to 4096 × 1152: H.264 limit" (compatibility FR-030).
pub fn reduced_text(texts: &Texts, reduced: &Reduced) -> SharedString {
    let (size, codec) = reduced.texts();
    texts.invoke_video_reduced(size.into(), codec.into())
}

/// A screen's or window's first Resolution item: "Native (1080p)", or "Native" while its size is
/// not known (0).
pub fn native_height(texts: &Texts, height: u32) -> SharedString {
    if height == 0 {
        texts.get_native()
    } else {
        texts.invoke_native_height(height.to_string().into())
    }
}

/// A screen's or window's first FPS item: "Native (144)", or "Native" while its rate is not
/// known (0).
pub fn native_fps(texts: &Texts, fps: u32, rate_text: &str) -> SharedString {
    if fps == 0 {
        texts.get_native()
    } else {
        texts.invoke_native_fps(rate_text.into())
    }
}

/// Moves a row of the shown source list at once, before the move is saved, so the dropped row
/// stays where it was dropped (the UI's drag state ends in the same call). The track numbers stay
/// with the places.
pub fn move_shown_source(model: &ModelRc<RecordAudioSource>, from: usize, to: usize) {
    let Some(rows) = model.as_any().downcast_ref::<VecModel<RecordAudioSource>>() else {
        return;
    };
    let mut list: Vec<RecordAudioSource> = rows.iter().collect();
    if from >= list.len() || to >= list.len() || from == to {
        return;
    }
    let tracks: Vec<i32> = list.iter().map(|row| row.track).collect();
    let row = list.remove(from);
    list.insert(to, row);
    for (index, (row, track)) in list.into_iter().zip(tracks).enumerate() {
        rows.set_row_data(index, RecordAudioSource { track, ..row });
    }
}
