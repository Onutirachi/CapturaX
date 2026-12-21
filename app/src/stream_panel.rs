//! The Stream panel's models (direct link FR-007 to FR-010): what its rows show, built from the
//! app's state and `[live]`, without Slint, as app/src/record_panel.rs for the Record panel; the
//! rows both panels share come from app/src/panel_common.rs. app/src/app/stream_rows.rs turns
//! them into the panel's models.

use capture::Device;
use live::links::{Card, Found, Path, Tag, links};
use settings::{Live, LiveLink, RecordSource, Recording, Settings};

use crate::live::Mixed;
use crate::panel_common::{self, DeviceRow};
use crate::record_panel::{self, AudioRows, InputChoice, KnownApp, WindowAudio};
use crate::recording::ShownName;

/// The **Devices** tab's rows (FR-007): every listed device with the mode the live would open it
/// in, the preview's stored mode (the preview's device runs in it, FR-008; another device opens
/// in it for the live). The chosen device is `live.device`, or the preview's device when that is
/// empty; none while a screen is the live's source, a window is picked in this run (`window_picked`)
/// or the chosen device is not listed. Nothing locks during a live (FR-006).
pub fn device_rows(
    devices: &[Device],
    preview: Option<&str>,
    window_picked: bool,
    settings: &Settings,
) -> Vec<DeviceRow> {
    let chosen = if window_picked {
        None
    } else {
        chosen_device(preview, settings)
    };
    panel_common::device_rows(devices, preview, chosen, |device, _| {
        settings.device(&device.id).map(|choices| choices.mode.as_str())
    })
}

/// The live's Audio list read as recording settings, so the Record panel's helpers serve it
/// (FR-009: the Record panel's list, the live's own): System, its volume and the sources the
/// live's, or the picked window's while one is (recording FR-018a); Choose apps' exclusions
/// `live.exclude`; the known apps `[[recording.apps]]`, one list for both panels.
pub fn audio_view(settings: &Settings, window: Option<&WindowAudio>) -> Recording {
    let live = &settings.live;
    let view = Recording {
        system: live.system,
        system_volume: live.system_volume,
        exclude: live.exclude.clone(),
        sources: live.sources.clone(),
        apps: settings.recording.apps.clone(),
        ..Recording::default()
    };
    record_panel::audio_in_effect(&view, window)
}

/// Applies an Audio change made on [`audio_view`]: System, its volume and the sources go to
/// `[live]`, or to the window's list while one is picked (never saved); the exclusions to
/// `live.exclude`; the known apps to `recording.apps`.
pub fn edit_audio(settings: &mut Settings, window: Option<&mut WindowAudio>, edit: impl FnOnce(&mut Recording)) {
    let mut view = audio_view(settings, window.as_deref());
    edit(&mut view);
    match window {
        Some(window) => {
            window.system = view.system;
            window.system_volume = view.system_volume;
            window.sources = view.sources;
        }
        None => {
            settings.live.system = view.system;
            settings.live.system_volume = view.system_volume;
            settings.live.sources = view.sources;
        }
    }
    settings.live.exclude = view.exclude;
    settings.recording.apps = view.apps;
}

/// The live settings in effect: the saved ones, with the window's list in place of System and
/// the sources while a window is picked (FR-009, recording FR-018a).
pub fn live_in_effect(live: &Live, window: Option<&WindowAudio>) -> Live {
    let mut live = live.clone();
    if let Some(window) = window {
        live.system = window.system;
        live.system_volume = window.system_volume;
        live.sources.clone_from(&window.sources);
    }
    live
}

/// The Audio category's rows (FR-009): the Record panel's ([`record_panel::list_rows`]) from
/// [`audio_view`]; the panel shows no Track column and no Mix (the live has one track, the mix of
/// every source), so the rows' tracks go unused.
pub fn audio_rows(
    inputs: &[InputChoice],
    known: &[KnownApp],
    settings: &Settings,
    window: Option<&WindowAudio>,
) -> AudioRows {
    record_panel::list_rows(inputs, known, &audio_view(settings, window))
}

