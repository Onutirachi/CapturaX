//! A settings file another program holds for a moment, as Windows' sharing rules let it (source
//! fixes FR-005, FR-006, SC-002).
#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use capturax_settings::{FILE_NAME, LoadOutcome, Settings, Store, ThemeSetting, file};
use tempfile::TempDir;
use toml::Table;

const LANGUAGES: &[&str] = &["en", "pt-BR"];
const GOOD: &str = "version = 1\n[general]\ntheme = \"dark\"\n";

/// No one else may open the file.
const SHARE_NOTHING: u32 = 0;
/// Others may read it, not replace it: `FILE_SHARE_READ`.
const SHARE_READ: u32 = 1;

fn hold(path: &Path, share: u32) -> File {
    OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
}

/// A folder of its own with `contents` as the settings file.
fn folder(contents: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, contents).unwrap();
    (dir, path)
}

fn names(dir: &TempDir) -> Vec<String> {
    std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// Runs `round` 10 times side by side.
fn ten(round: fn(u64)) {
    let rounds: Vec<_> = (0..10).map(|n| std::thread::spawn(move || round(n))).collect();
    for round in rounds {
        round.join().unwrap();
    }
}

#[test]
fn a_file_freed_soon_is_the_one_in_use_10_of_10() {
    ten(|n| {
        let (_dir, path) = folder(GOOD);
        let held = hold(&path, SHARE_NOTHING);
        let freed = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100 + 100 * n));
            drop(held);
        });
        let LoadOutcome::Loaded(table) = file::load(&path) else {
            panic!("round {n}: not loaded");
        };
        assert_eq!(Settings::read(&table, LANGUAGES).general.theme, ThemeSetting::Dark);
        freed.join().unwrap();
    });
}

#[test]
fn a_file_that_stays_held_is_the_same_after_the_session_10_of_10() {
    ten(|n| {
        let (dir, path) = folder(GOOD);
        let held = hold(&path, SHARE_NOTHING);
        assert!(matches!(file::load(&path), LoadOutcome::Unreadable), "round {n}");
        // The session as the app then runs it: in memory, also once the file is free.
        let store = Store::new(Table::new(), None, LANGUAGES);
        store.update(|s| s.general.theme = ThemeSetting::Light);
        store.flush();
        drop(held);
        store.update(|s| s.general.keep_in_tray = true);
        store.flush();
        drop(store);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), GOOD);
        assert_eq!(names(&dir), [FILE_NAME]);
    });
}

#[test]
fn a_change_refused_for_an_instant_is_in_the_file_10_of_10() {
    ten(|n| {
        let (dir, path) = folder(GOOD);
        let LoadOutcome::Loaded(table) = file::load(&path) else {
            panic!("round {n}: not loaded");
        };
        let store = Store::new(table, Some(path.clone()), LANGUAGES);
        let held = hold(&path, SHARE_READ);
        let freed = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40 * n));
            drop(held);
        });
        store.update(|s| s.general.keep_in_tray = true);
        // As at quit.
        store.flush();
        let saved = file::peek(&path);
        assert_eq!(saved["general"]["keep_in_tray"].as_bool(), Some(true), "round {n}");
        assert_eq!(saved["general"]["theme"].as_str(), Some("dark"));
        assert_eq!(names(&dir), [FILE_NAME]);
        freed.join().unwrap();
    });
}

#[test]
fn a_damaged_file_that_cannot_be_renamed_is_left_as_it_is() {
    let (dir, path) = folder("not [toml");
    let held = hold(&path, SHARE_READ);
    assert!(matches!(file::load(&path), LoadOutcome::Unreadable));
    drop(held);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not [toml");
    assert_eq!(names(&dir), [FILE_NAME]);
}
