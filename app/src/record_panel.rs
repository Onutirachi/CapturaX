//! The Record panel's models (recording plan "App"): what its rows show, built from the app's state
//! and the settings, without Slint; app.rs turns them into the panel's models.

use capture::Device;
use settings::{RecordSource, Settings};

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
}
