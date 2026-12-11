//! The Stream panel's models (direct link FR-007 to FR-010): what its rows show, built from the
//! app's state and `[live]`, without Slint, as app/src/record_panel.rs for the Record panel; the
//! rows both panels share come from app/src/panel_common.rs. app/src/app/stream_rows.rs turns
//! them into the panel's models.

use capture::Device;
use settings::{RecordSource, Settings};

use crate::panel_common::{self, DeviceRow};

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

    #[test]
    fn the_preview_device_saves_as_empty() {
        assert_eq!(panel_common::device_choice("a", Some("a")), "");
        assert_eq!(panel_common::device_choice("b", Some("a")), "b");
        assert_eq!(panel_common::device_choice("b", None), "b");
    }
}
