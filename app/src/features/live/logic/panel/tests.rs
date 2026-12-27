//! The Stream panel's rows and choices (code structure T038; from app/src/stream_panel.rs).

use super::*;

fn recorded(text: &str) -> Device {
    capture::recorded::device(text).expect("a recorded device")
}

fn c920() -> Device {
    recorded(include_str!(
        "../../../../../../crates/capture/tests/data/c920-windows.txt"
    ))
}

fn ezcap() -> Device {
    recorded(include_str!(
        "../../../../../../crates/capture/tests/data/ezcap-linux.txt"
    ))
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
    settings.live.source = settings::RecordSource::Screen;
    let shown = rows(&device_rows(&list, Some(&card.id), false, &settings));
    assert!(shown.iter().all(|(_, chosen, _)| !chosen));
    // A window picked in this run: none chosen, the Preview tag stays.
    settings.live.source = settings::RecordSource::Device;
    let shown = rows(&device_rows(&list, Some(&card.id), true, &settings));
    assert_eq!(shown, [(cam.id.clone(), false, false), (card.id.clone(), false, true)]);
    // A saved device not listed: none chosen.
    settings.live.source = settings::RecordSource::Device;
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
        assert!(audio::push_input(&mut live.sources, &format!("in{n}"), "In"));
    }
    assert!(audio_rows(&[], &[], &with_live(live.clone()), None).full);
    assert!(!audio::push_input(&mut live.sources, "more", "In"));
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
    use crate::panels::audio::{AppChoice, add_app, exclude_app, set_in_system};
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
    use crate::panels::audio::{InputChoice, add_input, exclude_app, window_audio};
    let mut settings = Settings::default();
    settings.live.system_volume = 70;
    audio::push_input(&mut settings.live.sources, "mic", "Microphone");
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
            &crate::panels::audio::AppChoice {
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
    let device = |mode: &capture::Mode, preview| QualitySource::Device {
        id: card.id.clone(),
        name: card.name.clone(),
        preview,
        mode: Some(mode.clone()),
    };
    let mut live = Live::default();
    let rows = quality_rows(device(&running, true), &live, None);
    assert_eq!(rows.source, device(&running, true));
    assert_eq!(rows.source.rate_text(), "60");
    assert!(rows.auto);
    assert_eq!((rows.resolution, rows.rate), (0, 0));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
    assert_eq!(per_viewer(&rows), record::bitrate::mbps_per_viewer(rows.kbps));
    // Lower choices: their items, and the automatic bitrate for them.
    live.resolution = Some(720);
    live.fps = Some(30);
    let rows = quality_rows(device(&running, true), &live, None);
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
    let rows = quality_rows(device(&small, true), &live, None);
    assert_eq!((rows.resolution, rows.rate), (0, 0));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(720, 60));
    // A manual bitrate.
    live.bitrate = Some(8);
    let rows = quality_rows(device(&running, false), &live, None);
    assert!(!rows.auto);
    assert_eq!((rows.kbps, per_viewer(&rows)), (8000, 8.1));
    // No device: no items, 1080p60's automatic bitrate.
    live.bitrate = None;
    let rows = quality_rows(QualitySource::None, &live, None);
    assert_eq!((rows.source, rows.resolutions.len()), (QualitySource::None, 0));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
}

fn per_viewer(rows: &QualityRows) -> f64 {
    let PanelRows::Stream { per_viewer } = rows.panel else {
        panic!("the Stream panel's rows: {rows:?}");
    };
    per_viewer
}

