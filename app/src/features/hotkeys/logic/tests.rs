use std::time::{Instant, SystemTime};

use super::*;
use crate::core::Os;

use Action::{Live, LiveScreenshot, Record, RecordingScreenshot, Screenshot};

fn keys(screenshot: &str) -> settings::Hotkeys {
    both(screenshot, settings::DEFAULT_RECORD_KEY)
}

fn both(screenshot: &str, record: &str) -> settings::Hotkeys {
    settings::Hotkeys {
        screenshot: screenshot.into(),
        recording_screenshot: String::new(),
        record: record.into(),
        ..settings::Hotkeys::default()
    }
}

/// The bindings with these two keys, Live on its default and no other key.
fn bound(screenshot: Option<Hotkey>, record: Option<Hotkey>) -> Bindings {
    vec![
        (Screenshot, screenshot),
        (RecordingScreenshot, None),
        (LiveScreenshot, None),
        (Record, record),
        (Live, key("Ctrl+Shift+F9")),
    ]
}

/// The bindings with Record on its default key.
fn with_record(screenshot: Option<Hotkey>) -> Bindings {
    bound(screenshot, key("Ctrl+Shift+F10"))
}

fn key(text: &str) -> Option<Hotkey> {
    Hotkey::parse(text)
}

#[test]
fn actions_have_names() {
    for action in Action::ALL {
        assert_eq!(Action::from_name(action.name()), Some(action));
    }
    assert_eq!(Screenshot.name(), "screenshot");
    assert_eq!(RecordingScreenshot.name(), "recording_screenshot");
    assert_eq!(LiveScreenshot.name(), "live_screenshot");
    assert_eq!(Record.name(), "record");
    assert_eq!(Live.name(), "live");
    assert_eq!(Action::from_name("unknown"), None);
}

#[test]
fn a_valid_key_is_kept() {
    assert_eq!(read(&keys("Ctrl+Shift+S")), with_record(key("Ctrl+Shift+S")));
    assert_eq!(read(&keys("F9")), with_record(key("F9")));
    assert_eq!(read(&both("F9", "Alt+R")), bound(key("F9"), key("Alt+R")));
}

#[test]
fn an_empty_key_is_no_key() {
    assert_eq!(read(&keys("")), with_record(None));
    assert_eq!(read(&keys("  ")), with_record(None));
    assert_eq!(read(&both("Ctrl+F8", "")), bound(key("Ctrl+F8"), None));
}

#[test]
fn an_invalid_or_refused_key_takes_the_default() {
    for text in ["Ctrl+", "Hyper+F8", "Banana", "Shift+A", "A", "Delete"] {
        assert_eq!(read(&keys(text)), with_record(key("Ctrl+Shift+F8")), "{text}");
        assert_eq!(read(&both("", text)), bound(None, key("Ctrl+Shift+F10")), "{text}");
    }
}

#[test]
fn actions_may_share_a_key() {
    // Recording rule 7 (FR-036): every action keeps the key it was given.
    assert_eq!(
        read(&both("Ctrl+Shift+F10", "Ctrl+Shift+F10")),
        bound(key("Ctrl+Shift+F10"), key("Ctrl+Shift+F10"))
    );
    let bindings = resolve([
        (Screenshot, "Ctrl+F8", "Ctrl+F9"),
        (Record, "Ctrl+F10", "ctrl + f9"),
        (Live, "Ctrl+F9", "Banana"),
    ]);
    assert_eq!(
        bindings,
        vec![
            (Screenshot, key("Ctrl+F9")),
            (Record, key("Ctrl+F9")),
            (Live, key("Ctrl+F9"))
        ]
    );
    let shared = settings::Hotkeys {
        recording_screenshot: "Ctrl+Shift+F8".into(),
        ..settings::Hotkeys::default()
    };
    assert_eq!(read(&shared)[1], (RecordingScreenshot, key("Ctrl+Shift+F8")));
}

