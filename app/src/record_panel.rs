//! The Record panel's models (recording plan "App"): what its rows show, built from the app's state
//! and the settings, without Slint; app.rs turns them into the panel's models.

use capture::Device;
use platform::apps::{App, AppState};
use platform::capture::Rgba;
use settings::{AudioSource, AudioSourceKind, RECORD_SOURCES_LIMIT, Recording, Settings};

use crate::features::preview::logic::{self as preview, Item};
pub use crate::panel_common::{DeviceRow, device_choice};
use crate::recording::{self, ShownName};

/// The **Devices** tab's rows: every listed device with the mode it will record in. The preview's
/// device records in the preview's mode (FR-024): its stored choice, as the preview opens it;
/// another device in its own record mode (`recording::device_open_choice`). The chosen device is
/// the recorded one while recording, else `recording.device`, or the preview's device when that
/// is empty; none while another source kind is chosen (a screen, or `window_picked` in this run)
/// or the chosen device is not listed. An empty list is the panel's "No devices" state.
pub fn device_rows(
    devices: &[Device],
    preview: Option<&str>,
    recorded: Option<&str>,
    window_picked: bool,
    settings: &Settings,
) -> Vec<DeviceRow> {
    let chosen = recorded.or_else(|| {
        if window_picked {
            None
        } else {
            crate::panel_common::chosen_device(settings.recording.source, &settings.recording.device, preview)
        }
    });
    crate::panel_common::device_rows(devices, preview, chosen, |device, previews| {
        crate::recording::device_open_choice(settings.device(&device.id), previews).0
    })
}

/// An audio input of the computer, as **Add device** lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputChoice {
    pub id: String,
    pub name: String,
}

/// The Audio category (FR-016, FR-017): System, the sources the user added and what the **Add
/// device** and **Add app** sheets list.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioRows {
    /// System's switch and volume.
    pub system: bool,
    pub system_volume: u8,
    /// The apps left out of System, by name, joined ("Discord"); empty when none.
    pub excluded: String,
    /// System's track in the file (FR-016, FR-021): 2, none while off ("–"). The Mix is 1.
    pub system_track: Option<u32>,
    /// The added sources in list (track) order.
    pub sources: Vec<SourceRow>,
    /// The **Add device** sheet: every input of the computer in the system's order, those in the
    /// list marked (FR-017); nothing is added by itself (FR-018).
    pub inputs: Vec<InputRow>,
    /// The **Add app** sheet and Choose apps: the known apps (FR-017, FR-020).
    pub apps: Vec<AppRow>,
    /// 8 sources counting System: both buttons are disabled ("Up to 8 sources").
    pub full: bool,
}

/// An input of the **Add device** sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputRow {
    pub input: InputChoice,
    /// In the list already: its check shows, a click takes it out.
    pub listed: bool,
}

/// An app of the **Add app** sheet and of Choose apps (its icon found by key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRow {
    pub app: AppChoice,
    pub state: KnownState,
    /// In the list already: its check shows in Add app, a click takes it out; Choose apps tags it
    /// **Own track** with its switch off and disabled.
    pub own_track: bool,
    /// Choose apps' switch (FR-020): on when System records it (neither excluded nor with its own
    /// track).
    pub in_system: bool,
}

/// An app to add (FR-017), by its key (research R13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppChoice {
    pub key: String,
    pub name: String,
}

/// An added source's row: its name, its kind under it (an app with its icon, found by `id`), its
/// volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRow {
    /// The input's endpoint id or the app's key.
    pub id: String,
    pub name: String,
    pub kind: AudioSourceKind,
    pub volume: u8,
    /// Its track in the file ([`source_track`]).
    pub track: u32,
}

/// The Mix's track in the file (FR-021): always the first.
pub const MIX_TRACK: u32 = 1;

/// System's track in the file (FR-016, FR-021): 2 while on, none while off.
pub fn system_track(r: &Recording) -> Option<u32> {
    r.system.then_some(MIX_TRACK + 1)
}

/// The track in the file of the source at `index` of the list (FR-016, FR-021): after the Mix
/// and System (when on), in list order.
pub fn source_track(r: &Recording, index: usize) -> u32 {
    MIX_TRACK + u32::from(r.system) + 1 + u32::try_from(index).unwrap_or(u32::MAX - 3)
}

/// The Audio category's rows from the settings, the inputs present now and the known apps
/// ([`known_apps`]). A source shows the name it was added with, also while its input is absent or
/// its app closed.
pub fn audio_rows(inputs: &[InputChoice], known: &[KnownApp], settings: &Settings) -> AudioRows {
    list_rows(inputs, known, &settings.recording)
}

/// [`audio_rows`] of a list read as recording settings: the Record panel's, or the live's
/// (direct link FR-009, `stream_panel::audio_view`).
pub fn list_rows(inputs: &[InputChoice], known: &[KnownApp], r: &Recording) -> AudioRows {
    AudioRows {
        system: r.system,
        system_volume: r.system_volume.min(100),
        excluded: excluded_names(r),
        system_track: system_track(r),
        sources: r
            .sources
            .iter()
            .enumerate()
            .map(|(index, s)| SourceRow {
                id: s.id.clone(),
                name: s.name.clone(),
                kind: s.kind,
                volume: s.volume.min(100),
                track: source_track(r, index),
            })
            .collect(),
        inputs: inputs
            .iter()
            .map(|input| InputRow {
                input: input.clone(),
                listed: listed(r, AudioSourceKind::Input, &input.id),
            })
            .collect(),
        apps: known
            .iter()
            .map(|app| AppRow {
                app: AppChoice {
                    key: app.key.clone(),
                    name: app.name.clone(),
                },
                state: app.state,
                own_track: app.own_track,
                in_system: !app.own_track && !r.exclude.contains(&app.key),
            })
            .collect(),
        full: r.sources.len() >= RECORD_SOURCES_LIMIT,
    }
}

/// The app an executable name or path typed (or picked) in **Add app** or Choose apps names
/// (FR-017, FR-020): the file name, lowercase, without `.exe` as its key (research R13), named
/// by the key with a capital; None when no name is left.
pub fn typed_app(text: &str) -> Option<AppChoice> {
    let text = text.trim().trim_matches('"').trim();
    let file = text.rsplit(['/', '\\']).next().unwrap_or(text).trim();
    let lower = file.to_lowercase();
    let key = lower.strip_suffix(".exe").unwrap_or(&lower).trim();
    (!key.is_empty()).then(|| AppChoice {
        key: key.to_string(),
        name: key_name(key),
    })
}

