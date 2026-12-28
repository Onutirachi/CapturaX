//! Linux says that a device is in use in its open error (device preview research R6), and leaves out
//! of the list one that the user may not open (reliability research R10).

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::BlockedCamera;

/// Linux has one camera interface.
pub(crate) fn current_format(_: &str) -> Option<crate::CameraFormat> {
    None
}

pub(crate) fn used_by_others(_: &str) -> bool {
    false
}

pub(crate) fn blocked() -> Vec<BlockedCamera> {
    blocked_in(
        Path::new("/sys/class/video4linux"),
        Path::new("/run/udev/data"),
        Path::new("/dev"),
    )
}

/// [`blocked`] over the folders it reads: the system's video nodes, udev's records and the nodes.
fn blocked_in(class: &Path, records: &Path, dev: &Path) -> Vec<BlockedCamera> {
    // The folder does not exist while the system has no video device.
    let Ok(entries) = std::fs::read_dir(class) else {
        return Vec::new();
    };
    let mut nodes: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    // video2 before video10.
    nodes.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
    nodes
        .iter()
        .filter_map(|node| {
            let path = dev.join(node);
            if !refused(&path) {
                return None;
            }
            let entry = class.join(node);
            let read = |file: &str| Some(std::fs::read_to_string(entry.join(file)).ok()?.trim().to_owned());
            let record = std::fs::read_to_string(records.join(format!("c{}", read("dev")?))).ok()?;
            if !captures(&record) {
                return None;
            }
            Some(BlockedCamera {
                node: path.to_string_lossy().into_owned(),
                id: identity(&record, &entry)?,
                name: read("name").filter(|name| !name.is_empty())?,
            })
        })
        .collect()
}

/// Whether the system refuses this user the reading and writing that `v4l2src` opens a node with.
/// Asked without opening it, which would wake the device.
fn refused(node: &Path) -> bool {
    let Ok(node) = CString::new(node.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `node` is a valid C string for the call, which only reads it.
    if unsafe { libc::access(node.as_ptr(), libc::R_OK | libc::W_OK) } == 0 {
        return false;
    }
    std::io::Error::last_os_error().kind() == std::io::ErrorKind::PermissionDenied
}

/// A property of a udev record (`E:<key>=<value>`), when it is there and not empty.
fn property<'a>(record: &'a str, key: &str) -> Option<&'a str> {
    record
        .lines()
        .filter_map(|line| line.strip_prefix("E:")?.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, value)| value.trim())
        .filter(|value| !value.is_empty())
}

/// Whether GStreamer would list the node as a source: it captures, and is not a converter or a
/// virtual device that is also an output (`gstv4l2deviceprovider.c` leaves those out).
fn captures(record: &str) -> bool {
    let has = |wanted| property(record, "ID_V4L_CAPABILITIES").is_some_and(|all| all.split(':').any(|c| c == wanted));
    has("capture") && !has("video_output")
}