#[test]
fn a_screen_offers_native_then_the_steps_below_it() {
    let name = crate::features::recording::logic::ShownName::Given("27G2G4".into());
    let screen = |height, fps| QualitySource::Screen {
        name: name.clone(),
        width: height * 16 / 9,
        height,
        fps,
    };
    let mut live = Live::default();
    let rows = quality_rows(screen(1080, 144), &live, None);
    assert_eq!(rows.source, screen(1080, 144));
    assert_eq!(rows.source.rate_text(), "144");
    assert_eq!(rows.resolutions, [None, Some(720), Some(480)]);
    assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
    assert_eq!((rows.resolution, rows.rate), (0, 0));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 144));
    // A 1440p screen offers 1080p; the choices and their bitrate.
    live.resolution = Some(1080);
    live.fps = Some(60);
    let rows = quality_rows(screen(1440, 144), &live, None);
    assert_eq!(rows.resolutions, [None, Some(1080), Some(720), Some(480)]);
    assert_eq!((rows.resolution, rows.rate), (1, 2));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
    // Above a 720p60 window: its native items, never scaled up.
    let rows = quality_rows(screen(720, 60), &live, None);
    assert_eq!(rows.resolutions, [None, Some(480)]);
    assert_eq!(rows.rates, [None, Some(30)]);
    assert_eq!((rows.resolution, rows.rate), (0, 0));
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(720, 60));
    // Not known yet (a portal source before it plays): "Native" and every step, 1080p60's
    // bitrate unless a step is chosen.
    let rows = quality_rows(screen(0, 0), &Live::default(), None);
    assert_eq!(rows.resolutions, [None, Some(1440), Some(1080), Some(720), Some(480)]);
    assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
    assert_eq!(rows.kbps, record::bitrate::live_auto_kbps(1080, 60));
    let rows = quality_rows(screen(0, 0), &live, None);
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
    assert_eq!(
        crate::panels::quality::typed_mbps("8", settings::LIVE_BITRATE_MBPS),
        Some(8)
    );
    assert_eq!(
        crate::panels::quality::typed_mbps(" 7,6 ", settings::LIVE_BITRATE_MBPS),
        Some(8)
    );
    assert_eq!(
        crate::panels::quality::typed_mbps("0", settings::LIVE_BITRATE_MBPS),
        Some(1)
    );
    assert_eq!(
        crate::panels::quality::typed_mbps("80", settings::LIVE_BITRATE_MBPS),
        Some(50)
    );
    assert_eq!(
        crate::panels::quality::typed_mbps("abc", settings::LIVE_BITRATE_MBPS),
        None
    );
    assert_eq!(
        crate::panels::quality::typed_mbps("", settings::LIVE_BITRATE_MBPS),
        None
    );
}

#[test]
fn the_preview_device_saves_as_empty() {
    assert_eq!(panels::device_choice("a", Some("a")), "");
    assert_eq!(panels::device_choice("b", Some("a")), "b");
    assert_eq!(panels::device_choice("b", None), "b");
}

/// The size the panel warns of for `source` as `listed`, and the size of the live's plan from a
/// picture of `opened`.
fn warned_and_made(listed: &Listed, settings: &Settings, facts: &Facts, opened: (u32, u32)) -> [Option<(u32, u32)>; 2] {
    let outs = Panel::default().screens(Some(listed), settings, facts);
    let [Out::Do(Command::ShowQuality(rows))] = outs.as_slice() else {
        panic!("the rows: {outs:?}");
    };
    let encoder = facts.recording.live_encoder.clone().unwrap();
    let source = recording::screen_video(opened.0, opened.1, 60, record::pipeline::InputMemory::System);
    let lower = super::super::lower_video(&source, settings.live.resolution, settings.live.fps);
    let chosen = lower.map_or(opened, |lower| (lower.width, lower.height));
    let on_bytes: record::pipeline::OnBytes = std::sync::Arc::new(|_: &[u8]| {});
    let plan = super::super::plan(&source, lower, encoder, None, Vec::new(), on_bytes);
    assert_eq!(rows.kbps, plan.bitrate_kbps);
    let made = (plan.width, plan.height);
    [
        rows.reduced.map(|reduced| reduced.size),
        (made != chosen).then_some(made),
    ]
}

fn h264() -> Facts {
    use record::encoders::{Codec, Encoder, Vendor};
    let mut facts = Facts::default();
    facts.recording.live_encoder = Some(Encoder::new(Codec::H264, "nvh264enc", Vendor::Nvidia));
    facts
}

#[test]
fn the_size_warned_of_is_the_size_the_live_makes() {
    for (size, resolution, want) in [
        ((5120, 1440), None, Some((4096, 1152))),
        ((7680, 2160), Some(1440), Some((4096, 1152))),
        ((5120, 1440), Some(1080), None),
        ((4096, 2560), None, Some((3884, 2428))),
        ((3840, 2160), None, None),
        ((2160, 3840), None, None),
    ] {
        let listed = Listed {
            screens: vec![platform::capture::Screen {
                path: "wide".into(),
                model: "Wide".into(),
                left: 0,
                top: 0,
                width: size.0,
                height: size.1,
                refresh_hz: 60,
                handle: 1,
            }],
            windows: Vec::new(),
            portal: false,
            device: None,
        };
        let mut settings = Settings::default();
        settings.live.source = settings::RecordSource::Screen;
        settings.live.screen = "wide".into();
        settings.live.resolution = resolution;
        let shown = warned_and_made(&listed, &settings, &h264(), size);
        assert_eq!(shown, [want, want], "{size:?} at {resolution:?}");
    }
}
