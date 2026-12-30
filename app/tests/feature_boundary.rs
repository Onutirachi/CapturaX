//! The feature contract's checks (code structure FR-015, FR-016, SC-003; contracts/feature.md
//! "Checks"):
//!
//! - a feature's logic does no input or output: `features/*/logic.rs` and `features/*/logic/*.rs`
//!   (their tests aside) name none of [`DENIED`];
//! - every variant of each `Event` in a feature's logic is written as `Event::<Variant>`, outside a
//!   comment, in the tests of its own file (`logic.rs`'s with `logic/tests.rs`);
//! - `App` holds exactly the fields of [`APP_FIELDS`], the router's own (SC-003).
//!
//! Each failure names the file and the line.

use std::fs;
use std::path::{Path, PathBuf};

/// What a feature's logic may not name: the interface, the event loop, the operating system,
/// threads, files, the network, processes, the clocks, the media framework, the crates' input and
/// output entry points, and its own executor and interface.
const DENIED: &[&str] = &[
    "slint",
    "winit",
    "platform::",
    "std::thread",
    "std::fs",
    "std::net",
    "std::process",
    "Instant::now",
    "SystemTime::now",
    "gstreamer",
    "gst::",
    "capture::Monitor",
    "record::Recorder",
    "live::Server",
    "crate::ui",
    "super::io",
    "super::ui",
];

/// The `platform` data types a logic may name (`platform::<path>`, the whole path), each with why:
/// plain data that does no input or output. Added as features move in.
const PLATFORM_DATA: &[(&str, &str)] = &[
    (
        "tray::Activity",
        "what runs (idle, recording, live, both): an enum the tray and the taskbar button show",
    ),
    (
        "tray::TrayEvent",
        "what the tray icon or its menu asked for (open, quit, record, live): an enum the tray tells on",
    ),
    (
        "apps::App",
        "an app the watcher lists (key, name, icon pixels, playing or not): plain data the panels' Audio lists read",
    ),
    ("Hotkey", "a key with its modifiers: parsed, compared and shown, pure"),
    ("Key", "a hotkey's key: an enum"),
    ("Modifier", "a hotkey's modifier: an enum"),
    ("Modifiers", "the modifiers held: a bit set"),
    ("HotkeyEvent", "what the `hotkeys` thread reports: an enum of strings"),
    (
        "Access",
        "a privacy switch's reading: an enum, read by the executor and handed in",
    ),
    (
        "audio::AudioEvent",
        "what the audio monitor reports: an enum of endpoint lists and ids",
    ),
    (
        "PathAnswer",
        "a folder's or a file's dialog's answer: an enum of a path, cancelled, or no dialog",
    ),
    (
        "BlockedCamera",
        "a camera this user may not open: its node, id and name, read by the executor and handed in",
    ),
    ("audio::AudioError", "why an audio side failed: an enum"),
    (
        "audio::CaptureEvent",
        "what a capture stream reports: an enum of a format, an error and part numbers",
    ),
    ("audio::Endpoint", "an audio input or output: its id, names, flow, link"),
    ("audio::Flow", "input or output: an enum"),
    (
        "audio::SessionEvent",
        "what an audio session reports: an enum of numbers and formats",
    ),
    ("audio::SessionRequest", "what an audio session opens: ids and flags"),
    ("audio::Side", "a session's input or output side: an enum"),
    ("audio::StreamMode", "how a side runs (shared, exclusive): an enum"),
    (
        "audio::numbered",
        "numbers the endpoints sharing a name, \" (2)\": pure, on a slice",
    ),
    (
        "capture::Screen",
        "a listed screen: its path, model, place, size, rate and handle",
    ),
    (
        "capture::Window",
        "a listed window: its handle, app, title, icon pixels, size and state",
    ),
    (
        "capture::Thumbnail",
        "which screen or window a preview image is of: an enum",
    ),
    (
        "capture::Rgba",
        "an image's size and pixels, read on a worker and handed in",
    ),
    (
        "screencast::CastKind",
        "what a portal source is (a monitor, a window): an enum, named by the recording's rules",
    ),
    (
        "audio::SYSTEM_IN_PARTS",
        "a constant: whether this system captures System in parts (process loopback), read by the plan rules",
    ),
];

/// The fields `App` may hold, all the router's own (SC-003): no feature's state. A new field needs a
/// reason here.
const APP_FIELDS: &[&str] = &[
    // The queue with the facts, the features with their executors, the settings file.
    "router",
    "features",
    "store",
    // The way into the loop from other threads.
    "proxy",
    // The window, its Slint bridge, its video thread with its inbox, and whether that thread
    // started once (only the first logs the time to its first picture).
    "window",
    "ui",
    "video",
    "inbox",
    "video_started",
    // The shared services the executors are lent (`features::Shared`).
    "audio",
    "apps",
    "pipelines",
    "casts",
    "sources",
    "screens",
    // System handles: the single-instance listener.
    "instance",
    // The start: the command line, the process's start time, the exit code.
    "options",
    "process_start",
    "exit_code",
];

