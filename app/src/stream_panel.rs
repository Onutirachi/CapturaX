//! The Stream panel's models (direct link FR-007 to FR-010): what its rows show, built from the
//! app's state and `[live]`, without Slint, as app/src/record_panel.rs for the Record panel; the
//! rows both panels share come from app/src/panel_common.rs. app/src/app/stream_rows.rs turns
//! them into the panel's models.

use capture::Device;
use settings::{AudioSourceKind, Live, RECORD_SOURCES_LIMIT, RecordSource, Settings};

use crate::panel_common::{self, DeviceRow};
use crate::record_panel::{InputChoice, InputRow, SourceRow};

/// The **Devices** tab's rows (FR-007): every listed device with the mode the live would open it
/// in, the preview's stored mode (the preview's device runs in it, FR-008; another device opens
/// in it for the live). The chosen device is `live.device`, or the preview's device when that is
/// empty; none while a screen or window is the live's source or the chosen device is not listed.
/// Nothing locks during a live (FR-006).
pub fn device_rows(devices: &[Device], preview: Option<&str>, settings: &Settings) -> Vec<DeviceRow> {
    let chosen = chosen_device(preview, settings);
    panel_common::device_rows(devices, preview, chosen, |device, _| {
        settings.device(&device.id).map(|choices| choices.mode.as_str())
    })
}

/// The Audio category (FR-009): the Record panel's list without the Track column and the Mix
/// (the live has one track, the mix of every source). System's apps and **+ Add app** come with
/// US2 (T049).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioRows {
    pub system: bool,
    pub system_volume: u8,
    /// The added sources in list order (their `track` unused).
    pub sources: Vec<SourceRow>,
    /// The **Add device** sheet: every input of the computer, those in the list marked.
    pub inputs: Vec<InputRow>,
    /// 8 sources counting System: **+ Add device** is disabled ("Up to 8 sources").
    pub full: bool,
}

/// The Audio category's rows from `[live]` and the inputs present now. A source shows the name it
/// was added with, also while its input is absent.
pub fn audio_rows(inputs: &[InputChoice], live: &Live) -> AudioRows {
    AudioRows {
        system: live.system,
        system_volume: live.system_volume.min(100),
        sources: live
            .sources
            .iter()
            .map(|s| SourceRow {
                id: s.id.clone(),
                name: s.name.clone(),
                kind: s.kind,
                volume: s.volume.min(100),
                track: 0,
            })
            .collect(),
        inputs: inputs
            .iter()
            .map(|input| InputRow {
                input: input.clone(),
                listed: panel_common::listed(&live.sources, AudioSourceKind::Input, &input.id),
            })
            .collect(),
        full: live.sources.len() >= RECORD_SOURCES_LIMIT,
    }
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

/// The index in the live's mix of the source `id` (an input), from the inputs the running
/// pipeline was built with; None when it is not in it (added since: it waits for Apply).
pub fn mix_index(mixed: &[String], id: &str) -> Option<usize> {
    mixed.iter().position(|mixed| mixed == id)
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
        let shown = rows(&device_rows(&list, Some(&card.id), &Settings::default()));
        assert_eq!(shown, [(cam.id.clone(), false, false), (card.id.clone(), true, true)]);
        // Without a preview device nothing is chosen.
        let shown = rows(&device_rows(&list, None, &Settings::default()));
        assert!(shown.iter().all(|(_, chosen, tag)| !chosen && !tag));
    }

    #[test]
    fn a_saved_device_is_chosen_and_a_screen_chooses_none() {
        let (cam, card) = (c920(), ezcap());
        let list = [cam.clone(), card.clone()];
        let mut settings = Settings::default();
        settings.live.device = cam.id.clone();
        let shown = rows(&device_rows(&list, Some(&card.id), &settings));
        assert_eq!(shown, [(cam.id.clone(), true, false), (card.id.clone(), false, true)]);
        settings.live.source = RecordSource::Screen;
        let shown = rows(&device_rows(&list, Some(&card.id), &settings));
        assert!(shown.iter().all(|(_, chosen, _)| !chosen));
        // A saved device not listed: none chosen.
        settings.live.source = RecordSource::Device;
        settings.live.device = "gone".into();
        let shown = rows(&device_rows(&list, Some(&card.id), &settings));
        assert!(shown.iter().all(|(_, chosen, _)| !chosen));
    }

    #[test]
    fn each_device_shows_the_previews_stored_mode() {
        let card = ezcap();
        let mut settings = Settings::default();
        let default = device_rows(std::slice::from_ref(&card), None, &settings)[0].clone();
        let mode = card.modes.iter().find(|m| m.height == 720).expect("a 720p mode").text();
        // The recording's own mode is not the live's.
        settings.touch_device(&card.id, &card.name).record_mode = mode.clone();
        assert_eq!(device_rows(std::slice::from_ref(&card), None, &settings)[0], default);
        settings.touch_device(&card.id, &card.name).mode = mode;
        let row = &device_rows(std::slice::from_ref(&card), None, &settings)[0];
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
        let rows = audio_rows(&inputs, &live);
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
        for n in 0..RECORD_SOURCES_LIMIT {
            assert!(panel_common::add_input(&mut live.sources, &format!("in{n}"), "In"));
        }
        assert!(audio_rows(&[], &live).full);
        assert!(!panel_common::add_input(&mut live.sources, "more", "In"));
        live.system = false;
        live.system_volume = 140;
        let rows = audio_rows(&[], &live);
        assert!(!rows.system && rows.system_volume == 100);
    }

    #[test]
    fn a_source_added_since_the_start_has_no_mix_index() {
        let mixed = ["card".to_string(), "mic".to_string()];
        assert_eq!(mix_index(&mixed, "mic"), Some(1));
        assert_eq!(mix_index(&mixed, "new"), None);
    }

    #[test]
    fn the_preview_device_saves_as_empty() {
        assert_eq!(panel_common::device_choice("a", Some("a")), "");
        assert_eq!(panel_common::device_choice("b", Some("a")), "b");
        assert_eq!(panel_common::device_choice("b", None), "b");
    }
}
