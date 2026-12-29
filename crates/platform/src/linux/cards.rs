//! The graphics cards as the kernel lists them (compatibility research R3).

use std::path::Path;

/// An encoder tells its render node itself.
pub(crate) fn cards() -> Vec<crate::GraphicsCard> {
    Vec::new()
}

/// The PCI vendor id the kernel gives for a render node's card.
pub(crate) fn card_vendor(node: &Path) -> Option<u32> {
    let file = Path::new("/sys/class/drm")
        .join(node.file_name()?)
        .join("device/vendor");
    parse_vendor(&std::fs::read_to_string(file).ok()?)
}

/// `0x10de` and a line's end.
fn parse_vendor(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim().strip_prefix("0x")?, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendor_is_read_as_the_kernel_writes_it() {
        assert_eq!(parse_vendor("0x10de\n"), Some(0x10de));
        assert_eq!(parse_vendor("0x8086"), Some(0x8086));
        assert_eq!(parse_vendor("8086"), None);
        assert_eq!(parse_vendor(""), None);
        assert_eq!(card_vendor(Path::new("/dev/dri/renderD999")), None);
        assert_eq!(card_vendor(Path::new("/")), None);
    }
}