/// The device's id as the capture builds it (`capturax_capture::device::identity`), from the udev
/// properties that GStreamer's provider reads: with no `ID_PATH`, the place in `/sys`.
fn identity(record: &str, entry: &Path) -> Option<String> {
    let get = |key| property(record, key).unwrap_or("");
    let bus_path = match property(record, "ID_PATH") {
        Some(path) => path.to_owned(),
        None => entry.canonicalize().ok()?.to_str()?.to_owned(),
    };
    Some(format!(
        "v4l2:{}:{}:{}@{bus_path}",
        get("ID_VENDOR_ID"),
        get("ID_MODEL_ID"),
        get("ID_SERIAL"),
    ))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use super::*;

    const EZCAP: &str = "I:79375068227\nE:ID_V4L_VERSION=2\nE:ID_V4L_CAPABILITIES=:capture:\n\
        E:ID_VENDOR_ID=32ed\nE:ID_MODEL_ID=3201\nE:ID_SERIAL=ezcap_ezcap_Live_GAMER_ULTRA_00000001\n\
        E:ID_SERIAL_SHORT=00000001\nE:ID_PATH=pci-0000:03:00.0-usb-0:3:1.0\nG:uaccess\n";
    const VIRTUAL: &str = "E:ID_V4L_VERSION=2\nE:ID_V4L_CAPABILITIES=:capture:\n";

    /// A folder with the files the system keeps about its video nodes, removed when dropped.
    struct Sample(PathBuf);

    impl Sample {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("capturax-camera-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for folder in ["class", "records", "dev"] {
                std::fs::create_dir_all(root.join(folder)).unwrap();
            }
            Self(root.canonicalize().unwrap())
        }

        /// Adds `video<number>`, its node with these permissions.
        fn node(&self, number: u32, name: &str, record: &str, mode: u32) {
            let entry = self.0.join(format!("class/video{number}"));
            std::fs::create_dir_all(&entry).unwrap();
            std::fs::write(entry.join("name"), format!("{name}\n")).unwrap();
            std::fs::write(entry.join("dev"), format!("81:{number}\n")).unwrap();
            std::fs::write(self.0.join(format!("records/c81:{number}")), record).unwrap();
            std::fs::write(self.dev(number), "").unwrap();
            self.allow(number, mode);
        }

        fn dev(&self, number: u32) -> PathBuf {
            self.0.join(format!("dev/video{number}"))
        }

        fn allow(&self, number: u32, mode: u32) {
            std::fs::set_permissions(self.dev(number), std::fs::Permissions::from_mode(mode)).unwrap();
        }

        fn blocked(&self) -> Vec<BlockedCamera> {
            blocked_in(&self.0.join("class"), &self.0.join("records"), &self.0.join("dev"))
        }

        fn names(&self) -> Vec<String> {
            self.blocked().into_iter().map(|camera| camera.name).collect()
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_blocked_device_has_its_node_id_and_name_until_it_is_allowed() {
        let sample = Sample::new("one");
        sample.node(0, "ezcap Live GAMER ULTRA", EZCAP, 0o000);
        assert_eq!(
            sample.blocked(),
            [BlockedCamera {
                node: sample.dev(0).to_str().unwrap().into(),
                // The id that the capture's own test expects for this card.
                id: "v4l2:32ed:3201:ezcap_ezcap_Live_GAMER_ULTRA_00000001@pci-0000:03:00.0-usb-0:3:1.0".into(),
                name: "ezcap Live GAMER ULTRA".into(),
            }]
        );
        sample.allow(0, 0o600);
        assert_eq!(sample.blocked(), []);
    }

    #[test]
    fn a_device_without_a_bus_path_is_known_by_its_place_in_sys() {
        let sample = Sample::new("virtual");
        sample.node(9, "Sample Cam", VIRTUAL, 0o000);
        // `/sys/class` holds links to the devices' own folders.
        let place = sample.0.join("video9");
        std::fs::rename(sample.0.join("class/video9"), &place).unwrap();
        std::os::unix::fs::symlink(&place, sample.0.join("class/video9")).unwrap();
        assert_eq!(sample.blocked()[0].id, format!("v4l2:::@{}", place.display()));
    }

    #[test]
    fn reading_alone_is_not_enough() {
        let sample = Sample::new("read");
        sample.node(0, "Read only", VIRTUAL, 0o400);
        assert_eq!(sample.names(), ["Read only"]);
    }

    #[test]
    fn only_capture_nodes_count_in_the_order_of_their_numbers() {
        let sample = Sample::new("kinds");
        sample.node(10, "Tenth", VIRTUAL, 0o000);
        sample.node(2, "Second", VIRTUAL, 0o000);
        // A webcam's second node, for its metadata; a virtual device both ways; one without a record's
        // capabilities.
        sample.node(3, "Metadata", "E:ID_V4L_CAPABILITIES=:\n", 0o000);
        sample.node(4, "Both ways", "E:ID_V4L_CAPABILITIES=:capture:video_output:\n", 0o000);
        sample.node(5, "Unknown", "E:ID_V4L_VERSION=2\n", 0o000);
        assert_eq!(sample.names(), ["Second", "Tenth"]);
    }

    #[test]
    fn missing_files_and_folders_give_no_device() {
        let sample = Sample::new("missing");
        sample.node(0, "No node", VIRTUAL, 0o000);
        std::fs::remove_file(sample.dev(0)).unwrap();
        sample.node(1, "No record", VIRTUAL, 0o000);
        std::fs::remove_file(sample.0.join("records/c81:1")).unwrap();
        assert_eq!(sample.blocked(), []);
        std::fs::remove_dir_all(sample.0.join("class")).unwrap();
        assert_eq!(sample.blocked(), []);
    }
}
