//! The file manager on Linux (research R12): `org.freedesktop.FileManager1` (Dolphin, Nautilus)
//! with the file selected, else the desktop portal's `OpenURI` (`OpenDirectory` with the file,
//! else `OpenURI` with the folder). The dialog for a folder or a file is the portal's `FileChooser.OpenFile`
//! (with `directory` for a folder), its answer the `Request`'s `Response` signal; else `zenity`'s, else `kdialog`'s
//! (spec 20261227-105904-compatibility, research R10).

use std::collections::HashMap;
use std::fs::File;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;
use zbus::blocking::fdo::PropertiesProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::names::InterfaceName;
use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

use crate::files::{PathAnswer, PathPicked, file_uri, path_from_file_uri};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const FILE_CHOOSER: &str = "org.freedesktop.portal.FileChooser";

/// The first `FileChooser` that picks folders ("This option was added in version 3",
/// org.freedesktop.portal.FileChooser.xml): an older one would pick a file.
const PICKS_FOLDERS: u32 = 3;

/// A file manager or portal the bus starts on demand may take a moment.
const TIMEOUT: Duration = Duration::from_secs(5);

fn connect() -> zbus::Result<Connection> {
    zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()
}

fn file_manager(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(
        connection,
        "org.freedesktop.FileManager1",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
    )
}

fn open_uri(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(
        connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.OpenURI",
    )
}

/// The portal's options: none.
fn no_options() -> HashMap<&'static str, Value<'static>> {
    HashMap::new()
}

/// `statvfs`'s blocks available to unprivileged users times the fragment size.
pub(crate) fn free_space(folder: &Path) -> Option<u64> {
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: `path` is NUL-terminated; `stat` is written by the call and read only on success.
    let stat = unsafe {
        if libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) != 0 {
            return None;
        }
        stat.assume_init()
    };
    #[allow(clippy::unnecessary_cast, reason = "the field types differ between targets")]
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

pub(crate) fn show_file(file: &Path) {
    let connection = match connect() {
        Ok(connection) => connection,
        Err(err) => {
            log::warn!("files: no session bus: {err}");
            return;
        }
    };
    let items =
        file_manager(&connection).and_then(|proxy| proxy.call::<_, _, ()>("ShowItems", &(vec![file_uri(file)], "")));
    let Err(items_err) = items else {
        return;
    };
    let directory = File::open(file).map_err(zbus::Error::from).and_then(|opened| {
        open_uri(&connection).and_then(|proxy| {
            proxy.call::<_, _, zbus::zvariant::OwnedObjectPath>("OpenDirectory", &("", Fd::from(&opened), no_options()))
        })
    });
    let Err(directory_err) = directory else {
        return;
    };
    log::info!(
        "files: no file manager to select {} ({items_err}; {directory_err})",
        file.display()
    );
    if let Some(folder) = file.parent() {
        open_with_portal(&connection, folder);
    }
}

pub(crate) fn open_folder(folder: &Path) {
    let connection = match connect() {
        Ok(connection) => connection,
        Err(err) => {
            log::warn!("files: no session bus: {err}");
            return;
        }
    };
    let shown = file_manager(&connection)
        .and_then(|proxy| proxy.call::<_, _, ()>("ShowFolders", &(vec![file_uri(folder)], "")));
    if let Err(err) = shown {
        log::info!("files: no file manager for {} ({err})", folder.display());
        open_with_portal(&connection, folder);
    }
}

fn open_with_portal(connection: &Connection, folder: &Path) {
    let opened = open_uri(connection).and_then(|proxy| {
        proxy.call::<_, _, zbus::zvariant::OwnedObjectPath>("OpenURI", &("", file_uri(folder), no_options()))
    });
    if let Err(err) = opened {
        log::warn!("files: cannot open {}: {err}", folder.display());
    }
}

/// What a dialog picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick<'a> {
    /// A folder, starting there.
    Folder(&'a Path),
    /// Any file: an executable has no extension to filter on.
    File,
}

/// The dialog is owned by the window on X11; on Wayland the window would need an exported handle
/// (xdg-foreign), so the dialog comes without an owner there.
pub(crate) fn pick_folder(owner: &Window, start: &Path, done: PathPicked) {
    let owner = x11_window(owner);
    let start = start.to_path_buf();
    // All of it on the thread: the bus may have to start the portal to answer.
    crate::files::spawn("file dialog", move || {
        done(ask(owner, Pick::Folder(&start), Path::new("")));
    });
}

