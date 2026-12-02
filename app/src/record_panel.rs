//! The Record panel's models (recording plan "App"): what its rows show, built from the app's state
//! and the settings, without Slint; app.rs turns them into the panel's models.

use capture::Device;
use settings::{AudioSource, AudioSourceKind, RECORD_SOURCES_LIMIT, RecordSource, Recording, Settings};

use crate::preview::{self, Item};

/// One row of the Source category's **Devices** tab (FR-007).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRow {
    pub id: String,
    /// The device's name, the mode it will record in and that mode's tags, as the toolbar's device
    /// menu shows them; `current` marks the chosen device (the orange check).
    pub item: Item,
    /// The preview's device: the **Preview** tag.
    pub preview: bool,
}

/// The **Devices** tab's rows: every listed device with the mode it will record in. The preview's
/// device records in the preview's mode (FR-024): its stored choice, as the preview opens it;
/// another device in its default mode until US4's own record mode (T057). The chosen device is
/// the recorded one while recording, else `recording.device`, or the preview's device when that
/// is empty; none while another source kind is chosen or the chosen device is not listed. An
/// empty list is the panel's "No devices" state.
pub fn device_rows(
    devices: &[Device],
    preview: Option<&str>,
    recorded: Option<&str>,
    settings: &Settings,
) -> Vec<DeviceRow> {
    let chosen = recorded.or_else(|| chosen_device(preview, settings));
    devices
        .iter()
        .map(|device| {
            let previews = preview == Some(device.id.as_str());
            let stored = settings
                .device(&device.id)
                .filter(|_| previews)
                .map(|c| c.mode.as_str());
            DeviceRow {
                id: device.id.clone(),
                item: preview::device_item(device, stored, chosen == Some(device.id.as_str())),
                preview: previews,
            }
        })
        .collect()
}

/// The device the settings choose: `recording.device`, or the preview's when it is empty.
fn chosen_device<'a>(preview: Option<&'a str>, settings: &'a Settings) -> Option<&'a str> {
    if settings.recording.source != RecordSource::Device {
        return None;
    }
    if settings.recording.device.is_empty() {
        preview
    } else {
        Some(&settings.recording.device)
    }
}

/// The `recording.device` saved for a picked device: empty for the preview's device, so the
/// recording follows the preview's device as by default; else the device's id (FR-007, FR-014).
pub fn device_choice(picked: &str, preview: Option<&str>) -> String {
    if preview == Some(picked) {
        String::new()
    } else {
        picked.to_string()
    }
}

/// An audio input of the computer, as **+ Add** offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputChoice {
    pub id: String,
    pub name: String,
}

/// The Audio category (FR-016, FR-017): System, the sources the user added and what **+ Add**
/// offers.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioRows {
    /// System's switch and volume.
    pub system: bool,
    pub system_volume: u8,
    /// The apps left out of System, by name, joined ("Discord"); empty when none.
    pub excluded: String,
    /// The added sources in list (track) order.
    pub sources: Vec<SourceRow>,
    /// **+ Add**'s Inputs group: every input of the computer not in the list, in the system's
    /// order (FR-017); nothing is added by itself (FR-018).
    pub inputs: Vec<InputChoice>,
    /// 8 sources counting System: **+ Add** is disabled ("Up to 8 sources").
    pub full: bool,
}

/// An added source's row: its name, its kind under it, its volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRow {
    pub name: String,
    pub kind: AudioSourceKind,
    pub volume: u8,
}

/// The Audio category's rows from the settings and the inputs present now. A source shows the
/// name it was added with, also while its input is absent.
pub fn audio_rows(inputs: &[InputChoice], settings: &Settings) -> AudioRows {
    let r = &settings.recording;
    AudioRows {
        system: r.system,
        system_volume: r.system_volume.min(100),
        excluded: excluded_names(r),
        sources: r
            .sources
            .iter()
            .map(|s| SourceRow {
                name: s.name.clone(),
                kind: s.kind,
                volume: s.volume.min(100),
            })
            .collect(),
        inputs: inputs
            .iter()
            .filter(|input| !listed(r, AudioSourceKind::Input, &input.id))
            .cloned()
            .collect(),
        full: r.sources.len() >= RECORD_SOURCES_LIMIT,
    }
}

