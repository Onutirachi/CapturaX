//! Who uses a camera (device preview FR-019, research R6).

use crate::os;

/// Whether another program is streaming from the device (a capture device id as GStreamer gives it,
/// `mf:<symbolic link>` on Windows). Waits up to 500 ms for the system's answer; false with none.
/// Always false on Linux, where the open error itself says it (`RESOURCE/BUSY`).
pub fn camera_used_by_others(device_id: &str) -> bool {
    os::camera::used_by_others(device_id)
}

/// The size and rate a camera has now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraFormat {
    pub width: u32,
    pub height: u32,
    /// The time between two frames, in units of 100 ns.
    pub interval_100ns: i32,
}

/// The format a camera of the older Windows interface has now (its capture id, `mf:@device:…`), which
/// may be the only one it accepts (compatibility FR-011). Loads the camera's filter without playing
/// it. None for every other device, and always on Linux.
pub fn camera_current_format(device_id: &str) -> Option<CameraFormat> {
    os::camera::current_format(device_id)
}

/// A capture device that exists but that this user may not open (reliability FR-023, research R10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedCamera {
    /// `/dev/videoN`; it can change at each start, so it is for messages only.
    pub node: String,
    /// The id the capture gives the device once it may be opened (`v4l2:…@<bus path>`).
    pub id: String,
    /// The name the system gives.
    pub name: String,
}

/// The capture devices that this user may not open, by node number. GStreamer does not list them on
/// Linux. Does not open or wake a device. Always empty on Windows, where the privacy switch
/// ([`crate::access`]) says it.
pub fn blocked_cameras() -> Vec<BlockedCamera> {
    os::camera::blocked()
}
