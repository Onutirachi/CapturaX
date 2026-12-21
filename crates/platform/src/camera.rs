//! Who uses a camera (device preview FR-019, research R6).

use crate::os;

/// Whether another program is streaming from the device (a capture device id as GStreamer gives it,
/// `mf:<symbolic link>` on Windows). Waits up to 500 ms for the system's answer; false with none.
/// Always false on Linux, where the open error itself says it (`RESOURCE/BUSY`).
pub fn camera_used_by_others(device_id: &str) -> bool {
    os::camera::used_by_others(device_id)
}