#[test]
fn a_shared_key_is_registered_once_and_runs_every_action_in_order() {
    let bindings = vec![
        (Screenshot, key("Ctrl+Shift+F8")),
        (RecordingScreenshot, key("Ctrl+Shift+F8")),
        (Record, key("Ctrl+Shift+F10")),
        (Live, None),
    ];
    // The platform, the desktop (Wayland portal) included, takes each distinct key once, on its
    // first action.
    assert_eq!(
        registered(&bindings),
        vec![
            (Screenshot, key("Ctrl+Shift+F8")),
            (RecordingScreenshot, None),
            (Record, key("Ctrl+Shift+F10")),
            (Live, None)
        ]
    );
    // A press of the shared key runs both screenshots, in the table's order.
    assert_eq!(
        actions_on(&bindings, Screenshot, false),
        [Screenshot, RecordingScreenshot]
    );
    assert_eq!(actions_on(&bindings, Record, false), [Record]);
    // The desktop reports each action's press itself.
    assert_eq!(actions_on(&bindings, Screenshot, true), [Screenshot]);
    assert_eq!(actions_on(&bindings, Live, false), [Live]);
    assert!(actions_on(&bindings, LiveScreenshot, false).is_empty());
    // All three on one key: one registration, three actions.
    let one = vec![
        (Screenshot, key("F9")),
        (RecordingScreenshot, key("F9")),
        (Record, key("F9")),
    ];
    assert_eq!(registered(&one).iter().filter(|(_, k)| k.is_some()).count(), 1);
    assert_eq!(
        actions_on(&one, Screenshot, false),
        [Screenshot, RecordingScreenshot, Record]
    );
}

#[test]
fn the_live_keys_are_in_the_table_s_order() {
    let all = settings::Hotkeys {
        screenshot: "F9".into(),
        recording_screenshot: "F9".into(),
        record: "F9".into(),
        live: "F9".into(),
        live_screenshot: "F9".into(),
    };
    let bindings = read(&all);
    assert_eq!(
        actions_on(&bindings, Screenshot, false),
        [Screenshot, RecordingScreenshot, LiveScreenshot, Record, Live]
    );
    assert_eq!(registered(&bindings).iter().filter(|(_, k)| k.is_some()).count(), 1);
    // The live screenshot on the preview's key (direct link US5 scenario 4).
    let shared = settings::Hotkeys {
        live_screenshot: "Ctrl+Shift+F8".into(),
        ..settings::Hotkeys::default()
    };
    assert_eq!(
        actions_on(&read(&shared), Screenshot, false),
        [Screenshot, LiveScreenshot]
    );
    assert_eq!(Live.default_key(), key("Ctrl+Shift+F9"));
    assert_eq!(LiveScreenshot.default_key(), None);
}

fn pressed(text: &str) -> Press {
    Press::Key(key(text).unwrap())
}

#[test]
fn an_allowed_key_is_accepted_and_ends_the_recording() {
    let mut recorder = Recorder::default();
    recorder.start(Screenshot);
    assert_eq!(recorder.recording(), Some((Screenshot, None)));
    assert_eq!(
        recorder.press(pressed("Ctrl+Shift+S")),
        Some(Recorded::Accepted {
            action: Screenshot,
            key: key("Ctrl+Shift+S").unwrap()
        })
    );
    assert_eq!(recorder.recording(), None);
    assert_eq!(recorder.press(pressed("F9")), None);
}

#[test]
fn the_action_s_own_key_is_accepted() {
    let mut recorder = Recorder::default();
    recorder.start(Screenshot);
    assert!(matches!(
        recorder.press(pressed("Ctrl+Shift+F8")),
        Some(Recorded::Accepted { .. })
    ));
}

#[test]
fn a_key_the_rules_refuse_keeps_recording() {
    let mut recorder = Recorder::default();
    recorder.start(Screenshot);
    for press in [
        pressed("A"),
        pressed("Shift+A"),
        pressed("Delete"),
        pressed("Space"),
        Press::Other,
    ] {
        assert_eq!(
            recorder.press(press),
            Some(Recorded::Refused(Refusal::NotAllowed)),
            "{press:?}"
        );
        assert_eq!(recorder.recording(), Some((Screenshot, Some(Refusal::NotAllowed))));
    }
    assert!(matches!(
        recorder.press(pressed("Alt+A")),
        Some(Recorded::Accepted { .. })
    ));
}

