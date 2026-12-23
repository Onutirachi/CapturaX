//! The Record panel's models (recording plan "App"): what its Devices tab and Quality category
//! show, built from the app's state and the settings, without Slint; app.rs turns them into the
//! panel's models. What both panels share is in app/src/panels/.

use capture::Device;
use settings::{Recording, Settings};

use crate::features::preview::logic::{self as preview, Item};
use crate::features::recording::logic as recording;
use crate::panels::quality::{PanelRows, QualityRows, QualitySource};
use crate::panels::{self, DeviceRow};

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
            panels::chosen_device(settings.recording.source, &settings.recording.device, preview)
        }
    });
    panels::device_rows(devices, preview, chosen, |device, previews| {
        crate::features::recording::logic::device_open_choice(settings.device(&device.id), previews).0
    })
}

/// The Record panel's Quality source (FR-023): the source and, for a device, its Mode items as
/// the toolbar's (the choice it records in marked) and its Color range choice. The preview's
/// device shows the preview's choices, locked (FR-024).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceQuality {
    pub source: QualitySource,
    pub modes: Vec<Item>,
    pub range: capture::RangeChoice,
}

impl From<QualitySource> for SourceQuality {
    /// A source with no Mode or Color range: a screen, a window, the portal's, or none.
    fn from(source: QualitySource) -> Self {
        SourceQuality {
            source,
            modes: Vec::new(),
            range: capture::RangeChoice::Auto,
        }
    }
}

/// A device's Quality source with the mode it records in: the preview's device the preview's
/// choices, another its record choices (FR-024, `recording::device_open_choice`).
pub fn device_quality(device: &Device, previews: bool, settings: &Settings) -> SourceQuality {
    let (stored, range) = recording::device_open_choice(settings.device(&device.id), previews);
    let choice = preview::mode_choice(device, stored);
    SourceQuality {
        source: QualitySource::Device {
            id: device.id.clone(),
            name: device.name.clone(),
            preview: previews,
            mode: capture::mode::resolve(&choice, &device.modes, device.signal),
        },
        modes: preview::mode_items(device, &choice),
        range: preview::range_choice(range),
    }
}

/// The audio tracks a recording with `settings` has: the Mix and each source, none without a
/// source (FR-021).
pub fn audio_track_count(settings: &Recording) -> u32 {
    let sources = u32::try_from(recording::tracks(settings).len()).unwrap_or(u32::MAX);
    if sources == 0 { 0 } else { sources + 1 }
}

