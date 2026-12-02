//! The recording (spec 20261126-171330-recording): the Recordings folder.

use std::path::PathBuf;

/// The folder for `[recording] folder` (data-model.md "Settings", research R16): the path, or the
/// system's Videos folder plus `CapturaX`, as the screenshots folder.
#[cfg_attr(not(test), expect(dead_code, reason = "wired in T020 and T021"))]
pub fn folder(setting: &str) -> PathBuf {
    if setting == settings::DEFAULT_FOLDER {
        default_folder()
    } else {
        PathBuf::from(setting)
    }
}

/// The system's Videos folder plus `CapturaX` (FR-033); `Videos/CapturaX` relative to the working
/// folder when the system has no home folder.
pub fn default_folder() -> PathBuf {
    platform::videos_folder()
        .unwrap_or_else(|| PathBuf::from("Videos"))
        .join("CapturaX")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_setting_is_videos_plus_capturax() {
        let folder = folder(settings::DEFAULT_FOLDER);
        assert_eq!(folder, default_folder());
        assert!(folder.ends_with("CapturaX"), "{}", folder.display());
        assert_eq!(folder.parent(), platform::videos_folder().as_deref());
    }

    #[test]
    fn a_path_setting_is_kept() {
        let path = std::env::temp_dir().join("Gravações");
        assert_eq!(folder(path.to_str().unwrap()), path);
    }
}