#[test]
fn a_key_of_another_action_is_accepted_to_share_it() {
    let mut recorder = Recorder::default();
    recorder.start(Live);
    assert_eq!(
        recorder.press(pressed("Ctrl+Shift+F10")),
        Some(Recorded::Accepted {
            action: Live,
            key: key("Ctrl+Shift+F10").unwrap()
        })
    );
    assert_eq!(recorder.recording(), None);
}

#[test]
fn esc_cancels_and_cancel_stops() {
    let mut recorder = Recorder::default();
    recorder.start(Screenshot);
    recorder.press(pressed("A"));
    assert_eq!(recorder.press(Press::Escape), Some(Recorded::Cancelled));
    assert_eq!(recorder.recording(), None);
    assert!(!recorder.cancel());
    recorder.start(Screenshot);
    assert!(recorder.cancel());
    assert_eq!(recorder.recording(), None);
}

#[test]
fn clear_and_reset_change_the_binding() {
    let mut bindings = vec![(Screenshot, key("Ctrl+F8")), (Record, key("Ctrl+F10")), (Live, None)];
    assign(&mut bindings, Screenshot, None);
    assert_eq!(bindings[0], (Screenshot, None));
    // A default another action has is allowed: they share it.
    assign(&mut bindings, Record, Screenshot.default_key());
    assert_eq!(bindings[1], (Record, key("Ctrl+Shift+F8")));
    assert_eq!(check(Screenshot.default_key().unwrap()), Ok(()));
    assert_eq!(check(key("A").unwrap()), Err(Refusal::NotAllowed));
    assert_eq!(RecordingScreenshot.default_key(), None);
    assert_eq!(Record.default_key(), key("Ctrl+Shift+F10"));
}

#[test]
fn the_edit_writes_the_file_form() {
    let mut settings = Settings {
        hotkeys: keys("Ctrl+F8"),
        ..Settings::default()
    };
    Edit::Key(Screenshot, key("super + shift + s")).apply(&mut settings);
    assert_eq!(settings.hotkeys.screenshot, "Shift+Super+S");
    Edit::Key(Screenshot, None).apply(&mut settings);
    assert_eq!(settings.hotkeys.screenshot, "");
    assert_eq!(read(&settings.hotkeys), with_record(None));
    Edit::Key(Record, key("alt+r")).apply(&mut settings);
    assert_eq!(settings.hotkeys.record, "Alt+R");
    Edit::Key(Record, None).apply(&mut settings);
    assert_eq!(settings.hotkeys.record, "");
    Edit::Key(Live, key("alt+l")).apply(&mut settings);
    assert_eq!(settings.hotkeys.live, "Alt+L");
    Edit::Key(LiveScreenshot, key("ctrl+f8")).apply(&mut settings);
    assert_eq!(settings.hotkeys.live_screenshot, "Ctrl+F8");
    Edit::Key(RecordingScreenshot, key("ctrl+f7")).apply(&mut settings);
    assert_eq!(settings.hotkeys.recording_screenshot, "Ctrl+F7");
}

#[test]
fn window_keys_make_presses_for_the_recorder() {
    let ctrl = Modifiers::default().with(Modifier::Ctrl);
    let down = |key| WindowKey {
        pressed: true,
        repeat: false,
        key,
    };
    assert_eq!(down(Typed::Escape).press(ctrl), Some(Press::Escape));
    assert_eq!(down(Typed::Key(Key::F(8))).press(ctrl), Some(pressed("Ctrl+F8")));
    assert_eq!(down(Typed::Other).press(ctrl), Some(Press::Other));
    assert_eq!(down(Typed::Modifier).press(ctrl), None);
    let up = WindowKey {
        pressed: false,
        ..down(Typed::Key(Key::F(8)))
    };
    assert_eq!(up.press(ctrl), None);
    let repeat = WindowKey {
        repeat: true,
        ..down(Typed::Key(Key::F(8)))
    };
    assert_eq!(repeat.press(ctrl), None);
}