/// As [`pick_folder`], for a file.
pub(crate) fn pick_executable(owner: &Window, done: PathPicked) {
    let owner = x11_window(owner);
    crate::files::spawn("file dialog", move || done(ask(owner, Pick::File, Path::new(""))));
}

/// The window's X11 id; None on Wayland.
fn x11_window(window: &Window) -> Option<u64> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => Some(handle.window),
        Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get().into()),
        _ => None,
    }
}

/// The portal's name for the owner of its dialog.
fn portal_parent(owner: Option<u64>) -> String {
    owner.map(|id| format!("x11:{id:x}")).unwrap_or_default()
}

/// The answer of the first dialog that works. A cancel is an answer: no other dialog opens.
/// `programs` is the folder of the dialog programs, empty for the system's.
fn ask(owner: Option<u64>, pick: Pick, programs: &Path) -> PathAnswer {
    let answer = |picked: Option<PathBuf>| picked.map_or(PathAnswer::Cancelled, PathAnswer::Path);
    match from_portal(owner, pick) {
        Ok(picked) => return answer(picked),
        Err(err) => log::info!("files: no dialog from the portal: {err}"),
    }
    // The programs start in a folder that exists: the app's own is made with its first file.
    let pick = match pick {
        Pick::Folder(start) => Pick::Folder(start.ancestors().find(|path| path.is_dir()).unwrap_or(Path::new("/"))),
        Pick::File => Pick::File,
    };
    for (name, set_up) in [("zenity", zenity as fn(&mut Command, _, Pick)), ("kdialog", kdialog)] {
        let mut command = Command::new(programs.join(name));
        set_up(&mut command, owner, pick);
        match run_dialog(&mut command) {
            Ok(picked) => return answer(picked),
            Err(err) => log::info!("files: no dialog from {name}: {err}"),
        }
    }
    log::warn!("files: no file or folder dialog on this desktop");
    PathAnswer::NoPicker
}

fn from_portal(owner: Option<u64>, pick: Pick) -> zbus::Result<Option<PathBuf>> {
    let connection = connect()?;
    // The portal has the interface only with a backend for it.
    let version: u32 = PropertiesProxy::new(&connection, PORTAL, PORTAL_PATH)?
        .get(InterfaceName::from_static_str_unchecked(FILE_CHOOSER), "version")?
        .try_into()?;
    if matches!(pick, Pick::Folder(_)) && version < PICKS_FOLDERS {
        return Err(zbus::Error::Failure(format!("its version {version} picks no folders")));
    }
    choose(&connection, &portal_parent(owner), pick)
}

/// As SDL's SDL_zenitydialog.c. zenity 4 ignores `--attach`.
fn zenity(command: &mut Command, owner: Option<u64>, pick: Pick) {
    // The user's environment can change zenity's exit codes.
    command.envs([
        ("ZENITY_OK", "0"),
        ("ZENITY_CANCEL", "1"),
        ("ZENITY_ESC", "1"),
        ("ZENITY_ERROR", "2"),
    ]);
    command.arg("--file-selection");
    if let Pick::Folder(start) = pick {
        // Only a path that ends with `/` is the folder to start in; zenity 4 takes "/" alone for a
        // name (rfd, zenity.rs).
        let start = if start == Path::new("/") {
            PathBuf::from("/./")
        } else {
            start.join("")
        };
        command.args(["--directory", "--filename"]).arg(start);
    }
    if let Some(id) = owner {
        command.args(["--modal", "--attach", &id.to_string()]);
    }
}

/// As Chromium's select_file_dialog_linux_kde.cc.
fn kdialog(command: &mut Command, owner: Option<u64>, pick: Pick) {
    if let Some(id) = owner {
        command.args(["--attach", &id.to_string()]);
    }
    match pick {
        Pick::Folder(start) => command.arg("--getexistingdirectory").arg(start),
        // It wants a place to start in; Chromium gives it the current folder.
        Pick::File => command.args(["--getopenfilename", "."]),
    };
}