fn app_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn shown(path: &Path) -> String {
    let root = app_folder();
    let root = root.parent().unwrap_or(&root);
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

/// The feature folders: `app/src/features/<name>/`.
fn feature_folders() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(app_folder().join("src/features")) else {
        return Vec::new();
    };
    let mut folders: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    folders
}

/// A feature's logic files and test files: `logic.rs`, `logic/*.rs` with `logic/tests.rs` (and
/// any other `tests.rs`) counted as tests.
fn logic_files(feature: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut logic = Vec::new();
    let mut tests = Vec::new();
    if feature.join("logic.rs").is_file() {
        logic.push(feature.join("logic.rs"));
    }
    if let Ok(entries) = fs::read_dir(feature.join("logic")) {
        let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        files.sort();
        for file in files.into_iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            if file.file_name().is_some_and(|n| n == "tests.rs") {
                tests.push(file);
            } else {
                logic.push(file);
            }
        }
    }
    (logic, tests)
}

/// A source split at its inline tests (`#[cfg(test)]` followed by `mod tests`): the code before,
/// and the tests (empty when there are none). Comments are blanked so the line numbers hold.
fn split_tests(source: &str) -> (String, String) {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines
        .windows(2)
        .position(|pair| pair[0].trim() == "#[cfg(test)]" && pair[1].trim_start().starts_with("mod tests"))
        .unwrap_or(lines.len());
    let code = lines[..start]
        .iter()
        .map(|line| without_comment(line))
        .collect::<Vec<_>>()
        .join("\n");
    let tests = lines[start..].join("\n");
    (code, tests)
}

