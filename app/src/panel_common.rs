//! What the Record and Stream panels share (direct link tasks: the Stream panel reuses the Record
//! panel's rows): the Source category's device rows and the rule that saves a picked device.
//! Each panel decides which device is chosen and which mode a device shows; the rows are built
//! here, without Slint.

use capture::Device;
use settings::{AudioSource, AudioSourceKind, RECORD_SOURCES_LIMIT};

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

/// Whether a source of `kind` and `id` is in the list.
pub fn listed(sources: &[AudioSource], kind: AudioSourceKind, id: &str) -> bool {
    sources.iter().any(|s| s.kind == kind && s.id == id)
}

/// Adds an input at the end of the list (above **+ Add**) at 100 %; refused when it is listed
/// already or the list is full (recording FR-017, direct link FR-009).
pub fn add_input(sources: &mut Vec<AudioSource>, id: &str, name: &str) -> bool {
    if sources.len() >= RECORD_SOURCES_LIMIT || listed(sources, AudioSourceKind::Input, id) {
        return false;
    }
    sources.push(AudioSource {
        kind: AudioSourceKind::Input,
        id: id.to_string(),
        name: name.to_string(),
        volume: settings::DEFAULT_RECORD_VOLUME,
    });
    true
}

/// Takes a source out of the list by kind and id (a second click in an Add sheet); false when it
/// is not listed.
pub fn remove_listed(sources: &mut Vec<AudioSource>, kind: AudioSourceKind, id: &str) -> bool {
    let before = sources.len();
    sources.retain(|s| !(s.kind == kind && s.id == id));
    sources.len() != before
}

/// Removes the source at `index`; false past the end.
pub fn remove_source(sources: &mut Vec<AudioSource>, index: usize) -> bool {
    if index >= sources.len() {
        return false;
    }
    sources.remove(index);
    true
}

/// Moves the source at `from` to `to` (a grip's drag or Alt+Up/Alt+Down); false when either is
/// past the end or they are the same.
pub fn move_source(sources: &mut Vec<AudioSource>, from: usize, to: usize) -> bool {
    let len = sources.len();
    if from >= len || to >= len || from == to {
        return false;
    }
    let source = sources.remove(from);
    sources.insert(to, source);
    true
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