#[test]
fn keys_are_shown_with_the_platform_s_and_the_locale_s_names() {
    let named = |key: Key| format!("<{}>", key.name());
    assert_eq!(shown(key("super+shift+s").unwrap(), true, named), "Shift+Win+S");
    assert_eq!(shown(key("super+shift+s").unwrap(), false, named), "Shift+Super+S");
    assert_eq!(shown(key("Ctrl+F8").unwrap(), true, named), "Ctrl+F8");
    assert_eq!(shown(key("Alt+7").unwrap(), true, named), "Alt+7");
    assert_eq!(shown(key("Ctrl+PageUp").unwrap(), true, named), "Ctrl+<PageUp>");
    assert_eq!(shown(key("Ctrl+Space").unwrap(), false, named), "Ctrl+<Space>");
}

// The feature's logic.

fn handle_with(hotkeys: &mut Hotkeys, event: Event, settings: &Settings) -> Outs {
    let facts = Facts::default();
    let ctx = Ctx {
        now: Instant::now(),
        wall: SystemTime::now(),
        settings,
        facts: &facts,
        os: Os::Windows,
    };
    hotkeys.handle(event, &ctx)
}

fn handle(hotkeys: &mut Hotkeys, event: Event) -> Outs {
    handle_with(hotkeys, event, &Settings::default())
}

/// The hotkeys started with the default keys.
fn started() -> Hotkeys {
    let mut hotkeys = Hotkeys::default();
    handle(&mut hotkeys, Event::Started);
    hotkeys
}

fn facts(hotkeys: &Hotkeys) -> WindowKeys {
    let mut facts = Facts::default();
    hotkeys.publish(&mut facts);
    facts.window_keys
}

fn view(outs: &Outs) -> &View {
    match outs.last() {
        Some(Out::Do(Command::Show(view))) => view,
        other => panic!("no view last: {other:?}"),
    }
}

fn row(view: &View, action: Action) -> &Row {
    view.rows.iter().find(|row| row.action == action).unwrap()
}

/// The defaults as the platform takes them.
fn defaults() -> Bindings {
    registered(&read(&settings::Hotkeys::default()))
}

fn press_of(text: &str) -> WindowKey {
    WindowKey {
        pressed: true,
        repeat: false,
        key: Typed::Key(key(text).unwrap().key),
    }
}

fn modifiers_of(text: &str) -> Modifiers {
    key(text).unwrap().modifiers
}

#[test]
fn nothing_happens_before_the_start_but_the_modifiers() {
    let mut hotkeys = Hotkeys::default();
    for event in [
        Event::RecordClicked(Screenshot),
        Event::LanguageChanged,
        Event::System(HotkeyEvent::Pressed("screenshot".into())),
    ] {
        assert!(handle(&mut hotkeys, event).is_empty());
    }
    assert!(handle(&mut hotkeys, Event::Modifiers(modifiers_of("Ctrl+A"))).is_empty());
    assert_eq!(facts(&hotkeys).modifiers, modifiers_of("Ctrl+A"));
}

#[test]
fn the_start_takes_the_settings_keys_and_shows_them() {
    let settings = Settings {
        hotkeys: keys("F9"),
        ..Settings::default()
    };
    let mut hotkeys = Hotkeys::default();
    let outs = handle_with(&mut hotkeys, Event::Started, &settings);
    assert_eq!(outs[0], Out::Do(Command::Start(registered(&with_record(key("F9"))))));
    let view = view(&outs);
    assert_eq!(view.rows.len(), 5);
    let screenshot = row(view, Screenshot);
    assert_eq!(screenshot.key, Shown::Key(key("F9")));
    assert_eq!(screenshot.default, key("Ctrl+Shift+F8"));
    assert!(!screenshot.is_default);
    assert!(row(view, Record).is_default);
    assert!(!view.window_only && !view.by_desktop);
}

#[test]
fn a_press_tells_every_action_on_its_key_in_order() {
    let mut settings = Settings::default();
    settings.hotkeys.recording_screenshot = settings::DEFAULT_SCREENSHOT_KEY.into();
    let mut hotkeys = Hotkeys::default();
    handle_with(&mut hotkeys, Event::Started, &settings);
    assert_eq!(
        handle(&mut hotkeys, Event::System(HotkeyEvent::Pressed("screenshot".into()))),
        [
            Out::Tell(Note::HotkeyPressed(Screenshot)),
            Out::Tell(Note::HotkeyPressed(RecordingScreenshot))
        ]
    );
    assert!(handle(&mut hotkeys, Event::System(HotkeyEvent::Pressed("banana".into()))).is_empty());
    // Where the desktop owns the keys, it reports each action itself.
    handle(&mut hotkeys, Event::System(HotkeyEvent::DesktopOwned));
    assert_eq!(
        handle(&mut hotkeys, Event::System(HotkeyEvent::Pressed("screenshot".into()))),
        [Out::Tell(Note::HotkeyPressed(Screenshot))]
    );
}