/// Runs a dialog program until it is answered: the path it prints, None when cancelled (exit code
/// 1). An error when it is missing or could not show its dialog.
fn run_dialog(command: &mut Command) -> std::io::Result<Option<PathBuf>> {
    let output = command.stdin(Stdio::null()).stderr(Stdio::null()).output()?;
    match output.status.code() {
        Some(0) => {}
        Some(1) => return Ok(None),
        _ => return Err(std::io::Error::other(output.status.to_string())),
    }
    let printed = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    let path = Path::new(std::ffi::OsStr::from_bytes(printed));
    if !path.is_absolute() {
        // Not on this PC: kdialog prints its address.
        log::warn!("files: {} is not on this PC", path.display());
        return Ok(None);
    }
    Ok(Some(path.to_path_buf()))
}

/// The portal's dialog: the folder or file chosen, None when cancelled. The dialog may stay open
/// for long: the wait for its answer has no timeout (only the method calls have).
fn choose(connection: &Connection, parent: &str, pick: Pick) -> zbus::Result<Option<PathBuf>> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let token = format!(
        "capturax_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    // The request's path is known before the call (portal spec, `Request`): listening to it first
    // means the answer cannot come before the listener.
    let sender = connection
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let expected = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = request_proxy(connection, expected.clone())?;
    let mut responses = request.receive_signal("Response")?;

    let mut options: HashMap<&str, Value<'_>> = HashMap::from([
        ("handle_token", Value::from(token.as_str())),
        ("modal", Value::from(true)),
    ]);
    if let Pick::Folder(folder) = pick {
        let mut start = folder.as_os_str().as_bytes().to_vec();
        start.push(0);
        options.insert("directory", Value::from(true));
        options.insert("current_folder", Value::from(start));
    }
    let chooser = Proxy::new(connection, PORTAL, PORTAL_PATH, FILE_CHOOSER)?;
    let handle: OwnedObjectPath = chooser.call("OpenFile", &(parent, "", options))?;
    // A portal older than the token rule answers on a path of its own.
    let mut other;
    let responses: &mut dyn Iterator<Item = zbus::Message> = if handle.as_str() == expected {
        &mut responses
    } else {
        other = request_proxy(connection, handle.as_str().to_string())?.receive_signal("Response")?;
        &mut other
    };
    let Some(message) = responses.next() else {
        return Err(zbus::Error::Failure(
            "the portal's request ended without an answer".into(),
        ));
    };
    let (response, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
    match response {
        0 => {}
        1 => return Ok(None),
        // 2 is also what the portal answers when its backend failed (file-chooser.c); Chromium
        // opens another dialog then too.
        _ => return Err(zbus::Error::Failure(format!("the portal answered {response}"))),
    }
    let uris: Vec<String> = match results.get("uris") {
        Some(uris) => uris.try_clone()?.try_into()?,
        None => Vec::new(),
    };
    Ok(uris.first().and_then(|uri| path_from_file_uri(uri)))
}