/// The excluded apps' names: a known app's name, else its key with a capital first letter.
fn excluded_names(r: &Recording) -> String {
    r.exclude
        .iter()
        .map(|key| {
            r.apps.iter().find(|app| &app.key == key).map_or_else(
                || {
                    let mut chars = key.chars();
                    chars
                        .next()
                        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
                },
                |app| app.name.clone(),
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn listed(r: &Recording, kind: AudioSourceKind, id: &str) -> bool {
    r.sources.iter().any(|s| s.kind == kind && s.id == id)
}

/// Adds an input at the end of the list (above **+ Add**) at 100 %; refused when it is listed
/// already or the list is full (FR-017).
pub fn add_input(r: &mut Recording, input: &InputChoice) -> bool {
    if r.sources.len() >= RECORD_SOURCES_LIMIT || listed(r, AudioSourceKind::Input, &input.id) {
        return false;
    }
    r.sources.push(AudioSource {
        kind: AudioSourceKind::Input,
        id: input.id.clone(),
        name: input.name.clone(),
        volume: settings::DEFAULT_RECORD_VOLUME,
    });
    true
}

/// Removes the source at `index`; false past the end.
pub fn remove_source(r: &mut Recording, index: usize) -> bool {
    if index >= r.sources.len() {
        return false;
    }
    r.sources.remove(index);
    true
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
        let shown = rows(&device_rows(&list, Some(&card.id), None, &Settings::default()));
        assert_eq!(shown[0].0, cam.id);
        assert_eq!((shown[0].2, shown[0].3), (false, false));
        assert_eq!(shown[1].0, card.id);
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
        assert_eq!((shown[1].2, shown[1].3), (true, true));
        // The row reads as the device menu's: name and tags.
        let row = &device_rows(&list, Some(&card.id), None, &Settings::default())[1];
        assert_eq!(row.item.text, preview::Label::Plain(card.name.clone()));
        assert!(row.item.tags.is_some());
        // No preview device: nothing chosen, nothing tagged.
        let shown = rows(&device_rows(&list, None, None, &Settings::default()));
        assert!(shown.iter().all(|r| !r.2 && !r.3));
    }

    #[test]
    fn only_the_previews_device_follows_its_stored_mode() {
        let (cam, card) = (c920(), ezcap());
        let mut settings = Settings::default();
        settings.touch_device(&card.id, &card.base_name).mode = "1280x720@60".into();
        settings.touch_device(&cam.id, &cam.base_name).mode = "auto-max-fps".into();
        let list = [cam.clone(), card.clone()];
        let shown = rows(&device_rows(&list, Some(&card.id), None, &settings));
        assert_eq!(shown[1].1, "1280 × 720 60 FPS");
        // The C920 is not the preview's: its default (Auto max resolution), not its stored mode.
        assert_eq!(shown[0].1, "auto-max-resolution · 1920 × 1080 30 FPS");
        // With the C920 in the preview, its stored mode and the ezcap's default.
        let shown = rows(&device_rows(&list, Some(&cam.id), None, &settings));
        assert_eq!(shown[0].1, "auto-max-fps · 1920 × 1080 30 FPS");
        assert_eq!(shown[1].1, "1920 × 1080 60 FPS");
    }

    #[test]
    fn the_saved_choice_wins_over_the_preview() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let mut settings = Settings::default();
        settings.recording.device = cam.id.clone();
        let shown = rows(&device_rows(&list, Some(&card.id), None, &settings));
        assert_eq!((shown[0].2, shown[1].2), (true, false));
        assert!(shown[1].3);
        // The chosen device unplugged: nothing chosen.
        let shown = rows(&device_rows(
            std::slice::from_ref(&card),
            Some(&card.id),
            None,
            &settings,
        ));
        assert!(!shown[0].2);
        // A screen chosen: no device row is.
        settings.recording.device.clear();
        settings.recording.source = RecordSource::Screen;
        let shown = rows(&device_rows(&list, Some(&card.id), None, &settings));
        assert!(shown.iter().all(|r| !r.2));
    }

    #[test]
    fn while_recording_the_recorded_device_is_chosen() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        // Recording the ezcap that followed the preview, which has moved to the C920.
        let shown = rows(&device_rows(&list, Some(&cam.id), Some(&card.id), &Settings::default()));
        assert_eq!((shown[0].2, shown[1].2), (false, true));
        assert_eq!((shown[0].3, shown[1].3), (true, false));
    }

    #[test]
    fn no_devices_no_rows() {
        assert!(device_rows(&[], None, None, &Settings::default()).is_empty());
    }

    #[test]
    fn picking_the_previews_device_follows_the_preview() {
        assert_eq!(device_choice("ezcap", Some("ezcap")), "");
        assert_eq!(device_choice("c920", Some("ezcap")), "c920");
        assert_eq!(device_choice("c920", None), "c920");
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

    #[test]
    fn at_first_system_alone_and_every_input_offered() {
        let rows = audio_rows(&inputs(), &Settings::default());
        assert!(rows.system);
        assert_eq!(rows.system_volume, 100);
        assert_eq!(rows.excluded, "Discord");
        assert!(rows.sources.is_empty());
        assert_eq!(rows.inputs, inputs());
        assert!(!rows.full);
    }

    #[test]
    fn an_added_input_leaves_the_menu_and_joins_the_list() {
        let mut settings = Settings::default();
        assert!(add_input(&mut settings.recording, &inputs()[1]));
        // Twice: refused, the list unchanged.
        assert!(!add_input(&mut settings.recording, &inputs()[1]));
        assert!(add_input(&mut settings.recording, &inputs()[0]));
        let rows = audio_rows(&inputs(), &settings);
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
        assert_eq!(rows.inputs, [inputs()[2].clone()]);
        let saved = &settings.recording.sources[0];
        assert_eq!((saved.id.as_str(), saved.volume), ("card", 100));
    }

    #[test]
    fn an_absent_input_keeps_its_row_and_name() {
        let mut settings = Settings::default();
        add_input(&mut settings.recording, &inputs()[1]);
        // The card unplugged: its row stays, named as added; it is not offered.
        let rows = audio_rows(&inputs()[..1], &settings);
        assert_eq!(rows.sources[0].name, "HDMI (ezcap Live GAMER ULTRA)");
        assert_eq!(rows.inputs, [inputs()[0].clone()]);
    }

    #[test]
    fn eight_sources_counting_system_fill_the_list() {
        let mut settings = Settings::default();
        for n in 0..RECORD_SOURCES_LIMIT {
            assert!(!audio_rows(&[], &settings).full);
            assert!(add_input(&mut settings.recording, &input(&format!("in{n}"), "In")));
        }
        assert_eq!(settings.recording.sources.len() + 1, 8);
        assert!(audio_rows(&[], &settings).full);
        assert!(!add_input(&mut settings.recording, &input("one-more", "In")));
        // A removal frees a place.
        assert!(remove_source(&mut settings.recording, 0));
        assert!(!audio_rows(&[], &settings).full);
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
        // The removed input is offered again.
        assert!(audio_rows(&inputs(), &settings).inputs.contains(&inputs()[1]));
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
        let rows = audio_rows(&[], &settings);
        assert!(!rows.system);
        assert_eq!(rows.system_volume, 40);
        assert_eq!(rows.excluded, "Discord, OBS Studio");
        settings.recording.exclude.clear();
        assert_eq!(audio_rows(&[], &settings).excluded, "");
    }
}
