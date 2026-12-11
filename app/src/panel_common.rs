//! What the Record and Stream panels share (direct link tasks: the Stream panel reuses the Record
//! panel's rows): the Source category's device rows and the rule that saves a picked device.
//! Each panel decides which device is chosen and which mode a device shows; the rows are built
//! here, without Slint.

use capture::Device;

use crate::preview::{self, Item};

/// One row of the Source category's **Devices** tab (recording FR-007, direct link FR-007).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceRow {
    pub id: String,
    /// The device's name, the mode it will run in and that mode's tags, as the toolbar's device
    /// menu shows them; `current` marks the chosen device (the orange check).
    pub item: Item,
    /// The preview's device: the **Preview** tag.
    pub preview: bool,
}

/// The **Devices** tab's rows: every listed device with the mode `mode` gives it (its stored mode
/// text, given the device and whether it is the preview's), `chosen` marked. An empty list is the
/// panel's "No devices" state.
pub fn device_rows<'a>(
    devices: &[Device],
    preview: Option<&str>,
    chosen: Option<&str>,
    mode: impl Fn(&Device, bool) -> Option<&'a str>,
) -> Vec<DeviceRow> {
    devices
        .iter()
        .map(|device| {
            let previews = preview == Some(device.id.as_str());
            DeviceRow {
                id: device.id.clone(),
                item: preview::device_item(device, mode(device, previews), chosen == Some(device.id.as_str())),
                preview: previews,
            }
        })
        .collect()
}

/// The device saved for a picked device (`recording.device`, `live.device`): empty for the
/// preview's device, so the panel follows the preview's device as by default; else the device's
/// id (recording FR-007, FR-014; direct link FR-007).
pub fn device_choice(picked: &str, preview: Option<&str>) -> String {
    if preview == Some(picked) {
        String::new()
    } else {
        picked.to_string()
    }
}