/// The line without its `//` comment.
fn without_comment(line: &str) -> &str {
    line.find("//").map_or(line, |at| &line[..at])
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every denied name in `code`, as `(line, name)`. `platform::<path>` passes when the path (or
/// every path of a `platform::{..}` group) is in [`PLATFORM_DATA`].
fn denied_names(code: &str, allowed_platform: &[&str]) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for name in DENIED {
        let mut from = 0;
        while let Some(at) = code[from..].find(name).map(|i| from + i) {
            from = at + name.len();
            let before = code[..at].chars().next_back();
            let after = code[from..].chars().next();
            let starts_word = before.is_none_or(|c| !is_word(c) || name.starts_with(':'));
            // `std::fs` must not match `std::fsx`; names ending in `::` are prefixes.
            let ends_word = name.ends_with("::") || after.is_none_or(|c| !is_word(c));
            if !starts_word || !ends_word {
                continue;
            }
            // `crate::platform::x` or `foo_platform::` are not the platform crate.
            if *name == "platform::" && code[..at].ends_with("::") {
                continue;
            }
            if *name == "platform::"
                && platform_names(&code[from..])
                    .iter()
                    .all(|n| allowed_platform.contains(n))
            {
                continue;
            }
            let line = code[..at].matches('\n').count() + 1;
            found.push((line, (*name).to_string()));
        }
    }
    found.sort();
    found
}

/// The paths after `platform::`: the whole path (`tray::Activity`), or every path of a `{..}`
/// group. A nested group (`tray::{..}`) gives a path ending in `::`, which no entry allows.
fn platform_names(rest: &str) -> Vec<&str> {
    let path = |text: &str| -> usize { text.find(|c: char| !is_word(c) && c != ':').unwrap_or(text.len()) };
    if let Some(group) = rest.strip_prefix('{') {
        let group = group.split('}').next().unwrap_or("");
        group
            .split(',')
            .map(|item| {
                let item = item.trim();
                &item[..path(item)]
            })
            .filter(|name| !name.is_empty())
            .collect()
    } else {
        vec![&rest[..path(rest)]]
    }
}

/// The variants of `pub enum Event` (or `enum Event`) in `code`, as `(line, name)`.
fn event_variants(code: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = code.lines().collect();
    let Some(start) = lines.iter().position(|line| {
        let line = line.trim_start();
        let line = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        line.starts_with("enum Event {") || line.starts_with("enum Event<")
    }) else {
        return Vec::new();
    };
    let mut variants = Vec::new();
    let mut depth = 0i32;
    for (index, line) in lines.iter().enumerate().skip(start) {
        let trimmed = line.trim();
        if depth == 1 && !trimmed.starts_with('#') {
            let name: String = trimmed.chars().take_while(|&c| is_word(c)).collect();
            if name.chars().next().is_some_and(char::is_uppercase) {
                variants.push((index + 1, name));
            }
        }
        for c in line.chars() {
            match c {
                '{' | '(' => depth += 1,
                '}' | ')' => depth -= 1,
                _ => {}
            }
        }
        if index > start && depth <= 0 {
            break;
        }
    }
    variants
}

/// The fields of `struct App` in `source`, as `(line, name)`.
fn app_fields(source: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let Some(start) = lines.iter().position(|line| line.starts_with("pub struct App {")) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        if line.starts_with('}') {
            break;
        }
        let code = without_comment(line).trim();
        let code = code.strip_prefix("pub ").unwrap_or(code);
        if let Some((name, _)) = code.split_once(':')
            && !name.is_empty()
            && name.chars().all(is_word)
            && line.starts_with("    ")
            && !line.starts_with("     ")
        {
            fields.push((index + 1, name.to_string()));
        }
    }
    fields
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn feature_logic_does_no_input_or_output() {
    let allowed: Vec<&str> = PLATFORM_DATA.iter().map(|(name, _)| *name).collect();
    let mut failures = Vec::new();
    for feature in feature_folders() {
        for file in logic_files(&feature).0 {
            let (code, _) = split_tests(&read(&file));
            for (line, name) in denied_names(&code, &allowed) {
                failures.push(format!(
                    "{}:{line}: `{name}` in a feature's logic; input and output go in its io.rs, the interface in its ui.rs",
                    shown(&file)
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_event_variant_is_tested() {
    let mut failures = Vec::new();
    for feature in feature_folders() {
        let (logic, test_files) = logic_files(&feature);
        // `logic/tests.rs` is `logic.rs`'s test module.
        let outer_tests: String = test_files.iter().map(|file| read(file)).collect();
        for file in &logic {
            let (code, mut tests) = split_tests(&read(file));
            if file.file_name().is_some_and(|n| n == "logic.rs") {
                tests.push_str(&outer_tests);
            }
            // A test's comment does not count.
            let tests: String = tests
                .lines()
                .map(|line| format!("{}\n", without_comment(line)))
                .collect();
            for (line, name) in event_variants(&code) {
                let written = format!("Event::{name}");
                let used = tests
                    .match_indices(&written)
                    .any(|(at, _)| tests[at + written.len()..].chars().next().is_none_or(|c| !is_word(c)));
                if !used {
                    failures.push(format!(
                        "{}:{line}: `Event::{name}` is never written in its file's tests",
                        shown(file)
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn app_holds_only_allowed_fields() {
    let path = app_folder().join("src/app.rs");
    let fields = app_fields(&read(&path));
    assert!(!fields.is_empty(), "{}: no `pub struct App {{`", shown(&path));
    let mut failures = Vec::new();
    for (line, name) in &fields {
        if !APP_FIELDS.contains(&name.as_str()) {
            failures.push(format!(
                "{}:{line}: `App` field `{name}` is not allowed; feature state belongs in its feature",
                shown(&path)
            ));
        }
    }
    for name in APP_FIELDS {
        if !fields.iter().any(|(_, field)| field == name) {
            failures.push(format!(
                "tests/feature_boundary.rs: `{name}` is no longer an `App` field; remove it from APP_FIELDS"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn finds_denied_names_outside_comments_and_tests() {
    let source = "\
use std::time::Instant;
use slint::ComponentHandle;
use platform::Rect;
use platform::{Rect, tray::TrayEvent};
// Instant::now in a comment passes
fn now() -> Instant { Instant::now() } // and std::fs here too
use crate::platform::other;
use std::fsx;
#[cfg(test)]
mod tests {
    fn t() { let _ = std::time::Instant::now(); }
}";
    let (code, tests) = split_tests(source);
    assert!(tests.contains("Instant::now"));
    assert_eq!(
        denied_names(&code, &["Rect"]),
        [
            (2, "slint".to_string()),
            (4, "platform::".to_string()),
            (6, "Instant::now".to_string())
        ]
    );
    assert_eq!(denied_names(&code, &["Rect", "tray::TrayEvent"]).len(), 2);
    // A whole path only: the module alone does not allow its types, nor a type its module.
    assert_eq!(denied_names(&code, &["Rect", "tray"]).len(), 3);
    assert_eq!(
        denied_names("use platform::tray::create;", &["tray::Activity"]).len(),
        1
    );
    assert!(denied_names("use platform::tray::Activity;", &["tray::Activity"]).is_empty());
}

#[test]
fn finds_event_variants_and_app_fields() {
    let code = "\
pub struct Other;
pub enum Event {
    /// Doc.
    Tick,
    Picked(String),
    #[allow(dead_code, reason = \"x\")]
    Moved { from: u32, to: u32 },
    Quit,
}
enum Command { Show }";
    let names = event_variants(code);
    assert_eq!(
        names,
        [
            (4, "Tick".into()),
            (5, "Picked".into()),
            (7, "Moved".into()),
            (8, "Quit".into())
        ]
    );

    let source = "\
pub struct App {
    /// The options.
    options: StartupOptions,
    menus: Option<(Vec<A>, Vec<B>)>,
    pub exit_code: i32,
}";
    assert_eq!(
        app_fields(source),
        [(3, "options".into()), (4, "menus".into()), (5, "exit_code".into())]
    );
}