/// The excluded apps' names: a known app's name, else [`key_name`].
fn excluded_names(r: &Recording) -> String {
    r.exclude
        .iter()
        .map(|key| {
            r.apps
                .iter()
                .find(|app| &app.key == key)
                .map_or_else(|| key_name(key), |app| app.name.clone())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The letter of an app's tile when it has no icon of its own (FR-016, FR-017): its name's first
/// letter or digit, as a capital; empty when the name has none.
pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map_or_else(String::new, |c| c.to_uppercase().collect())
}

/// The name of an app known by key only: the key with a capital first letter.
fn key_name(key: &str) -> String {
    let mut chars = key.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn listed(r: &Recording, kind: AudioSourceKind, id: &str) -> bool {
    crate::panel_common::listed(&r.sources, kind, id)
}

/// Adds an input at the end of the list (above **+ Add**) at 100 %; refused when it is listed
/// already or the list is full (FR-017).
pub fn add_input(r: &mut Recording, input: &InputChoice) -> bool {
    crate::panel_common::add_input(&mut r.sources, &input.id, &input.name)
}

/// Adds an app at the end of the list at 100 %, which takes it out of System (FR-019); refused
/// when it is listed already or the list is full (FR-017).
pub fn add_app(r: &mut Recording, app: &AppChoice) -> bool {
    if r.sources.len() >= RECORD_SOURCES_LIMIT || app.key.is_empty() || listed(r, AudioSourceKind::App, &app.key) {
        return false;
    }
    r.sources.push(AudioSource {
        kind: AudioSourceKind::App,
        id: app.key.clone(),
        name: app.name.clone(),
        volume: settings::DEFAULT_RECORD_VOLUME,
    });
    true
}

/// Takes a source out of the list by kind and id (a second click in an Add sheet, FR-017); false
/// when it is not listed.
pub fn remove_listed(r: &mut Recording, kind: AudioSourceKind, id: &str) -> bool {
    crate::panel_common::remove_listed(&mut r.sources, kind, id)
}

/// Removes the source at `index`; false past the end.
pub fn remove_source(r: &mut Recording, index: usize) -> bool {
    crate::panel_common::remove_source(&mut r.sources, index)
}

/// Choose apps' switch (FR-020): on takes the app's key out of `recording.exclude`, off puts it
/// in. Refused for an app with its own track (its switch is disabled). True when it changed.
pub fn set_in_system(r: &mut Recording, key: &str, on: bool) -> bool {
    if key.is_empty() || listed(r, AudioSourceKind::App, key) {
        return false;
    }
    let excluded = r.exclude.iter().any(|k| k == key);
    match (on, excluded) {
        (true, true) => r.exclude.retain(|k| k != key),
        (false, false) => r.exclude.push(key.to_string()),
        _ => return false,
    }
    true
}

/// An app typed or picked in Choose apps (FR-020): it joins the list switched off (its key in
/// `recording.exclude`), its name saved with the known apps when they do not have it. True when
/// the settings changed.
pub fn exclude_app(r: &mut Recording, app: &AppChoice) -> bool {
    if app.key.is_empty() {
        return false;
    }
    let mut changed = false;
    if !r.apps.iter().any(|known| known.key == app.key) {
        r.apps.push(settings::KnownApp {
            key: app.key.clone(),
            name: app.name.clone(),
        });
        changed = true;
    }
    if !listed(r, AudioSourceKind::App, &app.key) && !r.exclude.contains(&app.key) {
        r.exclude.push(app.key.clone());
        changed = true;
    }
    changed
}

/// The Audio list while a window is chosen (FR-018a): System and the sources as the user edits
/// them, never saved. The rest of the recording settings (Choose apps' exclusions, the known apps)
/// stay the saved ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowAudio {
    pub system: bool,
    pub system_volume: u8,
    pub sources: Vec<AudioSource>,
}

/// The list a window starts with (FR-018a): System off and the window's app as the only source at
/// 100 % (named `name`, else as saved, else by its key), whether it plays now or not. None when
/// the window's app is unknown (its key empty): the saved list stays.
pub fn window_audio(saved: &Recording, app_key: &str, name: Option<&str>) -> Option<WindowAudio> {
    if app_key.is_empty() {
        return None;
    }
    let name = name
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .or_else(|| {
            saved
                .apps
                .iter()
                .find(|app| app.key == app_key)
                .map(|app| app.name.clone())
        })
        .unwrap_or_else(|| key_name(app_key));
    Some(WindowAudio {
        system: false,
        system_volume: saved.system_volume,
        sources: vec![AudioSource {
            kind: AudioSourceKind::App,
            id: app_key.to_string(),
            name,
            volume: settings::DEFAULT_RECORD_VOLUME,
        }],
    })
}

/// The recording settings in effect: the saved ones, with a window's list in place of System and
/// the sources while a window is chosen (FR-018a).
pub fn audio_in_effect(saved: &Recording, window: Option<&WindowAudio>) -> Recording {
    let mut r = saved.clone();
    if let Some(window) = window {
        r.system = window.system;
        r.system_volume = window.system_volume;
        r.sources.clone_from(&window.sources);
    }
    r
}

/// Applies an Audio change (`edit`) to the list in effect: the saved settings, or while a window is
/// chosen its list (System and the sources; the exclusions and known apps still saved).
pub fn edit_audio(saved: &mut Recording, window: Option<&mut WindowAudio>, edit: impl FnOnce(&mut Recording)) {
    let Some(window) = window else {
        edit(saved);
        return;
    };
    let mut r = audio_in_effect(saved, Some(window));
    edit(&mut r);
    window.system = r.system;
    window.system_volume = r.system_volume;
    window.sources = r.sources;
    saved.exclude = r.exclude;
    saved.apps = r.apps;
}

/// Moves the source at `from` to `to` in the list, and so its track (FR-016: dragged by its grip,
/// or Alt+Up/Alt+Down); the sources between shift by one. False when either is past the end or
/// they are the same.
pub fn move_source(r: &mut Recording, from: usize, to: usize) -> bool {
    crate::panel_common::move_source(&mut r.sources, from, to)
}

/// Where a known app is (data-model.md "Known app"); the order of the Choose apps list (FR-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum KnownState {
    Playing,
    Open,
    /// Not running: seen playing before, excluded, or with its own source.
    Closed,
}

/// An app of the Choose apps list (data-model.md "Known app", FR-020).
#[derive(Debug, Clone, PartialEq)]
pub struct KnownApp {
    /// The executable name, lowercase, without `.exe` (research R13).
    pub key: String,
    pub name: String,
    pub icon: Option<Rgba>,
    pub state: KnownState,
    /// An `App` entry of `recording.sources` has the key: its switch is off and disabled.
    pub own_track: bool,
}

/// Saves the apps playing now in `recording.apps` (FR-020 "Closed", remembered): a new key is
/// added, a known one's changed name updated. True when the settings changed (to be saved).
pub fn remember_playing(r: &mut Recording, running: &[App]) -> bool {
    let mut changed = false;
    for app in running.iter().filter(|app| app.state == AppState::Playing) {
        match r.apps.iter_mut().find(|saved| saved.key == app.key) {
            Some(saved) if saved.name != app.name => {
                saved.name.clone_from(&app.name);
                changed = true;
            }
            Some(_) => {}
            None => {
                r.apps.push(settings::KnownApp {
                    key: app.key.clone(),
                    name: app.name.clone(),
                });
                changed = true;
            }
        }
    }
    changed
}

/// The Choose apps list (FR-020): the running apps with the watcher's state, then as **Closed**
/// the saved apps, the excluded keys and the apps with their own source that are not running;
/// ordered Playing, Open, Closed, then by name. A Closed app's icon comes from `closed_icon`
/// (the platform's lookup by key, which the caller caches).
pub fn known_apps(running: &[App], r: &Recording, mut closed_icon: impl FnMut(&str) -> Option<Rgba>) -> Vec<KnownApp> {
    let own_track = |key: &str| listed(r, AudioSourceKind::App, key);
    let mut list: Vec<KnownApp> = Vec::new();
    for app in running {
        if list.iter().any(|known| known.key == app.key) {
            continue;
        }
        list.push(KnownApp {
            key: app.key.clone(),
            name: app.name.clone(),
            icon: app.icon.clone(),
            state: match app.state {
                AppState::Playing => KnownState::Playing,
                AppState::Open => KnownState::Open,
            },
            own_track: own_track(&app.key),
        });
    }
    let saved = r.apps.iter().map(|app| (app.key.as_str(), Some(app.name.as_str())));
    let excluded = r.exclude.iter().map(|key| (key.as_str(), None));
    let sources = r
        .sources
        .iter()
        .filter(|s| s.kind == AudioSourceKind::App)
        .map(|s| (s.id.as_str(), Some(s.name.as_str())));
    for (key, name) in saved.chain(sources).chain(excluded) {
        if key.is_empty() || list.iter().any(|known| known.key == key) {
            continue;
        }
        list.push(KnownApp {
            key: key.to_string(),
            name: name
                .filter(|name| !name.is_empty())
                .map_or_else(|| key_name(key), str::to_string),
            icon: closed_icon(key),
            state: KnownState::Closed,
            own_track: own_track(key),
        });
    }
    list.sort_by_cached_key(|app| (app.state, app.name.to_lowercase(), app.key.clone()));
    list
}

/// What the Quality category's first rows show for the chosen video source (FR-023).
#[derive(Debug, Clone, PartialEq)]
pub enum QualitySource {
    /// A device: its name, the **Preview** tag, its mode menu as the toolbar's (the choice it
    /// records in marked) and its color range choice. The preview's device shows the preview's
    /// choices, locked (FR-024).
    Device {
        id: String,
        name: String,
        preview: bool,
        modes: Vec<Item>,
        range: capture::RangeChoice,
    },
    /// A screen, a window or the portal's source: its shown name and native height and rate (0
    /// when not known yet: a portal source before it plays).
    Screen { name: ShownName, height: u32, fps: u32 },
    /// Nothing to record (the chosen device or window is gone).
    None,
}

/// The Quality category (FR-023–FR-026), built from the source, the settings and the encoder
/// table.
#[derive(Debug, Clone, PartialEq)]
pub struct QualityRows {
    pub source: QualitySource,
    /// Resolution's items (native first) and the chosen one, for a screen source.
    pub resolutions: Vec<Option<u32>>,
    pub resolution: usize,
    /// FPS's items (native first) and the chosen one, for a screen source.
    pub rates: Vec<Option<u32>>,
    pub rate: usize,
    /// Codec's items, one per format the table holds (FR-025), and the chosen one.
    pub codecs: Vec<record::encoders::Encoder>,
    pub codec: usize,
    /// Bitrate's **Automatic** switch and the value in effect, in kbit/s (the automatic one while
    /// on).
    pub auto: bool,
    pub kbps: u32,
    /// "≈ X GB per hour" for the video and the audio tracks (FR-026).
    pub gb_per_hour: f64,
}

/// A device's Quality source and the mode it records in: the preview's device the preview's
/// choices, another its record choices (FR-024, `recording::device_open_choice`).
pub fn device_quality(device: &Device, previews: bool, settings: &Settings) -> (QualitySource, Option<capture::Mode>) {
    let (stored, range) = recording::device_open_choice(settings.device(&device.id), previews);
    let choice = preview::mode_choice(device, stored);
    let mode = capture::mode::resolve(&choice, &device.modes, device.signal);
    let source = QualitySource::Device {
        id: device.id.clone(),
        name: device.name.clone(),
        preview: previews,
        modes: preview::mode_items(device, &choice),
        range: preview::range_choice(range),
    };
    (source, mode)
}

/// The audio tracks a recording with `settings` has: the Mix and each source, none without a
/// source (FR-021).
pub fn audio_track_count(settings: &Recording) -> u32 {
    let sources = u32::try_from(recording::tracks(settings).len()).unwrap_or(u32::MAX);
    if sources == 0 { 0 } else { sources + 1 }
}

/// The Quality rows for `source`, whose recorded video is `height` pixels tall at `fps` (the
/// device's mode; a screen's native size narrowed by the choices), with the encoder `table`.
pub fn quality_rows(
    source: QualitySource,
    settings: &Recording,
    (height, fps): (u32, u32),
    table: &[record::encoders::Encoder],
) -> QualityRows {
    let (resolutions, rates) = match &source {
        QualitySource::Screen { height, fps, .. } => (
            native_choices(
                recording::resolution_choices(*height),
                *height,
                &settings::RECORD_HEIGHTS,
            ),
            native_choices(recording::fps_choices(*fps), *fps, &settings::RECORD_FPS),
        ),
        _ => (vec![None], vec![None]),
    };
    let position =
        |list: &[Option<u32>], chosen: Option<u32>| list.iter().position(|item| *item == chosen).unwrap_or(0);
    let codecs = table.to_vec();
    let encoder = recording::encoder(settings.codec, table);
    let codec = encoder.and_then(|e| codecs.iter().position(|c| *c == e)).unwrap_or(0);
    let auto_kbps = encoder.map_or(0, |e| record::bitrate::auto_bitrate_kbps(e.codec, height, fps));
    let kbps = settings.bitrate.map_or(auto_kbps, |mbps| mbps * 1000);
    QualityRows {
        resolution: position(&resolutions, settings.resolution),
        rate: position(&rates, settings.fps),
        resolutions,
        rates,
        source,
        codecs,
        codec,
        auto: settings.bitrate.is_none(),
        kbps,
        gb_per_hour: record::bitrate::gb_per_hour(kbps, audio_track_count(settings)),
    }
}

/// The choices below a native value; every step when the native value is not known (0).
fn native_choices(choices: Vec<Option<u32>>, native: u32, steps: &[u32]) -> Vec<Option<u32>> {
    if native == 0 {
        std::iter::once(None).chain(steps.iter().map(|&s| Some(s))).collect()
    } else {
        choices
    }
}

/// The manual bitrate **Automatic** switched off starts from: the automatic value, whole, within
/// 1–150.
pub fn manual_from_auto(kbps: u32) -> u32 {
    let range = settings::RECORD_BITRATE_MBPS;
    ((kbps + 500) / 1000).clamp(*range.start(), *range.end())
}

/// A bitrate in Mbit/s as the field shows it: "12", "8.5".
pub fn mbps_text(kbps: u32) -> String {
    if kbps.is_multiple_of(1000) {
        (kbps / 1000).to_string()
    } else {
        format!("{:.1}", f64::from(kbps) / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(text: &str) -> Device {
        capture::recorded::device(text).expect("a recorded device")
    }

    fn c920() -> Device {
        recorded(include_str!("../../crates/capture/tests/data/c920-windows.txt"))
    }

    fn ezcap() -> Device {
        recorded(include_str!("../../crates/capture/tests/data/ezcap-linux.txt"))
    }

    /// Each row as (id, mode line, chosen, Preview tag).
    fn rows(rows: &[DeviceRow]) -> Vec<(String, String, bool, bool)> {
        rows.iter()
            .map(|r| {
                let detail = r.item.detail.as_ref().map_or_else(String::new, |d| {
                    let auto = d.automatic.as_ref().map_or_else(String::new, |a| format!("{a} · "));
                    format!("{auto}{} {} FPS", d.mode, r.item.rate.clone().unwrap_or_default())
                });
                (r.id.clone(), detail, r.item.current, r.preview)
            })
            .collect()
    }

    #[test]
    fn by_default_the_previews_device_is_chosen_and_tagged() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &Settings::default()));
        assert_eq!(shown[0].0, cam.id);
        assert_eq!((shown[0].2, shown[0].3), (false, false));
        assert_eq!(shown[1].0, card.id);
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
        assert_eq!((shown[1].2, shown[1].3), (true, true));
        // The row reads as the device menu's: name and tags.
        let row = &device_rows(&list, Some(&card.id), None, false, &Settings::default())[1];
        assert_eq!(row.item.text, preview::Label::Plain(card.name.clone()));
        assert!(row.item.tags.is_some());
        // No preview device: nothing chosen, nothing tagged.
        let shown = rows(&device_rows(&list, None, None, false, &Settings::default()));
        assert!(shown.iter().all(|r| !r.2 && !r.3));
    }

    #[test]
    fn the_previews_device_follows_its_stored_mode_another_its_record_mode() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        settings.touch_device(&cam.id, &cam.base_name).mode = "auto-max-fps".into();
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert_eq!(shown[1].1, "1280 × 720 60 FPS");
        // The C920 is not the preview's: its default (Auto max resolution), not its stored mode.
        assert_eq!(shown[0].1, "auto-max-resolution · 1920 × 1080 30 FPS");
        // With the C920 in the preview, its stored mode and the ezcap's default.
        let shown = rows(&device_rows(&list, Some(&cam.id), None, false, &settings));
        assert_eq!(shown[0].1, "auto-max-fps · 1920 × 1080 30 FPS");
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
        // A device not in the preview shows its own record mode (FR-024).
        settings.touch_device(&card.id, &card.base_name).record_mode = "1280x720@60".into();
        let shown = rows(&device_rows(&list, Some(&cam.id), None, false, &settings));
        assert_eq!(shown[1].1, "1280 × 720 60 FPS");
    }

    #[test]
    fn the_saved_choice_wins_over_the_preview() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let mut settings = Settings::default();
        settings.recording.device = cam.id.clone();
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert_eq!((shown[0].2, shown[1].2), (true, false));
        assert!(shown[1].3);
        // The chosen device unplugged: nothing chosen.
        let shown = rows(&device_rows(
            std::slice::from_ref(&card),
            Some(&card.id),
            None,
            false,
            &settings,
        ));
        assert!(!shown[0].2);
        // A screen chosen: no device row is.
        settings.recording.device.clear();
        settings.recording.source = settings::RecordSource::Screen;
        let shown = rows(&device_rows(&list, Some(&card.id), None, false, &settings));
        assert!(shown.iter().all(|r| !r.2));
    }

    #[test]
    fn while_recording_the_recorded_device_is_chosen() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        // Recording the ezcap that followed the preview, which has moved to the C920.
        let shown = rows(&device_rows(
            &list,
            Some(&cam.id),
            Some(&card.id),
            false,
            &Settings::default(),
        ));
        assert_eq!((shown[0].2, shown[1].2), (false, true));
        assert_eq!((shown[0].3, shown[1].3), (true, false));
    }

    fn nvidia_table() -> Vec<record::encoders::Encoder> {
        use record::encoders::{Codec, Encoder, Vendor};
        vec![
            Encoder {
                codec: Codec::H264,
                element: "nvh264enc",
                vendor: Vendor::Nvidia,
            },
            Encoder {
                codec: Codec::Hevc,
                element: "nvh265enc",
                vendor: Vendor::Nvidia,
            },
        ]
    }

    fn input_source(name: &str) -> AudioSource {
        AudioSource {
            kind: AudioSourceKind::Input,
            id: name.into(),
            name: name.into(),
            volume: 100,
        }
    }

    #[test]
    fn quality_shows_the_previews_device_locked_and_another_with_its_record_choices() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        {
            let cam_choices = settings.touch_device(&cam.id, &cam.base_name);
            cam_choices.mode = "auto-max-fps".into();
            cam_choices.record_mode = "1920x1080@30".into();
            cam_choices.record_range = settings::ColorRange::Limited;
        }
        // The preview's device: the preview's mode and range.
        let (source, mode) = device_quality(&card, true, &settings);
        let QualitySource::Device {
            preview, modes, range, ..
        } = &source
        else {
            panic!("a device: {source:?}");
        };
        assert!(*preview);
        assert_eq!(*range, capture::RangeChoice::Auto);
        let current = modes.iter().find(|i| i.current).expect("a current mode");
        assert_eq!(current.text, preview::Label::Plain("1280 × 720".into()));
        assert_eq!(mode.map(|m| (m.width, m.height)), Some((1280, 720)));
        // Another device: its record mode and range, not the preview's choice.
        let (source, mode) = device_quality(&cam, false, &settings);
        let QualitySource::Device { preview, range, id, .. } = &source else {
            panic!("a device: {source:?}");
        };
        assert!(!*preview);
        assert_eq!(id, &cam.id);
        assert_eq!(*range, capture::RangeChoice::Limited);
        assert_eq!(mode.map(|m| (m.width, m.height)), Some((1920, 1080)));
    }

    #[test]
    fn quality_rows_offer_the_steps_below_native_and_follow_the_choices() {
        let mut r = Recording {
            resolution: Some(1080),
            fps: Some(60),
            ..Recording::default()
        };
        let screen = QualitySource::Screen {
            name: ShownName::Given("27G2G4".into()),
            height: 1440,
            fps: 144,
        };
        let rows = quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1080), Some(720)]);
        assert_eq!(rows.resolution, 1);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        assert_eq!(rows.rate, 2);
        // H.264 by default, the table's entry; automatic: 12 Mbit/s for 1080p60, with the Mix and
        // System.
        assert_eq!((rows.codec, rows.auto, rows.kbps), (0, true, 12_000));
        assert_eq!(rows.gb_per_hour, 5.5);
        // HEVC: 8.5 Mbit/s.
        r.codec = settings::RecordCodec::Hevc;
        let rows = quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table());
        assert_eq!((rows.codec, rows.kbps), (1, 8_500));
        // AV1 is not in the table: H.264 shows (recording::encoder).
        r.codec = settings::RecordCodec::Av1;
        assert_eq!(quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table()).codec, 0);
        // A manual bitrate and the story's tracks (Mix, System, the card): 8 Mbit/s → 3.8 GB.
        r.bitrate = Some(8);
        r.sources = vec![input_source("HDMI")];
        let rows = quality_rows(screen, &r, (1080, 60), &nvidia_table());
        assert_eq!((rows.auto, rows.kbps, rows.gb_per_hour), (false, 8_000, 3.8));
        // A source of unknown size offers every step.
        let portal = QualitySource::Screen {
            name: ShownName::Screen,
            height: 0,
            fps: 0,
        };
        let rows = quality_rows(portal, &Recording::default(), (1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1440), Some(1080), Some(720)]);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        // A device has neither.
        let rows = quality_rows(QualitySource::None, &Recording::default(), (1080, 60), &[]);
        assert_eq!((rows.resolutions.len(), rows.rates.len(), rows.codecs.len()), (1, 1, 0));
    }

    #[test]
    fn the_estimate_matches_the_long_blocks_recording() {
        // SC-005: T055's long block, 1080p60 H.264 automatic, tracks Mix, System and the card:
        // 973 307 748 bytes in 600.4 s. The estimate must be within ±15 %.
        let r = Recording {
            sources: vec![input_source("HDMI (ezcap Live GAMER ULTRA)")],
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&r), 3);
        let rows = quality_rows(QualitySource::None, &r, (1080, 60), &nvidia_table());
        let estimated = rows.gb_per_hour * 1e9 * 600.4 / 3600.0;
        let actual = 973_307_748.0;
        let off = (actual - estimated) / estimated;
        assert!(
            off.abs() <= 0.15,
            "estimate {estimated:.0} bytes, file {actual}, off {:+.1} %",
            off * 100.0
        );
    }

    #[test]
    fn the_track_count_is_the_mix_and_each_source() {
        assert_eq!(audio_track_count(&Recording::default()), 2);
        let silent = Recording {
            system: false,
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&silent), 0);
        let one = Recording {
            system: false,
            sources: vec![input_source("Mic")],
            ..Recording::default()
        };
        assert_eq!(audio_track_count(&one), 2);
    }

    #[test]
    fn the_typed_bitrate_is_a_whole_number_within_its_range() {
        assert_eq!(
            crate::panel_common::typed_mbps("8", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panel_common::typed_mbps(" 12 ", settings::RECORD_BITRATE_MBPS),
            Some(12)
        );
        assert_eq!(
            crate::panel_common::typed_mbps("8,6", settings::RECORD_BITRATE_MBPS),
            Some(9)
        );
        assert_eq!(
            crate::panel_common::typed_mbps("8.4", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panel_common::typed_mbps("0", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panel_common::typed_mbps("-5", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panel_common::typed_mbps("400", settings::RECORD_BITRATE_MBPS),
            Some(150)
        );
        assert_eq!(crate::panel_common::typed_mbps("", settings::RECORD_BITRATE_MBPS), None);
        assert_eq!(
            crate::panel_common::typed_mbps("fast", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(
            crate::panel_common::typed_mbps("inf", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(manual_from_auto(12_000), 12);
        assert_eq!(manual_from_auto(8_500), 9);
        assert_eq!(manual_from_auto(200_000), 150);
        assert_eq!(mbps_text(12_000), "12");
        assert_eq!(mbps_text(8_500), "8.5");
    }

    #[test]
    fn no_devices_no_rows() {
        assert!(device_rows(&[], None, None, false, &Settings::default()).is_empty());
    }

    #[test]
    fn picking_the_previews_device_follows_the_preview() {
        assert_eq!(device_choice("ezcap", Some("ezcap")), "");
        assert_eq!(device_choice("c920", Some("ezcap")), "c920");
        assert_eq!(device_choice("c920", None), "c920");
    }

    #[test]
    fn a_window_picked_in_this_run_unchecks_the_device() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, true, &Settings::default()));
        assert!(shown.iter().all(|r| !r.2));
        // The Preview tag stays.
        assert!(shown[1].3);
        // Recording a device: the recorded one is checked whatever was picked.
        let shown = rows(&device_rows(
            &list,
            Some(&card.id),
            Some(&cam.id),
            true,
            &Settings::default(),
        ));
        assert!(shown[0].2);
    }

    fn input(id: &str, name: &str) -> InputChoice {
        InputChoice {
            id: id.into(),
            name: name.into(),
        }
    }

    fn inputs() -> Vec<InputChoice> {
        vec![
            input("mic", "Microphone (Realtek(R) Audio)"),
            input("card", "HDMI (ezcap Live GAMER ULTRA)"),
            input("broadcast", "Microphone (NVIDIA Broadcast)"),
        ]
    }

    /// The Add device sheet's rows as (id, in the list).
    fn sheet(rows: &AudioRows) -> Vec<(&str, bool)> {
        rows.inputs.iter().map(|r| (r.input.id.as_str(), r.listed)).collect()
    }

    #[test]
    fn at_first_system_alone_and_every_input_offered() {
        let rows = audio_rows(&inputs(), &[], &Settings::default());
        assert!(rows.system);
        assert_eq!(rows.system_volume, 100);
        // No app is left out by default (FR-019).
        assert_eq!(rows.excluded, "");
        assert!(rows.sources.is_empty());
        assert_eq!(sheet(&rows), [("mic", false), ("card", false), ("broadcast", false)]);
        assert_eq!(rows.inputs[1].input, inputs()[1]);
        assert!(!rows.full);
    }

    #[test]
    fn an_added_input_joins_the_list_and_is_marked_in_the_sheet() {
        let mut settings = Settings::default();
        assert!(add_input(&mut settings.recording, &inputs()[1]));
        // Twice: refused, the list unchanged.
        assert!(!add_input(&mut settings.recording, &inputs()[1]));
        assert!(add_input(&mut settings.recording, &inputs()[0]));
        let rows = audio_rows(&inputs(), &[], &settings);
        let names: Vec<&str> = rows.sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["HDMI (ezcap Live GAMER ULTRA)", "Microphone (Realtek(R) Audio)"]
        );
        assert!(
            rows.sources
                .iter()
                .all(|s| s.kind == AudioSourceKind::Input && s.volume == 100)
        );
        assert_eq!(sheet(&rows), [("mic", true), ("card", true), ("broadcast", false)]);
        let saved = &settings.recording.sources[0];
        assert_eq!((saved.id.as_str(), saved.volume), ("card", 100));
    }

    #[test]
    fn an_absent_input_keeps_its_row_and_name() {
        let mut settings = Settings::default();
        add_input(&mut settings.recording, &inputs()[1]);
        // The card unplugged: its row stays, named as added; the sheet lists the inputs present.
        let rows = audio_rows(&inputs()[..1], &[], &settings);
        assert_eq!(rows.sources[0].name, "HDMI (ezcap Live GAMER ULTRA)");
        assert_eq!(sheet(&rows), [("mic", false)]);
    }

    #[test]
    fn eight_sources_counting_system_fill_the_list() {
        let mut settings = Settings::default();
        for n in 0..RECORD_SOURCES_LIMIT {
            assert!(!audio_rows(&[], &[], &settings).full);
            assert!(add_input(&mut settings.recording, &input(&format!("in{n}"), "In")));
        }
        assert_eq!(settings.recording.sources.len() + 1, 8);
        assert!(audio_rows(&[], &[], &settings).full);
        assert!(!add_input(&mut settings.recording, &input("one-more", "In")));
        // A removal frees a place.
        assert!(remove_source(&mut settings.recording, 0));
        assert!(!audio_rows(&[], &[], &settings).full);
    }

    #[test]
    fn removing_keeps_the_order() {
        let mut settings = Settings::default();
        for choice in &inputs() {
            add_input(&mut settings.recording, choice);
        }
        assert!(remove_source(&mut settings.recording, 1));
        assert!(!remove_source(&mut settings.recording, 2));
        let ids: Vec<&str> = settings.recording.sources.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mic", "broadcast"]);
        // The removed input can be added again.
        let rows = audio_rows(&inputs(), &[], &settings);
        assert_eq!(sheet(&rows), [("mic", true), ("card", false), ("broadcast", true)]);
    }

    #[test]
    fn system_off_and_the_excluded_names() {
        let mut settings = Settings::default();
        settings.recording.system = false;
        settings.recording.system_volume = 40;
        settings.recording.exclude = vec!["discord".into(), "obs64".into()];
        settings.recording.apps = vec![settings::KnownApp {
            key: "obs64".into(),
            name: "OBS Studio".into(),
        }];
        let rows = audio_rows(&[], &[], &settings);
        assert!(!rows.system);
        assert_eq!(rows.system_volume, 40);
        assert_eq!(rows.excluded, "Discord, OBS Studio");
        settings.recording.exclude.clear();
        assert_eq!(audio_rows(&[], &[], &settings).excluded, "");
    }

    #[test]
    fn tracks_follow_the_mix_system_and_the_list() {
        let mut settings = Settings::default();
        for choice in &inputs() {
            add_input(&mut settings.recording, choice);
        }
        let tracks = |settings: &Settings| {
            let rows = audio_rows(&[], &[], settings);
            (
                rows.system_track,
                rows.sources.iter().map(|s| s.track).collect::<Vec<_>>(),
            )
        };
        // Mix 1, System 2, the sources after.
        assert_eq!(tracks(&settings), (Some(2), vec![3, 4, 5]));
        // System off is no track: the sources move up one.
        settings.recording.system = false;
        assert_eq!(tracks(&settings), (None, vec![2, 3, 4]));
        // The same numbers the recorder gives its tracks (the Mix first).
        for index in 0..3 {
            let recorded = crate::recording::recorded_index(&settings.recording, index).unwrap();
            assert_eq!(
                source_track(&settings.recording, index),
                u32::try_from(recorded).unwrap() + 2
            );
        }
        settings.recording.system = true;
        let system = crate::recording::system_index(&settings.recording).unwrap();
        assert_eq!(
            system_track(&settings.recording),
            Some(u32::try_from(system).unwrap() + 2)
        );
    }

    #[test]
    fn moving_a_source_shifts_the_ones_between() {
        let mut settings = Settings::default();
        for choice in &inputs() {
            add_input(&mut settings.recording, choice);
        }
        let ids =
            |settings: &Settings| -> Vec<String> { settings.recording.sources.iter().map(|s| s.id.clone()).collect() };
        // Down: the first to the last, the others move up.
        assert!(move_source(&mut settings.recording, 0, 2));
        assert_eq!(ids(&settings), ["card", "broadcast", "mic"]);
        // Up by one (Alt+Up).
        assert!(move_source(&mut settings.recording, 2, 1));
        assert_eq!(ids(&settings), ["card", "mic", "broadcast"]);
        // Nothing to do: the same place, or past the end.
        assert!(!move_source(&mut settings.recording, 1, 1));
        assert!(!move_source(&mut settings.recording, 3, 0));
        assert!(!move_source(&mut settings.recording, 0, 3));
        assert_eq!(ids(&settings), ["card", "mic", "broadcast"]);
        // The volume goes with its source.
        settings.recording.sources[0].volume = 40;
        assert!(move_source(&mut settings.recording, 0, 1));
        assert_eq!(settings.recording.sources[1].volume, 40);
    }

    #[test]
    fn a_window_starts_with_its_app_alone_and_saves_nothing() {
        let mut saved = Recording::default();
        add_input(&mut saved, &inputs()[1]);
        saved.system_volume = 70;
        saved.apps = vec![saved_app("chrome", "Google Chrome")];
        let before = saved.clone();
        // Named as running, else as saved, else by its key.
        let mut window = window_audio(&saved, "chrome", Some("Chrome Beta")).unwrap();
        assert_eq!(
            window_audio(&saved, "chrome", None).unwrap().sources[0].name,
            "Google Chrome"
        );
        assert_eq!(window_audio(&saved, "mpv", None).unwrap().sources[0].name, "Mpv");
        assert!(window_audio(&saved, "", None).is_none());
        let shown = audio_in_effect(&saved, Some(&window));
        assert!(!shown.system);
        assert_eq!(shown.system_volume, 70);
        assert_eq!(
            shown.sources,
            [AudioSource {
                kind: AudioSourceKind::App,
                id: "chrome".into(),
                name: "Chrome Beta".into(),
                volume: 100,
            }]
        );
        // Edits while the window is chosen change its list, never the saved one.
        edit_audio(&mut saved, Some(&mut window), |r| r.system = true);
        edit_audio(&mut saved, Some(&mut window), |r| {
            add_input(r, &inputs()[0]);
        });
        edit_audio(&mut saved, Some(&mut window), |r| {
            move_source(r, 1, 0);
        });
        assert!(window.system);
        let ids: Vec<&str> = window.sources.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mic", "chrome"]);
        assert_eq!(saved, before);
        // Choose apps' switches are still saved.
        edit_audio(&mut saved, Some(&mut window), |r| {
            set_in_system(r, "discord", false);
        });
        assert_eq!(saved.exclude, ["discord"]);
        assert!(window.system);
        // No window: the saved list again, edited in place.
        assert_eq!(audio_in_effect(&saved, None).sources, before.sources);
        edit_audio(&mut saved, None, |r| r.system = false);
        assert!(!saved.system);
    }

    #[test]
    fn another_window_starts_again_from_its_own_app() {
        let saved = Recording::default();
        let mut first = window_audio(&saved, "chrome", None).unwrap();
        let mut scratch = saved.clone();
        edit_audio(&mut scratch, Some(&mut first), |r| r.system = true);
        // The next window's list comes from the saved settings, not from the first window's.
        let second = window_audio(&saved, "spotify", Some("Spotify")).unwrap();
        assert!(!second.system);
        let ids: Vec<&str> = second.sources.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["spotify"]);
    }

    fn saved_app(key: &str, name: &str) -> settings::KnownApp {
        settings::KnownApp {
            key: key.into(),
            name: name.into(),
        }
    }

    /// Choose apps' rows as (key, own track, switch on).
    fn switches(rows: &AudioRows) -> Vec<(&str, bool, bool)> {
        rows.apps
            .iter()
            .map(|a| (a.app.key.as_str(), a.own_track, a.in_system))
            .collect()
    }

    #[test]
    fn choose_apps_switches_follow_the_exclusions_and_own_tracks() {
        let mut settings = Settings::default();
        settings.recording.exclude = vec!["discord".into()];
        settings.recording.sources = vec![app_source("spotify", "Spotify")];
        let now = [
            running("chrome", "Google Chrome", AppState::Playing),
            running("discord", "Discord", AppState::Open),
        ];
        let rows = |settings: &Settings| {
            let known = known_apps(&now, &settings.recording, |_| None);
            audio_rows(&[], &known, settings)
        };
        assert_eq!(
            switches(&rows(&settings)),
            [
                ("chrome", false, true),
                ("discord", false, false),
                ("spotify", true, false)
            ]
        );
        // Off, then on again; twice the same does nothing.
        assert!(set_in_system(&mut settings.recording, "chrome", false));
        assert!(!set_in_system(&mut settings.recording, "chrome", false));
        assert_eq!(settings.recording.exclude, ["discord", "chrome"]);
        assert!(set_in_system(&mut settings.recording, "discord", true));
        assert!(!set_in_system(&mut settings.recording, "discord", true));
        assert_eq!(settings.recording.exclude, ["chrome"]);
        // An app with its own track keeps its switch off and disabled: refused.
        assert!(!set_in_system(&mut settings.recording, "spotify", false));
        assert!(!set_in_system(&mut settings.recording, "spotify", true));
        assert_eq!(settings.recording.exclude, ["chrome"]);
        assert_eq!(
            switches(&rows(&settings)),
            [
                ("chrome", false, false),
                ("discord", false, true),
                ("spotify", true, false)
            ]
        );
        assert_eq!(rows(&settings).excluded, "Chrome");
    }

    #[test]
    fn a_typed_app_joins_choose_apps_switched_off() {
        let mut settings = Settings::default();
        let app = AppChoice {
            key: "game".into(),
            name: "Some Game".into(),
        };
        assert!(exclude_app(&mut settings.recording, &app));
        // Twice: nothing more.
        assert!(!exclude_app(&mut settings.recording, &app));
        assert_eq!(settings.recording.exclude, ["game"]);
        let known = known_apps(&[], &settings.recording, |_| None);
        let rows = audio_rows(&[], &known, &settings);
        assert_eq!(switches(&rows), [("game", false, false)]);
        assert_eq!(rows.apps[0].app.name, "Some Game");
        assert_eq!(rows.apps[0].state, KnownState::Closed);
        assert_eq!(rows.excluded, "Some Game");
        // An empty key is refused.
        assert!(!exclude_app(
            &mut settings.recording,
            &AppChoice {
                key: String::new(),
                name: String::new()
            }
        ));
    }

    fn filled(width: u32, height: u32, pixel: [u8; 4]) -> Rgba {
        Rgba {
            width,
            height,
            pixels: pixel.repeat((width * height) as usize),
        }
    }

    fn running(key: &str, name: &str, state: AppState) -> App {
        App {
            key: key.into(),
            name: name.into(),
            icon: Some(filled(1, 1, [1, 2, 3, 255])),
            state,
        }
    }

    fn saved(key: &str, name: &str) -> settings::KnownApp {
        settings::KnownApp {
            key: key.into(),
            name: name.into(),
        }
    }

    fn app_source(key: &str, name: &str) -> AudioSource {
        AudioSource {
            kind: AudioSourceKind::App,
            id: key.into(),
            name: name.into(),
            volume: 100,
        }
    }

    /// Each app as (key, name, state, own track, has an icon).
    fn shown(list: &[KnownApp]) -> Vec<(&str, &str, KnownState, bool, bool)> {
        list.iter()
            .map(|a| (a.key.as_str(), a.name.as_str(), a.state, a.own_track, a.icon.is_some()))
            .collect()
    }

    #[test]
    fn apps_seen_playing_are_saved_and_renamed() {
        let mut r = Recording::default();
        let now = [
            running("chrome", "Google Chrome", AppState::Playing),
            running("notepad", "Notepad", AppState::Open),
        ];
        assert!(remember_playing(&mut r, &now));
        // Only the playing one is remembered.
        assert_eq!(r.apps, [saved("chrome", "Google Chrome")]);
        // Nothing new: nothing to save.
        assert!(!remember_playing(&mut r, &now));
        // A new name for a known key is kept; a new one is added after.
        let later = [
            running("chrome", "Chrome", AppState::Playing),
            running("spotify", "Spotify", AppState::Playing),
        ];
        assert!(remember_playing(&mut r, &later));
        assert_eq!(r.apps, [saved("chrome", "Chrome"), saved("spotify", "Spotify")]);
        // An app that stops playing stays saved.
        assert!(!remember_playing(&mut r, &[]));
        assert_eq!(r.apps.len(), 2);
    }

    #[test]
    fn known_apps_merge_running_saved_excluded_and_own_tracks() {
        let r = Recording {
            exclude: vec!["discord".into(), "obs64".into()],
            apps: vec![
                saved("spotify", "Spotify"),
                saved("chrome", "Old Chrome"),
                saved("obs64", "OBS Studio"),
            ],
            sources: vec![
                app_source("vlc", "VLC media player"),
                app_source("chrome", "Google Chrome"),
            ],
            ..Recording::default()
        };
        let now = [
            running("notepad", "Notepad", AppState::Open),
            running("chrome", "Google Chrome", AppState::Playing),
            running("brave", "Brave", AppState::Open),
        ];
        let mut asked = Vec::new();
        let list = known_apps(&now, &r, |key| {
            asked.push(key.to_string());
            (key == "spotify").then(|| filled(1, 1, [0, 0, 0, 255]))
        });
        assert_eq!(
            shown(&list),
            [
                ("chrome", "Google Chrome", KnownState::Playing, true, true),
                ("brave", "Brave", KnownState::Open, false, true),
                ("notepad", "Notepad", KnownState::Open, false, true),
                // Closed, by name: the excluded key never seen, the saved ones, the source's.
                ("discord", "Discord", KnownState::Closed, false, false),
                ("obs64", "OBS Studio", KnownState::Closed, false, false),
                ("spotify", "Spotify", KnownState::Closed, false, true),
                ("vlc", "VLC media player", KnownState::Closed, true, false),
            ]
        );
        // Only the Closed apps' icons are looked up, once each.
        asked.sort();
        assert_eq!(asked, ["discord", "obs64", "spotify", "vlc"]);
    }

    #[test]
    fn known_apps_order_ignores_case_and_keys_appear_once() {
        let r = Recording {
            exclude: vec!["discord".into()],
            apps: vec![saved("discord", "Discord"), saved("", "Nothing")],
            ..Recording::default()
        };
        let now = [
            running("zoom", "zoom", AppState::Playing),
            running("audacity", "Audacity", AppState::Playing),
            running("audacity", "Audacity again", AppState::Open),
            running("discord", "Discord", AppState::Open),
        ];
        let list = known_apps(&now, &r, |_| None);
        assert_eq!(
            shown(&list),
            [
                ("audacity", "Audacity", KnownState::Playing, false, true),
                ("zoom", "zoom", KnownState::Playing, false, true),
                ("discord", "Discord", KnownState::Open, false, true),
            ]
        );
    }

    #[test]
    fn closed_names_without_a_saved_name() {
        let r = Recording {
            exclude: vec!["mpv".into()],
            sources: vec![app_source("foo", "")],
            ..Recording::default()
        };
        let names: Vec<String> = known_apps(&[], &r, |_| None).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Foo", "Mpv"]);
    }

    #[test]
    fn nothing_is_known_by_default() {
        assert!(known_apps(&[], &Recording::default(), |_| None).is_empty());
        assert_eq!(audio_rows(&[], &[], &Settings::default()).excluded, "");
    }

    /// The Add app sheet's rows as (key, state, own track).
    fn offered(rows: &AudioRows) -> Vec<(&str, KnownState, bool)> {
        rows.apps
            .iter()
            .map(|a| (a.app.key.as_str(), a.state, a.own_track))
            .collect()
    }

    #[test]
    fn the_add_app_sheet_lists_the_known_apps() {
        let mut settings = Settings::default();
        settings.recording.apps = vec![saved("spotify", "Spotify"), saved("chrome", "Google Chrome")];
        settings.recording.exclude = vec!["discord".into()];
        let now = [
            running("notepad", "Notepad", AppState::Open),
            running("chrome", "Google Chrome", AppState::Playing),
        ];
        let known = known_apps(&now, &settings.recording, |_| None);
        let rows = audio_rows(&[], &known, &settings);
        // As Choose apps: Playing, Open, Closed, then by name.
        assert_eq!(
            offered(&rows),
            [
                ("chrome", KnownState::Playing, false),
                ("notepad", KnownState::Open, false),
                ("discord", KnownState::Closed, false),
                ("spotify", KnownState::Closed, false),
            ]
        );
        assert_eq!(rows.apps[0].app.name, "Google Chrome");
    }

    #[test]
    fn an_added_app_joins_the_list_with_its_own_track() {
        let mut settings = Settings::default();
        let now = [
            running("chrome", "Google Chrome", AppState::Playing),
            running("spotify", "Spotify", AppState::Open),
        ];
        let known = known_apps(&now, &settings.recording, |_| None);
        let rows = audio_rows(&[], &known, &settings);
        assert!(add_app(&mut settings.recording, &rows.apps[1].app));
        // Twice: refused.
        assert!(!add_app(&mut settings.recording, &rows.apps[1].app));
        assert_eq!(
            settings.recording.sources,
            [AudioSource {
                kind: AudioSourceKind::App,
                id: "spotify".into(),
                name: "Spotify".into(),
                volume: 100,
            }]
        );
        let known = known_apps(&now, &settings.recording, |_| None);
        let rows = audio_rows(&[], &known, &settings);
        assert_eq!(
            offered(&rows),
            [
                ("chrome", KnownState::Playing, false),
                ("spotify", KnownState::Open, true),
            ]
        );
        assert_eq!(
            (rows.sources[0].id.as_str(), rows.sources[0].kind),
            ("spotify", AudioSourceKind::App)
        );
        // An app with its own source is out of System (FR-019).
        assert_eq!(crate::recording::system_exclude(&settings.recording), ["spotify"]);
        // A full list refuses an app too; an empty key is never added.
        assert!(!add_app(
            &mut settings.recording,
            &AppChoice {
                key: String::new(),
                name: "Nameless".into(),
            }
        ));
        for n in 1..RECORD_SOURCES_LIMIT {
            assert!(add_input(&mut settings.recording, &input(&format!("in{n}"), "In")));
        }
        assert!(!add_app(&mut settings.recording, &rows.apps[0].app));
    }

    #[test]
    fn a_second_click_takes_a_source_out() {
        let mut settings = Settings::default();
        let r = &mut settings.recording;
        add_input(r, &inputs()[0]);
        add_app(
            r,
            &AppChoice {
                key: "spotify".into(),
                name: "Spotify".into(),
            },
        );
        add_input(r, &inputs()[1]);
        // The same id of another kind is not touched.
        assert!(!remove_listed(r, AudioSourceKind::App, "mic"));
        assert!(remove_listed(r, AudioSourceKind::App, "spotify"));
        assert!(!remove_listed(r, AudioSourceKind::App, "spotify"));
        let ids: Vec<&str> = r.sources.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["mic", "card"]);
    }

    #[test]
    fn a_typed_app_is_keyed_by_its_file_name() {
        let key = |text: &str| typed_app(text).map(|app| (app.key, app.name));
        assert_eq!(key("game.exe"), Some(("game".into(), "Game".into())));
        assert_eq!(key("  Game.EXE "), Some(("game".into(), "Game".into())));
        assert_eq!(
            key(r#""C:\Program Files\foobar2000\foobar2000.exe""#),
            Some(("foobar2000".into(), "Foobar2000".into()))
        );
        assert_eq!(key("/usr/bin/mpv"), Some(("mpv".into(), "Mpv".into())));
        assert_eq!(key("discord"), Some(("discord".into(), "Discord".into())));
        assert_eq!(key(""), None);
        assert_eq!(key(" .exe "), None);
        assert_eq!(key(r"C:\Games\"), None);
    }

    #[test]
    fn an_apps_tile_shows_its_first_letter() {
        assert_eq!(initial("spotify"), "S");
        assert_eq!(initial("  [Steam] Big Picture"), "S");
        assert_eq!(initial("7-Zip"), "7");
        assert_eq!(initial("ébano"), "É");
        assert_eq!(initial("--"), "");
    }
}