/// The first time (US1 #1): the input the preview plays with its device (`paired`, its name
/// among `inputs`) joins the list, once. Nothing happens without one; the list edited by the user
/// first sets `paired_added` too. True when `live` changed.
pub fn add_paired(live: &mut Live, paired: Option<&str>, inputs: &[InputChoice]) -> bool {
    if live.paired_added {
        return false;
    }
    let Some(input) = paired.and_then(|id| inputs.iter().find(|input| input.id == id)) else {
        return false;
    };
    panel_common::add_input(&mut live.sources, &input.id, &input.name);
    live.paired_added = true;
    true
}

/// The index in the live's mix of `source`, from the sources the running pipeline was built with;
/// None when it is not in it (added since: it waits for Apply).
pub fn mix_index(mixed: &[Mixed], source: &Mixed) -> Option<usize> {
    mixed.iter().position(|mixed| mixed == source)
}

/// The source the live's Resolution and FPS start from (FR-010).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum QualitySource {
    /// The preview's device: its size and rate with the **Preview** tag.
    Preview,
    /// Another device: its largest mode, no tag.
    Device,
    /// A screen or window: **Native (Np)** and **Native (N)** (T048).
    Screen,
}

/// What the live would stream, for the Quality rows (FR-010).
#[derive(Debug, Clone, Copy)]
pub enum QualityFrom<'a> {
    /// Nothing to stream (no device listed, a picked window gone).
    None,
    /// A device with the mode its first items give.
    Device(&'a Device, &'a capture::Mode, QualitySource),
    /// A screen or window: its shown name, its size and rate (0 while not known: a portal source
    /// before it plays, a window on a screen not listed).
    Screen {
        name: &'a ShownName,
        width: u32,
        height: u32,
        fps: u32,
    },
}

/// The Quality category (FR-010): the source, the live's **Resolution** and **FPS** (its output,
/// never above the source) and the **Bitrate** with its "≈ X Mbps/viewer".
#[derive(Debug, Clone, PartialEq)]
pub struct QualityRows {
    /// The device's name; None for a screen or window (`screen`) or without a source.
    pub name: Option<String>,
    /// A screen's or window's shown name ("Screen N", "Screen" and "Window" translated where
    /// they show).
    pub screen: Option<ShownName>,
    /// The preview's device: the **Preview** tag.
    pub preview: bool,
    /// What the first items stand for; None without a device.
    pub source: Option<QualitySource>,
    /// The source's size and rate: the first items (0 for a screen or window not known yet: the
    /// first items read "Native" alone).
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// The source's rate as the toolbar writes it (`60`, `59.94`).
    pub fps_text: String,
    /// The Resolution items: None (the source's) first, then the heights below it.
    pub resolutions: Vec<Option<u32>>,
    /// The FPS items: None (the source's) first, then the rates below it.
    pub rates: Vec<Option<u32>>,
    /// The chosen items; a saved choice not listed (above the source) is the first.
    pub resolution: usize,
    pub rate: usize,
    /// **Automatic** is on (`live.bitrate` none).
    pub auto: bool,
    /// The video bitrate the live would use, kbit/s: the automatic one for the output's height and
    /// rate, else `live.bitrate`.
    pub kbps: u32,
    /// "≈ X Mbps/viewer": the video plus the audio track.
    pub per_viewer: f64,
}

/// The Resolution items for a source `native` pixels tall: the source's (None) first, then each
/// of 1440, 1080, 720 and 480 below it; every one while the size is not known (0), as the
/// recording's.
pub fn live_heights(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(
            settings::LIVE_HEIGHTS
                .iter()
                .filter(|&&h| native == 0 || h < native)
                .map(|&h| Some(h)),
        )
        .collect()
}

/// The FPS items for a source at `native` frames a second: the source's (None) first, then each
/// of 120, 60 and 30 below it; every one while the rate is not known (0).
pub fn live_rates(native: u32) -> Vec<Option<u32>> {
    std::iter::once(None)
        .chain(
            settings::LIVE_FPS
                .iter()
                .filter(|&&f| native == 0 || f < native)
                .map(|&f| Some(f)),
        )
        .collect()
}

