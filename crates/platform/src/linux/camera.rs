//! Linux says that a device is in use in its open error (device preview research R6).

pub(crate) fn used_by_others(_: &str) -> bool {
    false
}