fn request_proxy(connection: &Connection, path: String) -> zbus::Result<Proxy<'static>> {
    Proxy::new_owned(
        connection.clone(),
        PORTAL,
        zbus::zvariant::OwnedObjectPath::try_from(path)?,
        "org.freedesktop.portal.Request",
    )
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use zbus::object_server::SignalEmitter;

    use super::super::test_bus::on_own_bus;
    use super::*;

    /// The desktop's dialog programs: a folder of stand-ins, which write down how they were called.
    struct Programs(PathBuf);

    impl Programs {
        /// Each program's name and what it does, in shell.
        fn new(test: &str, programs: &[(&str, &str)]) -> Self {
            let folder = std::env::temp_dir().join(format!("capturax-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            for (name, does) in programs {
                let calls = folder.join("calls");
                let script = format!("#!/bin/sh\necho \"{name} $*\" >> '{}'\n{does}\n", calls.display());
                // Written by another process: a program still open for writing here, in a child
                // another test is starting, could not be run ("Text file busy").
                let made = Command::new("sh")
                    .args(["-c", r#"printf %s "$2" > "$1" && chmod +x "$1""#, "sh"])
                    .arg(folder.join(name))
                    .arg(script)
                    .status();
                assert!(made.unwrap().success());
            }
            Self(folder)
        }

        fn ask(&self, owner: Option<u64>, start: &str) -> PathAnswer {
            ask(owner, Pick::Folder(Path::new(start)), &self.0)
        }

        fn ask_file(&self, owner: Option<u64>) -> PathAnswer {
            ask(owner, Pick::File, &self.0)
        }

        /// The calls since the last time, in order.
        fn calls(&self) -> Vec<String> {
            let file = self.0.join("calls");
            let calls = std::fs::read_to_string(&file).unwrap_or_default();
            let _ = std::fs::remove_file(file);
            calls.lines().map(str::to_string).collect()
        }
    }

    impl Drop for Programs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The programs a desktop has, the answer, and the calls.
    type Case = (
        &'static [(&'static str, &'static str)],
        PathAnswer,
        &'static [&'static str],
    );

    fn folder(path: &str) -> PathAnswer {
        PathAnswer::Path(path.into())
    }

    /// `org.freedesktop.portal.FileChooser`, from xdg-desktop-portal's
    /// org.freedesktop.portal.FileChooser.xml: its version, and the response and folder it gives.
    struct Chooser {
        version: u32,
        response: u32,
        asked: Sender<String>,
    }

    #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
    impl Chooser {
        async fn open_file(
            &self,
            parent: String,
            _title: String,
            options: HashMap<String, OwnedValue>,
            #[zbus(header)] header: zbus::message::Header<'_>,
            #[zbus(connection)] connection: &zbus::Connection,
        ) -> OwnedObjectPath {
            let token = <&str>::try_from(&options["handle_token"]).unwrap();
            let sender = header.sender().unwrap().trim_start_matches(':').replace('.', "_");
            // Not given: a file.
            let directory = options
                .get("directory")
                .is_some_and(|directory| bool::try_from(directory).unwrap());
            let _ = self.asked.send(format!("[{parent}] directory {directory}"));
            let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
            let path = OwnedObjectPath::try_from(path).unwrap();
            let results = HashMap::from([("uris", Value::from(vec!["file:///tmp/from%20portal"]))]);
            SignalEmitter::new(connection, path.clone())
                .unwrap()
                .emit("org.freedesktop.portal.Request", "Response", &(self.response, results))
                .await
                .unwrap();
            path
        }

        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            self.version
        }
    }

    struct Other;

    #[zbus::interface(name = "org.freedesktop.portal.Other")]
    impl Other {}

    /// The portal, with no `FileChooser` for None.
    fn portal(chooser: Option<(u32, u32)>) -> (Connection, Receiver<String>) {
        let (asked, calls) = channel();
        // An interface of its own, so that it answers "no such interface" as the portal does.
        let mut builder = zbus::blocking::connection::Builder::session()
            .unwrap()
            .serve_at("/", Other)
            .unwrap();
        if let Some((version, response)) = chooser {
            let chooser = Chooser {
                version,
                response,
                asked,
            };
            builder = builder.serve_at(PORTAL_PATH, chooser).unwrap();
        }
        (builder.name(PORTAL).unwrap().build().unwrap(), calls)
    }

    #[test]
    fn the_portals_answer_opens_no_other_dialog() {
        if !on_own_bus(module_path!(), "the_portals_answer_opens_no_other_dialog") {
            return;
        }
        let programs = Programs::new("portal", &[("zenity", "echo /tmp/z"), ("kdialog", "echo /tmp/k")]);
        for (response, answer) in [(0, folder("/tmp/from portal")), (1, PathAnswer::Cancelled)] {
            let (connection, asked) = portal(Some((3, response)));
            assert_eq!(programs.ask(Some(0x1f), "/tmp"), answer);
            assert_eq!(asked.try_iter().collect::<Vec<_>>(), ["[x11:1f] directory true"]);
            connection.close().unwrap();
        }
        assert!(programs.calls().is_empty());
    }

    #[test]
    fn a_portal_that_picks_no_folder_leaves_it_to_the_programs() {
        if !on_own_bus(
            module_path!(),
            "a_portal_that_picks_no_folder_leaves_it_to_the_programs",
        ) {
            return;
        }
        let programs = Programs::new("no-portal", &[("zenity", "echo /tmp/z"), ("kdialog", "echo /tmp/k")]);
        // No backend for it, too old (never asked), and a backend that failed.
        for (chooser, times) in [(None, 0), (Some((2, 0)), 0), (Some((4, 2)), 1)] {
            let (connection, asked) = portal(chooser);
            assert_eq!(programs.ask(None, "/tmp"), folder("/tmp/z"), "{chooser:?}");
            assert_eq!(asked.try_iter().count(), times, "{chooser:?}");
            assert_eq!(
                programs.calls(),
                ["zenity --file-selection --directory --filename /tmp/"]
            );
            connection.close().unwrap();
        }
    }

    #[test]
    fn the_first_program_that_works_answers() {
        if !on_own_bus(module_path!(), "the_first_program_that_works_answers") {
            return;
        }
        const ZENITY: &str = "zenity --file-selection --directory --filename /tmp/";
        const KDIALOG: &str = "kdialog --getexistingdirectory /tmp";
        let cases: [Case; 7] = [
            (
                &[("zenity", "echo '/tmp/a b'"), ("kdialog", "echo /tmp/k")],
                folder("/tmp/a b"),
                &[ZENITY],
            ),
            (
                &[("zenity", "exit 1"), ("kdialog", "echo /tmp/k")],
                PathAnswer::Cancelled,
                &[ZENITY],
            ),
            (
                &[("zenity", "exit 255"), ("kdialog", "echo /tmp/k")],
                folder("/tmp/k"),
                &[ZENITY, KDIALOG],
            ),
            (&[("kdialog", "echo /tmp/k")], folder("/tmp/k"), &[KDIALOG]),
            (&[("kdialog", "exit 1")], PathAnswer::Cancelled, &[KDIALOG]),
            // Qt ends this way without a display.
            (&[("kdialog", "kill -ABRT $$")], PathAnswer::NoPicker, &[KDIALOG]),
            (&[], PathAnswer::NoPicker, &[]),
        ];
        for (index, (programs, answer, calls)) in cases.into_iter().enumerate() {
            let programs = Programs::new(&format!("case{index}"), programs);
            // The app's folder that was not made yet: the dialog starts at the one it goes in.
            assert_eq!(
                programs.ask(None, "/tmp/capturax-missing/deeper"),
                answer,
                "case {index}"
            );
            assert_eq!(programs.calls(), calls, "case {index}");
        }
    }

    #[test]
    fn a_file_has_the_same_dialogs_as_a_folder() {
        if !on_own_bus(module_path!(), "a_file_has_the_same_dialogs_as_a_folder") {
            return;
        }
        const ZENITY: &str = "zenity --file-selection";
        const KDIALOG: &str = "kdialog --getopenfilename .";
        let both = [("zenity", "echo /tmp/z"), ("kdialog", "echo /tmp/k")];
        let programs = Programs::new("file-portal", &both);
        // Every version of the portal picks files.
        for (response, answer) in [(0, folder("/tmp/from portal")), (1, PathAnswer::Cancelled)] {
            let (connection, asked) = portal(Some((1, response)));
            assert_eq!(programs.ask_file(Some(0x1f)), answer);
            assert_eq!(asked.try_iter().collect::<Vec<_>>(), ["[x11:1f] directory false"]);
            connection.close().unwrap();
        }
        assert!(programs.calls().is_empty());
        // No backend for it, and one that failed.
        for chooser in [None, Some((4, 2))] {
            let (connection, _asked) = portal(chooser);
            assert_eq!(programs.ask_file(None), folder("/tmp/z"), "{chooser:?}");
            assert_eq!(programs.calls(), [ZENITY]);
            connection.close().unwrap();
        }
        // No portal at all.
        let cases: [Case; 4] = [
            (
                &[("zenity", "echo /tmp/z"), ("kdialog", "echo /tmp/k")],
                folder("/tmp/z"),
                &[ZENITY],
            ),
            (
                &[("zenity", "exit 1"), ("kdialog", "echo /tmp/k")],
                PathAnswer::Cancelled,
                &[ZENITY],
            ),
            (&[("kdialog", "echo /tmp/k")], folder("/tmp/k"), &[KDIALOG]),
            (&[], PathAnswer::NoPicker, &[]),
        ];
        for (index, (programs, answer, calls)) in cases.into_iter().enumerate() {
            let programs = Programs::new(&format!("file{index}"), programs);
            assert_eq!(programs.ask_file(None), answer, "case {index}");
            assert_eq!(programs.calls(), calls, "case {index}");
        }
    }

    #[test]
    fn the_programs_are_owned_by_the_window_on_x11() {
        if !on_own_bus(module_path!(), "the_programs_are_owned_by_the_window_on_x11") {
            return;
        }
        let programs = Programs::new("owner", &[("zenity", "exit 2"), ("kdialog", "echo sftp://pc/folder")]);
        // An address is not a folder of this PC, and the user has answered.
        assert_eq!(programs.ask(Some(31), "/"), PathAnswer::Cancelled);
        assert_eq!(
            programs.calls(),
            [
                "zenity --file-selection --directory --filename /./ --modal --attach 31",
                "kdialog --attach 31 --getexistingdirectory /",
            ]
        );
    }
}