/// A device's largest mode: the tallest, then the fastest (what another device offers, FR-010).
pub fn largest_mode(modes: &[capture::Mode]) -> Option<&capture::Mode> {
    modes.iter().max_by(|a, b| {
        (a.height, a.width)
            .cmp(&(b.height, b.width))
            .then(a.fps_f64().total_cmp(&b.fps_f64()))
    })
}

/// A frame rate as the FPS items count it: rounded, at least 1.
pub fn whole_fps(mode: &capture::Mode) -> u32 {
    mode.fps_f64().round().max(1.0) as u32
}

/// What the live would stream (a device with the mode its first items give, or a screen or
/// window with its size and rate) and `[live]` as the Quality rows. Without a source, or while a
/// screen's size or rate is not known, the bitrate counts 1080p60.
pub fn quality_rows(from: QualityFrom<'_>, live: &Live) -> QualityRows {
    let (name, screen, source, width, height, fps, fps_text) = match from {
        QualityFrom::Device(device, mode, source) => (
            Some(device.name.clone()),
            None,
            Some(source),
            mode.width,
            mode.height,
            whole_fps(mode),
            capture::mode::rate_text(mode.fps),
        ),
        QualityFrom::Screen {
            name,
            width,
            height,
            fps,
        } => (
            None,
            Some(name.clone()),
            Some(QualitySource::Screen),
            width,
            height,
            fps,
            fps.to_string(),
        ),
        QualityFrom::None => (None, None, None, 1920, 1080, 60, "60".to_string()),
    };
    let (resolutions, rates) = if source.is_some() {
        (live_heights(height), live_rates(fps))
    } else {
        (Vec::new(), Vec::new())
    };
    let at = |items: &[Option<u32>], saved: Option<u32>| {
        saved
            .and_then(|v| items.iter().position(|&item| item == Some(v)))
            .unwrap_or(0)
    };
    let resolution = at(&resolutions, live.resolution);
    let rate = at(&rates, live.fps);
    let out_height = resolutions
        .get(resolution)
        .copied()
        .flatten()
        .unwrap_or(if height > 0 { height } else { 1080 });
    let out_fps = rates
        .get(rate)
        .copied()
        .flatten()
        .unwrap_or(if fps > 0 { fps } else { 60 });
    let kbps = match live.bitrate {
        Some(mbps) => mbps.saturating_mul(1000),
        None => record::bitrate::live_auto_kbps(out_height, out_fps),
    };
    QualityRows {
        name,
        screen,
        preview: source == Some(QualitySource::Preview),
        source,
        width,
        height,
        fps,
        fps_text,
        resolutions,
        rates,
        resolution,
        rate,
        auto: live.bitrate.is_none(),
        kbps,
        per_viewer: record::bitrate::mbps_per_viewer(kbps),
    }
}

/// The Mbps typed in the Bitrate field, kept within [`settings::LIVE_BITRATE_MBPS`]; None when it
/// is not a number.
pub fn typed_mbps(text: &str) -> Option<u32> {
    let value: f64 = text.trim().replace(',', ".").parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    let range = settings::LIVE_BITRATE_MBPS;
    Some((value.round().max(0.0) as u32).clamp(*range.start(), *range.end()))
}

/// The device the settings choose: `live.device`, or the preview's when it is empty.
fn chosen_device<'a>(preview: Option<&'a str>, settings: &'a Settings) -> Option<&'a str> {
    if settings.live.source != RecordSource::Device {
        return None;
    }
    if settings.live.device.is_empty() {
        preview
    } else {
        Some(&settings.live.device)
    }
}

/// The Access category's **Link** row (FR-012 to FR-014): the segmented control's paths, the
/// chosen one, the field's link and its tag, card and Copy. The tag and the card are codes the
/// panel turns into its texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRow {
    /// The paths the control offers, in its order: IPv4, IPv6 when the PC has one, Local network.
    pub paths: Vec<LiveLink>,
    /// The chosen path's index in `paths`.
    pub current: usize,
    /// `http://<address>:<port>`; empty while the address is unknown ("IPv4 unknown").
    pub url: String,
    pub tag: LinkTag,
    pub card: Option<Card>,
    pub copy: bool,
    /// The address is not known yet: a check may still find it.
    pub unknown: bool,
}

