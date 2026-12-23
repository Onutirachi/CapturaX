//! What the Record and Stream panels share (code structure T035, hygiene B3; direct link tasks:
//! the Stream panel reuses the Record panel's rows): the Source category's device rows and the
//! rule that saves a picked device, the source tabs' cards ([`cards`]), the Audio list and its
//! edits ([`audio`]), the Quality rows' types ([`quality`]), the pipeline both run and its
//! stats line ([`running`], T037) and the Slint side both panels bind the same way ([`ui`]). Each
//! panel decides which device is chosen and which mode a device shows, and builds its own Quality
//! rows; the rows and cards are built here, without Slint (but [`ui`] and [`running`]).

pub mod audio;
pub mod cards;
pub mod quality;
pub mod running;
pub mod source;
pub mod ui;

use capture::Device;
use settings::RecordSource;

use crate::features::preview::logic::{self as preview, Item};

/// The panel a shared row or callback belongs to: only one panel is open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Record,
    Stream,
}

impl Panel {
    /// The panel whose Source category chooses `consumer`'s source.
    pub fn of(consumer: crate::services::screens::Consumer) -> Self {
        match consumer {
            crate::services::screens::Consumer::Recording => Panel::Record,
            crate::services::screens::Consumer::Live => Panel::Stream,
        }
    }
}

/// The device the panel's settings choose: its `device`, or the preview's when that is empty;
/// none when the panel's source is not a device.
pub fn chosen_device<'a>(source: RecordSource, device: &'a str, preview: Option<&'a str>) -> Option<&'a str> {
    if source != RecordSource::Device {
        return None;
    }
    if device.is_empty() { preview } else { Some(device) }
}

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
