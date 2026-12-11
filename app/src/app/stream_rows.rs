//! The Stream panel's rows (direct link T031–T033), the twin of the Record panel's wiring: the
//! models of app/src/stream_panel.rs shown in the panel's global `Stream`, and the picks made
//! there saved in `[live]`. Nothing locks during a live (FR-006): a pick is saved at once; Apply
//! (US4) decides when it reaches a live that runs.

use slint::Global;

use super::App;
use crate::panel_common::{self, DeviceRow};
use crate::ui::{MenuItem, RecordDevice, Stream, Texts};

/// The rows last shown, whose picks index them.
#[derive(Default)]
pub struct StreamRows {
    devices: Option<Vec<DeviceRow>>,
}

impl App {
    /// Shows the Source category's device rows when they changed (FR-007): a device came or left,
    /// the preview's device or its mode changed, a choice was saved. Called with the Record
    /// panel's rows, which change on the same events.
    pub(super) fn show_stream_devices(&mut self) {
        let rows = crate::stream_panel::device_rows(self.preview.devices(), self.previews_device(), &self.store.get());
        if self.stream_rows.devices.as_ref() == Some(&rows) {
            return;
        }
        let texts = Texts::get(&self.ui.app);
        let model: Vec<RecordDevice> = rows
            .iter()
            .map(|row| RecordDevice {
                item: MenuItem {
                    checked: row.item.current,
                    ..crate::ui::menu_item(&row.item, &texts)
                },
                preview: row.preview,
            })
            .collect();
        Stream::get(&self.ui.app).set_devices(slint::ModelRc::new(slint::VecModel::from(model)));
        self.stream_rows.devices = Some(rows);
        self.request_redraw();
    }

    /// A device picked in the Devices tab: saved as the live's source, the preview's device as
    /// empty so the live follows the preview's device (FR-007).
    pub(super) fn pick_stream_device(&mut self, index: usize) {
        let Some(id) = self
            .stream_rows
            .devices
            .as_ref()
            .and_then(|rows| rows.get(index))
            .map(|row| row.id.clone())
        else {
            return;
        };
        let device = panel_common::device_choice(&id, self.previews_device());
        self.store.update(|s| {
            s.live.source = settings::RecordSource::Device;
            s.live.device = device;
        });
        self.show_stream_devices();
    }
}