/// The tag beside the field, as the panel shows it (FR-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTag {
    None = 0,
    Upnp = 1,
    Cgnat = 2,
    PortClosed = 3,
    /// The amber one: the address is known (STUN), the port may need forwarding.
    NoUpnpKnown = 4,
    /// The red one: the address is unknown.
    NoUpnp = 5,
}

/// The **Link** row from what was found and `live.link`. A saved path that is not offered (IPv6
/// without a global address) shows IPv4. While the IPv4 address is still unknown and its lookup has
/// not answered (`unanswered`: under way, or not made yet), the field shows no tag and no card: the
/// answer decides them.
pub fn link_row(found: &Found, chosen: LiveLink, unanswered: bool) -> LinkRow {
    let links = links(found);
    let paths: Vec<LiveLink> = links
        .iter()
        .flatten()
        .map(|link| match link.path {
            Path::Ipv4 => LiveLink::Ipv4,
            Path::Ipv6 => LiveLink::Ipv6,
            Path::Local => LiveLink::Local,
        })
        .collect();
    let current = paths.iter().position(|path| *path == chosen).unwrap_or(0);
    let Some(link) = links.into_iter().flatten().nth(current) else {
        return LinkRow {
            paths,
            current,
            url: String::new(),
            tag: LinkTag::None,
            card: None,
            copy: false,
            unknown: false,
        };
    };
    let url = link.url().unwrap_or_default();
    let pending = unanswered && url.is_empty() && link.path == Path::Ipv4;
    let tag = match link.tag {
        _ if pending => LinkTag::None,
        None => LinkTag::None,
        Some(Tag::Upnp) => LinkTag::Upnp,
        Some(Tag::Cgnat) => LinkTag::Cgnat,
        Some(Tag::PortClosed) => LinkTag::PortClosed,
        Some(Tag::NoUpnp { known: true }) => LinkTag::NoUpnpKnown,
        Some(Tag::NoUpnp { known: false }) => LinkTag::NoUpnp,
    };
    LinkRow {
        paths,
        current,
        url,
        tag,
        card: link.card.filter(|_| !pending),
        copy: link.copy,
        unknown: pending,
    }
}