#[test]
fn the_desktop_s_keys_are_shown_where_it_owns_them() {
    let mut hotkeys = started();
    let outs = handle(
        &mut hotkeys,
        Event::System(HotkeyEvent::Bound {
            action: "record".into(),
            shown: Some("Meta+R".into()),
        }),
    );
    assert_eq!(row(view(&outs), Record).key, Shown::Key(key("Ctrl+Shift+F10")));
    let outs = handle(&mut hotkeys, Event::System(HotkeyEvent::DesktopOwned));
    let shown = view(&outs);
    assert!(shown.by_desktop);
    assert_eq!(row(shown, Record).key, Shown::Desktop(Some("Meta+R".into())));
    assert_eq!(row(shown, Screenshot).key, Shown::Desktop(None));
    // A click on a key opens the desktop's settings instead of recording.
    let outs = handle(&mut hotkeys, Event::RecordClicked(Record));
    assert_eq!(outs[0], Out::Do(Command::Configure));
    assert!(!facts(&hotkeys).recording);
    // The portal failed: the window's keys, the app's own again.
    let outs = handle(
        &mut hotkeys,
        Event::System(HotkeyEvent::WindowOnly { unsupported: false }),
    );
    let shown = view(&outs);
    assert!(shown.window_only && !shown.by_desktop && !shown.unsupported);
}

#[test]
fn a_desktop_without_global_shortcuts_is_told_as_the_reason() {
    let mut hotkeys = started();
    let outs = handle(
        &mut hotkeys,
        Event::System(HotkeyEvent::WindowOnly { unsupported: true }),
    );
    assert!(view(&outs).window_only && view(&outs).unsupported);
    // It stays with the rows' next change.
    let outs = handle(&mut hotkeys, Event::Clear(Screenshot));
    assert!(view(&outs).window_only && view(&outs).unsupported);
}

#[test]
fn a_click_records_the_key_and_a_second_click_stops() {
    let mut hotkeys = started();
    let outs = handle(&mut hotkeys, Event::RecordClicked(Screenshot));
    assert_eq!(outs[0], Out::Do(Command::Suspend(true)));
    assert!(row(view(&outs), Screenshot).recording);
    assert!(facts(&hotkeys).recording);
    let outs = handle(&mut hotkeys, Event::RecordClicked(Screenshot));
    assert_eq!(outs[0], Out::Do(Command::Suspend(false)));
    assert!(!row(view(&outs), Screenshot).recording);
    // Another category or the panel closed.
    handle(&mut hotkeys, Event::RecordClicked(Record));
    let outs = handle(&mut hotkeys, Event::CancelRecording);
    assert_eq!(outs[0], Out::Do(Command::Suspend(false)));
    assert!(!facts(&hotkeys).recording);
    // Nothing to cancel: only shown.
    assert!(matches!(
        handle(&mut hotkeys, Event::CancelRecording).as_slice(),
        [Out::Do(Command::Show(_))]
    ));
}

#[test]
fn a_recorded_key_is_registered_and_saved() {
    let mut hotkeys = started();
    handle(&mut hotkeys, Event::RecordClicked(Screenshot));
    handle(&mut hotkeys, Event::Modifiers(modifiers_of("Ctrl+A")));
    // A refused key keeps recording and shows why.
    let symbol = WindowKey {
        key: Typed::Other,
        ..press_of("Delete")
    };
    let outs = handle(&mut hotkeys, Event::WindowKey(symbol));
    assert_eq!(row(view(&outs), Screenshot).refusal, Some(Refusal::NotAllowed));
    // A release is ignored, still shown.
    let release = WindowKey {
        pressed: false,
        ..press_of("Delete")
    };
    assert_eq!(handle(&mut hotkeys, Event::WindowKey(release)).len(), 1);
    let outs = handle(&mut hotkeys, Event::WindowKey(press_of("F7")));
    let mut wanted = defaults();
    wanted[0].1 = key("Ctrl+F7");
    assert_eq!(
        outs[..3],
        [
            Out::Do(Command::Register(wanted)),
            Out::Do(Command::Suspend(false)),
            Out::Save(Edit::Key(Screenshot, key("Ctrl+F7")))
        ]
    );
    assert_eq!(row(view(&outs), Screenshot).key, Shown::Key(key("Ctrl+F7")));
    assert!(!facts(&hotkeys).recording);
}