/// The Quality rows (FR-023–FR-026) for `source`, whose recorded video is `height` pixels tall at
/// `fps` (the device's mode; a screen's native size narrowed by the choices), with the encoder
/// `table`. Resolution and FPS offer the steps below a screen's native size and rate; a device
/// has its Mode instead.
pub fn quality_rows(
    source: SourceQuality,
    settings: &Recording,
    (height, fps): (u32, u32),
    table: &[record::encoders::Encoder],
) -> QualityRows {
    let SourceQuality { source, modes, range } = source;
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
        auto: settings.bitrate.is_none(),
        kbps,
        panel: PanelRows::Record {
            modes,
            range,
            codecs,
            codec,
            gb_per_hour: record::bitrate::gb_per_hour(kbps, audio_track_count(settings)),
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::recording::logic::ShownName;
    use crate::panels::quality::mbps_text;
    use settings::{AudioSource, AudioSourceKind};

    /// The Record panel's own rows: the codecs, the chosen one and the estimate.
    fn record_rows(rows: &QualityRows) -> (&[record::encoders::Encoder], usize, f64) {
        let PanelRows::Record {
            codecs,
            codec,
            gb_per_hour,
            ..
        } = &rows.panel
        else {
            panic!("the Record panel's rows: {rows:?}");
        };
        (codecs, *codec, *gb_per_hour)
    }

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
        let quality = device_quality(&card, true, &settings);
        let QualitySource::Device { preview, mode, .. } = &quality.source else {
            panic!("a device: {quality:?}");
        };
        assert!(*preview);
        assert_eq!(quality.range, capture::RangeChoice::Auto);
        let current = quality.modes.iter().find(|i| i.current).expect("a current mode");
        assert_eq!(current.text, preview::Label::Plain("1280 × 720".into()));
        assert_eq!(mode.as_ref().map(|m| (m.width, m.height)), Some((1280, 720)));
        // Another device: its record mode and range, not the preview's choice.
        let quality = device_quality(&cam, false, &settings);
        let QualitySource::Device { preview, id, mode, .. } = &quality.source else {
            panic!("a device: {quality:?}");
        };
        assert!(!*preview);
        assert_eq!(id, &cam.id);
        assert_eq!(quality.range, capture::RangeChoice::Limited);
        assert_eq!(mode.as_ref().map(|m| (m.width, m.height)), Some((1920, 1080)));
    }

    #[test]
    fn quality_rows_offer_the_steps_below_native_and_follow_the_choices() {
        let mut r = Recording {
            resolution: Some(1080),
            fps: Some(60),
            ..Recording::default()
        };
        let screen = SourceQuality::from(QualitySource::Screen {
            name: ShownName::Given("27G2G4".into()),
            width: 2560,
            height: 1440,
            fps: 144,
        });
        let rows = quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1080), Some(720)]);
        assert_eq!(rows.resolution, 1);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        assert_eq!(rows.rate, 2);
        // H.264 by default, the table's entry; automatic: 12 Mbit/s for 1080p60, with the Mix and
        // System.
        assert_eq!((record_rows(&rows).1, rows.auto, rows.kbps), (0, true, 12_000));
        assert_eq!(record_rows(&rows).2, 5.5);
        // HEVC: 8.5 Mbit/s.
        r.codec = settings::RecordCodec::Hevc;
        let rows = quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table());
        assert_eq!((record_rows(&rows).1, rows.kbps), (1, 8_500));
        // AV1 is not in the table: H.264 shows (recording::encoder).
        r.codec = settings::RecordCodec::Av1;
        assert_eq!(
            record_rows(&quality_rows(screen.clone(), &r, (1080, 60), &nvidia_table())).1,
            0
        );
        // A manual bitrate and the story's tracks (Mix, System, the card): 8 Mbit/s → 3.8 GB.
        r.bitrate = Some(8);
        r.sources = vec![input_source("HDMI")];
        let rows = quality_rows(screen, &r, (1080, 60), &nvidia_table());
        assert_eq!((rows.auto, rows.kbps, record_rows(&rows).2), (false, 8_000, 3.8));
        // A source of unknown size offers every step.
        let portal = SourceQuality::from(QualitySource::Screen {
            name: ShownName::Screen,
            width: 0,
            height: 0,
            fps: 0,
        });
        let rows = quality_rows(portal, &Recording::default(), (1080, 60), &nvidia_table());
        assert_eq!(rows.resolutions, [None, Some(1440), Some(1080), Some(720)]);
        assert_eq!(rows.rates, [None, Some(120), Some(60), Some(30)]);
        // A device has neither.
        let rows = quality_rows(QualitySource::None.into(), &Recording::default(), (1080, 60), &[]);
        assert_eq!(
            (rows.resolutions.len(), rows.rates.len(), record_rows(&rows).0.len()),
            (1, 1, 0)
        );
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
        let rows = quality_rows(QualitySource::None.into(), &r, (1080, 60), &nvidia_table());
        let estimated = record_rows(&rows).2 * 1e9 * 600.4 / 3600.0;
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
            crate::panels::quality::typed_mbps("8", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps(" 12 ", settings::RECORD_BITRATE_MBPS),
            Some(12)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("8,6", settings::RECORD_BITRATE_MBPS),
            Some(9)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("8.4", settings::RECORD_BITRATE_MBPS),
            Some(8)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("0", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("-5", settings::RECORD_BITRATE_MBPS),
            Some(1)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("400", settings::RECORD_BITRATE_MBPS),
            Some(150)
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("fast", settings::RECORD_BITRATE_MBPS),
            None
        );
        assert_eq!(
            crate::panels::quality::typed_mbps("inf", settings::RECORD_BITRATE_MBPS),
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
        assert_eq!(panels::device_choice("ezcap", Some("ezcap")), "");
        assert_eq!(panels::device_choice("c920", Some("ezcap")), "c920");
        assert_eq!(panels::device_choice("c920", None), "c920");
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
}