/// The path at `index` of the row's control, to save as `live.link`.
pub fn picked_link(row: &LinkRow, index: usize) -> Option<LiveLink> {
    row.paths.get(index).copied()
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

    /// Each row as (id, chosen, Preview tag).
    fn rows(rows: &[DeviceRow]) -> Vec<(String, bool, bool)> {
        rows.iter().map(|r| (r.id.clone(), r.item.current, r.preview)).collect()
    }

    #[test]
    fn by_default_the_previews_device_is_chosen_and_tagged() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), false, &Settings::default()));
        assert_eq!(shown, [(cam.id.clone(), false, false), (card.id.clone(), true, true)]);
        // Without a preview device nothing is chosen.
        let shown = rows(&device_rows(&list, None, false, &Settings::default()));
        assert!(shown.iter().all(|(_, chosen, tag)| !chosen && !tag));
    }

    #[test]
    fn a_saved_device_is_chosen_and_a_screen_chooses_none() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let mut settings = Settings::default();
        settings.live.device = cam.id.clone();
        let shown = rows(&device_rows(&list, Some(&card.id), false, &settings));
        assert_eq!(shown, [(cam.id.clone(), true, false), (card.id.clone(), false, true)]);
        settings.live.source = RecordSource::Screen;
        let shown = rows(&device_rows(&list, Some(&card.id), false, &settings));
        assert!(shown.iter().all(|(_, chosen, _)| !chosen));
        // A window picked in this run: none chosen, the Preview tag stays.
        settings.live.source = RecordSource::Device;
        let shown = rows(&device_rows(&list, Some(&card.id), true, &settings));
        assert_eq!(shown, [(cam.id.clone(), false, false), (card.id.clone(), false, true)]);
        // A saved device not listed: none chosen.
        settings.live.source = RecordSource::Device;
        settings.live.device = "gone".into();
        let shown = rows(&device_rows(&list, Some(&card.id), false, &settings));
        assert!(shown.iter().all(|(_, chosen, _)| !chosen));
    }

    #[test]
    fn each_device_shows_the_previews_stored_mode() {
        let card = ezcap();
        let mut settings = Settings::default();
        let default = device_rows(std::slice::from_ref(&card), None, false, &settings)[0].clone();
        let mode = card.modes.iter().find(|m| m.height == 720).expect("a 720p mode").text();
        // The recording's own mode is not the live's.
        settings.touch_device(&card.id, &card.name).record_mode = mode.clone();
        assert_eq!(
            device_rows(std::slice::from_ref(&card), None, false, &settings)[0],
            default
        );
        settings.touch_device(&card.id, &card.name).mode = mode;
        let row = &device_rows(std::slice::from_ref(&card), None, false, &settings)[0];
        assert!(
            row.item.detail.as_ref().is_some_and(|d| d.mode.contains("720")),
            "{row:?}"
        );
    }

    fn input(id: &str, name: &str) -> InputChoice {
        InputChoice {
            id: id.into(),
            name: name.into(),
        }
    }

    /// `[live]` as the only settings changed.
    fn with_live(live: Live) -> Settings {
        Settings {
            live,
            ..Settings::default()
        }
    }

    #[test]
    fn the_paired_input_joins_the_list_once() {
        let inputs = [input("mic", "Microphone"), input("card", "HDMI (ezcap)")];
        let mut live = Live::default();
        // No paired input (no device, or none present): nothing, and it waits.
        assert!(!add_paired(&mut live, None, &inputs));
        assert!(!add_paired(&mut live, Some("gone"), &inputs));
        assert!(!live.paired_added && live.sources.is_empty());
        assert!(add_paired(&mut live, Some("card"), &inputs));
        assert!(live.paired_added);
        let rows = audio_rows(&inputs, &[], &with_live(live.clone()), None);
        assert_eq!(rows.sources.len(), 1);
        assert_eq!(
            (rows.sources[0].id.as_str(), rows.sources[0].name.as_str()),
            ("card", "HDMI (ezcap)")
        );
        assert_eq!(rows.sources[0].volume, 100);
        assert_eq!(rows.inputs.iter().map(|r| r.listed).collect::<Vec<_>>(), [false, true]);
        // Removed by the user: it does not come back.
        live.sources.clear();
        assert!(!add_paired(&mut live, Some("card"), &inputs));
        assert!(live.sources.is_empty());
    }

    #[test]
    fn the_list_is_full_at_eight_sources_counting_system() {
        let mut live = Live::default();
        for n in 0..settings::RECORD_SOURCES_LIMIT {
            assert!(panel_common::add_input(&mut live.sources, &format!("in{n}"), "In"));
        }
        assert!(audio_rows(&[], &[], &with_live(live.clone()), None).full);
        assert!(!panel_common::add_input(&mut live.sources, "more", "In"));
        live.system = false;
        live.system_volume = 140;
        let rows = audio_rows(&[], &[], &with_live(live), None);
        assert!(!rows.system && rows.system_volume == 100);
    }

    #[test]
    fn a_source_added_since_the_start_has_no_mix_index() {
        use settings::AudioSourceKind::{App, Input};
        let mixed = [
            Mixed::System,
            Mixed::Source(Input, "card".into()),
            Mixed::Source(App, "spotify".into()),
        ];
        assert_eq!(mix_index(&mixed, &Mixed::System), Some(0));
        assert_eq!(mix_index(&mixed, &Mixed::Source(App, "spotify".into())), Some(2));
        // The same id as another kind is another source.
        assert_eq!(mix_index(&mixed, &Mixed::Source(Input, "spotify".into())), None);
        assert_eq!(mix_index(&mixed, &Mixed::Source(Input, "new".into())), None);
    }

    #[test]
    fn the_live_keeps_its_own_list_and_exclusions_and_shares_the_known_apps() {
        use crate::record_panel::{AppChoice, add_app, exclude_app, set_in_system};
        let app = |key: &str, name: &str| AppChoice {
            key: key.into(),
            name: name.into(),
        };
        let mut settings = Settings::default();
        settings.recording.exclude = vec!["spotify".into()];
        edit_audio(&mut settings, None, |r| {
            exclude_app(r, &app("discord", "Discord"));
            add_app(r, &app("game", "Game"));
        });
        // The live's own: Discord out of its System, Game a source of its own.
        assert_eq!(settings.live.exclude, ["discord"]);
        assert_eq!(settings.live.sources.len(), 1);
        assert_eq!(settings.live.sources[0].id, "game");
        // The recording's stays as it was; the known apps are one list.
        assert_eq!(settings.recording.exclude, ["spotify"]);
        assert!(settings.recording.sources.is_empty());
        assert_eq!(settings.recording.apps.len(), 1);
        assert_eq!(settings.recording.apps[0].key, "discord");
        let rows = audio_rows(&[], &[], &settings, None);
        assert_eq!(rows.excluded, "Discord");
        // Switched back on in Choose apps.
        edit_audio(&mut settings, None, |r| {
            set_in_system(r, "discord", true);
        });
        assert!(settings.live.exclude.is_empty());
        assert_eq!(settings.recording.apps.len(), 1);
    }

    #[test]
    fn a_window_makes_its_app_the_lives_only_app_source_unsaved() {
        use crate::record_panel::{InputChoice, add_input, exclude_app, window_audio};
        let mut settings = Settings::default();
        settings.live.system_volume = 70;
        panel_common::add_input(&mut settings.live.sources, "mic", "Microphone");
        let mut window = window_audio(&audio_view(&settings, None), "game", Some("Game")).expect("a list");
        let live = live_in_effect(&settings.live, Some(&window));
        assert!(!live.system);
        assert_eq!(live.system_volume, 70);
        assert_eq!(live.sources.len(), 1);
        assert_eq!(
            (live.sources[0].kind, live.sources[0].id.as_str()),
            (settings::AudioSourceKind::App, "game")
        );
        // Edits go to the window's list; the exclusions are still the saved ones.
        edit_audio(&mut settings, Some(&mut window), |r| {
            add_input(
                r,
                &InputChoice {
                    id: "card".into(),
                    name: "HDMI".into(),
                },
            );
            exclude_app(
                r,
                &crate::record_panel::AppChoice {
                    key: "discord".into(),
                    name: "Discord".into(),
                },
            );
        });
        assert_eq!(window.sources.len(), 2);
        assert_eq!(settings.live.sources.len(), 1);
        assert_eq!(settings.live.sources[0].id, "mic");
        assert!(settings.live.system);
        assert_eq!(settings.live.exclude, ["discord"]);
        let rows = audio_rows(&[], &[], &settings, Some(&window));
        assert_eq!(
            rows.sources.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["game", "card"]
        );
        // Without the window, the saved list again.
        assert_eq!(live_in_effect(&settings.live, None).sources.len(), 1);
    }

    #[test]
    fn the_lists_start_at_the_source_and_go_down() {
        assert_eq!(live_heights(1080), [None, Some(720), Some(480)]);
        assert_eq!(live_heights(2160), [None, Some(1440), Some(1080), Some(720), Some(480)]);
        assert_eq!(live_heights(480), [None]);
        assert_eq!(live_rates(60), [None, Some(30)]);
        assert_eq!(live_rates(144), [None, Some(120), Some(60), Some(30)]);
        assert_eq!(live_rates(30), [None]);
    }

    #[test]
    fn quality_rows_follow_the_saved_choices_and_bitrate() {
        let card = ezcap();
        let running = card.modes.iter().find(|m| m.text() == "1920x1080@60").unwrap().clone();
        let mut live = Live::default();
        let rows = quality_rows(QualityFrom::Device(&card, &running, QualitySource::Preview), &live);
        assert_eq!(rows.name.as_deref(), Some(card.name.as_str()));
        assert!(rows.preview && rows.auto);
        assert_eq!((rows.width, rows.height, rows.fps), (1920, 1080, 60));
        assert_eq!((rows.resolution, rows.rate), (0, 0));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
        assert_eq!(rows.per_viewer, record::bitrate::mbps_per_viewer(rows.kbps));
        // Lower choices: their items, and the automatic bitrate for them.
        live.resolution = Some(720);
        live.fps = Some(30);
        let rows = quality_rows(QualityFrom::Device(&card, &running, QualitySource::Preview), &live);
        assert_eq!((rows.resolution, rows.rate), (1, 1));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(720, 30));
        // Above the source (the preview went down to 720p): the source's.
        let small = card
            .modes
            .iter()
            .find(|m| m.height == 720 && m.fps_f64() > 59.0)
            .unwrap()
            .clone();
        live.resolution = Some(1080);
        live.fps = Some(60);
        let rows = quality_rows(QualityFrom::Device(&card, &small, QualitySource::Preview), &live);
        assert_eq!((rows.resolution, rows.rate), (0, 0));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(720, 60));
        // Another device: no Preview tag.
        let rows = quality_rows(QualityFrom::Device(&card, &running, QualitySource::Device), &live);
        assert!(!rows.preview);
        assert_eq!(rows.source, Some(QualitySource::Device));
        // A manual bitrate.
        live.bitrate = Some(8);
        let rows = quality_rows(QualityFrom::Device(&card, &running, QualitySource::Device), &live);
        assert!(!rows.auto);
        assert_eq!((rows.kbps, rows.per_viewer), (8000, 8.1));
        // No device: no items, 1080p60's automatic bitrate.
        live.bitrate = None;
        let rows = quality_rows(QualityFrom::None, &live);
        assert_eq!((rows.name, rows.source, rows.resolutions.len()), (None, None, 0));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
    }

    #[test]
    fn a_screen_offers_native_then_the_steps_below_it() {
        let name = ShownName::Given("27G2G4".into());
        let screen = |height, fps| QualityFrom::Screen {
            name: &name,
            width: height * 16 / 9,
            height,
            fps,
        };
        let mut live = Live::default();
        let rows = quality_rows(screen(1080, 144), &live);
        assert_eq!((rows.name, rows.screen.as_ref()), (None, Some(&name)));
        assert_eq!(rows.source, Some(QualitySource::Screen));
        assert!(!rows.preview);
        assert_eq!(rows.resolutions, [None, Some(720), Some(480)]);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        assert_eq!((rows.resolution, rows.rate), (0, 0));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 144));
        // A 1440p screen offers 1080p; the choices and their bitrate.
        live.resolution = Some(1080);
        live.fps = Some(60);
        let rows = quality_rows(screen(1440, 144), &live);
        assert_eq!(rows.resolutions, [None, Some(1080), Some(720), Some(480)]);
        assert_eq!((rows.resolution, rows.rate), (1, 2));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
        // Above a 720p60 window: its native items, never scaled up.
        let rows = quality_rows(screen(720, 60), &live);
        assert_eq!(rows.resolutions, [None, Some(480)]);
        assert_eq!(rows.rates, [None, Some(30)]);
        assert_eq!((rows.resolution, rows.rate), (0, 0));
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(720, 60));
        // Not known yet (a portal source before it plays): "Native" and every step, 1080p60's
        // bitrate unless a step is chosen.
        let rows = quality_rows(screen(0, 0), &Live::default());
        assert_eq!(rows.resolutions, [None, Some(1440), Some(1080), Some(720), Some(480)]);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
        let rows = quality_rows(screen(0, 0), &live);
        assert_eq!((rows.resolution, rows.rate), (2, 2));
    }

    #[test]
    fn the_largest_mode_is_the_tallest_then_the_fastest() {
        let card = ezcap();
        let largest = largest_mode(&card.modes).unwrap();
        assert!(card.modes.iter().all(|m| m.height <= largest.height));
        assert!(
            card.modes
                .iter()
                .filter(|m| m.height == largest.height)
                .all(|m| m.fps_f64() <= largest.fps_f64())
        );
        assert_eq!(largest_mode(&[]), None);
    }

    #[test]
    fn typed_mbps_stays_within_one_to_fifty() {
        assert_eq!(typed_mbps("8"), Some(8));
        assert_eq!(typed_mbps(" 7,6 "), Some(8));
        assert_eq!(typed_mbps("0"), Some(1));
        assert_eq!(typed_mbps("80"), Some(50));
        assert_eq!(typed_mbps("abc"), None);
        assert_eq!(typed_mbps(""), None);
    }

    #[test]
    fn the_preview_device_saves_as_empty() {
        assert_eq!(panel_common::device_choice("a", Some("a")), "");
        assert_eq!(panel_common::device_choice("b", Some("a")), "b");
        assert_eq!(panel_common::device_choice("b", None), "b");
    }

    fn found() -> Found {
        Found {
            upnp_enabled: true,
            port: 8787,
            local_ipv4: Some("192.168.0.10".parse().unwrap()),
            ..Found::default()
        }
    }

    #[test]
    fn link_row_shows_the_stun_address_with_the_amber_tag() {
        let found = Found {
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, false);
        assert_eq!(row.paths, vec![LiveLink::Ipv4, LiveLink::Local]);
        assert_eq!(row.current, 0);
        assert_eq!(row.url, "http://203.0.113.7:8787");
        assert_eq!(row.tag, LinkTag::NoUpnpKnown);
        assert_eq!(row.card, None);
        assert!(row.copy);
    }

    #[test]
    fn link_row_without_an_address_is_unknown_with_its_card() {
        let row = link_row(&found(), LiveLink::Ipv4, false);
        assert_eq!(row.url, "");
        assert_eq!(row.tag, LinkTag::NoUpnp);
        assert_eq!(row.card, Some(Card::NoUpnp));
        assert!(!row.copy && !row.unknown);
    }

    #[test]
    fn link_row_waits_for_the_lookup_before_its_tag_and_card() {
        let row = link_row(&found(), LiveLink::Ipv4, true);
        assert_eq!(row.url, "");
        assert_eq!(row.tag, LinkTag::None);
        assert_eq!(row.card, None);
        assert!(!row.copy && row.unknown);
        // A known address keeps its state while a new lookup runs.
        let held = Found {
            port_held_elsewhere: true,
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&held, LiveLink::Ipv4, true);
        assert_eq!(row.tag, LinkTag::PortClosed);
        assert_eq!(row.card, Some(Card::PortClosed));
        assert!(!row.unknown);
        // Only the IPv4 address is looked up.
        let offline = Found {
            local_ipv4: None,
            ..Found::default()
        };
        let row = link_row(&offline, LiveLink::Local, true);
        assert!(!row.copy && !row.unknown);
    }

    #[test]
    fn link_row_public_address_has_no_tag() {
        let found = Found {
            public_address: Some("me.example.org".into()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, true);
        assert_eq!(row.url, "http://me.example.org:8787");
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
    }

    #[test]
    fn link_row_local_network_and_a_missing_ipv6() {
        let row = link_row(&found(), LiveLink::Local, false);
        assert_eq!(row.current, 1);
        assert_eq!(row.url, "http://192.168.0.10:8787");
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
        // IPv6 saved but not offered: IPv4 shows.
        assert_eq!(link_row(&found(), LiveLink::Ipv6, false).current, 0);
        let with_ipv6 = Found {
            global_ipv6: Some("2001:db8::1".parse().unwrap()),
            ..found()
        };
        let row = link_row(&with_ipv6, LiveLink::Ipv6, false);
        assert_eq!(row.paths, vec![LiveLink::Ipv4, LiveLink::Ipv6, LiveLink::Local]);
        assert_eq!(row.url, "http://[2001:db8::1]:8787");
        assert_eq!(picked_link(&row, 2), Some(LiveLink::Local));
        assert_eq!(picked_link(&row, 3), None);
    }

    #[test]
    fn link_row_upnp_off_hides_the_tag() {
        let found = Found {
            upnp_enabled: false,
            stun: Some("203.0.113.7".parse().unwrap()),
            ..found()
        };
        let row = link_row(&found, LiveLink::Ipv4, false);
        assert_eq!(row.tag, LinkTag::None);
        assert!(row.copy);
    }
}