#[test]
fn esc_cancels_a_recording() {
    let mut hotkeys = started();
    handle(&mut hotkeys, Event::RecordClicked(Live));
    let esc = WindowKey {
        pressed: true,
        repeat: false,
        key: Typed::Escape,
    };
    // Every key event goes to the recorder while it records.
    assert!(facts(&hotkeys).takes(esc));
    let outs = handle(&mut hotkeys, Event::WindowKey(esc));
    assert_eq!(outs[0], Out::Do(Command::Suspend(false)));
    assert_eq!(row(view(&outs), Live).key, Shown::Key(key("Ctrl+Shift+F9")));
    assert!(!facts(&hotkeys).takes(esc));
}

#[test]
fn losing_the_focus_cancels_a_recording() {
    let mut hotkeys = started();
    assert!(handle(&mut hotkeys, Event::FocusLost).is_empty());
    handle(&mut hotkeys, Event::RecordClicked(Record));
    let outs = handle(&mut hotkeys, Event::FocusLost);
    assert_eq!(outs[0], Out::Do(Command::Suspend(false)));
    assert!(!facts(&hotkeys).recording);
}

#[test]
fn clear_and_reset_are_registered_and_saved() {
    let mut hotkeys = started();
    handle(&mut hotkeys, Event::RecordClicked(Record));
    let outs = handle(&mut hotkeys, Event::Clear(Screenshot));
    let mut wanted = defaults();
    wanted[0].1 = None;
    assert_eq!(
        outs[..3],
        [
            Out::Do(Command::Suspend(false)),
            Out::Do(Command::Register(wanted)),
            Out::Save(Edit::Key(Screenshot, None))
        ]
    );
    assert_eq!(row(view(&outs), Screenshot).key, Shown::Key(None));
    let outs = handle(&mut hotkeys, Event::Reset(Screenshot));
    assert_eq!(
        outs[..2],
        [
            Out::Do(Command::Register(defaults())),
            Out::Save(Edit::Key(Screenshot, key("Ctrl+Shift+F8")))
        ]
    );
    assert!(row(view(&outs), Screenshot).is_default);
}

#[test]
fn window_keys_run_actions_only_without_global_keys() {
    let mut hotkeys = started();
    handle(&mut hotkeys, Event::Modifiers(modifiers_of("Ctrl+Shift+A")));
    let f8 = press_of("F8");
    // Global keys work: the system reports the press.
    assert!(!facts(&hotkeys).takes(f8));
    assert!(handle(&mut hotkeys, Event::WindowKey(f8)).is_empty());
    handle(
        &mut hotkeys,
        Event::System(HotkeyEvent::WindowOnly { unsupported: false }),
    );
    assert!(facts(&hotkeys).takes(f8));
    assert_eq!(
        handle(&mut hotkeys, Event::WindowKey(f8)),
        [Out::Tell(Note::HotkeyPressed(Screenshot))]
    );
    // Once per press; other keys reach the window.
    let repeat = WindowKey { repeat: true, ..f8 };
    assert!(!facts(&hotkeys).takes(repeat));
    assert!(handle(&mut hotkeys, Event::WindowKey(repeat)).is_empty());
    assert!(!facts(&hotkeys).takes(press_of("F7")));
    handle(&mut hotkeys, Event::Modifiers(Modifiers::default()));
    assert!(!facts(&hotkeys).takes(f8));
}

#[test]
fn a_language_change_registers_the_names_again() {
    let mut hotkeys = started();
    let outs = handle(&mut hotkeys, Event::LanguageChanged);
    assert_eq!(outs[0], Out::Do(Command::Register(defaults())));
    assert!(matches!(outs[1], Out::Do(Command::Show(_))));
}
