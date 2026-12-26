# Handoff history: Code Structure

Finished sessions moved out of [handoff.md](handoff.md).

## 2026-12-21 to 2026-12-22: diagnosis, spec, plan, tasks

- Six read-only reviews of `main` at `8a2fa9d`: architecture, hygiene, the two roadmap bugs
  (both reproduced), media, audio and platform, live. Reports in diagnosis/.
- Roadmap: #10b narrowed to the structure; new #10c Reliability and #10d Compatibility with the
  decisions in the handoff; Design system renumbered #10e (and #17's dependency).
- spec.md, research.md, checklists/requirements.md.
- 2026-12-22: spec approved; clarifications on latency and the regression pass; card location;
  plan, data model, contract, quickstart, research R7-R9 (router sources checked).
- 2026-12-22: tasks.md from the plan's 15 steps (56 tasks).

## 2026-12-22: steps 1-2 (T001-T009)

- T001 baseline (`8a2fa9d`: 1191 passed, 11 ignored; `App` 81 fields, listed in
  `app/tests/feature_boundary.rs`).
- T002 stale allows and theme values; T003 `typed_mbps`/`chosen_device` in `panel_common.rs`,
  `START_LIMIT` once in `recording.rs` (re-exported by `live.rs`), `QUIT_LIMIT` two values with a
  note, `screens::Consumer::name()` for `who()`; T004 `app/tests/glow_values.rs`; T005 `[lints]`
  in the six library crates, 263 items to `pub(crate)`/`pub(super)`, Windows and Linux.
- T006-T008: `core/{mod,router,route,proxy}.rs`, router tests with two fake features,
  `features::All`, `App::dispatch` + `App::legacy_event`, the router's wake time in
  `about_to_wait`. T009 `app/tests/feature_boundary.rs` (deny list, event coverage, `App` fields).
- Release build green; manual run on Windows after step 2 (maintainer): normal, no warning or error.
- Decisions of that session: the router is generic over a `Features` trait so its tests use fakes;
  `Msg::Tick`/`Msg::Quit` are spread into each feature's message and queued; `Turn::step` is the
  one way a feature's outs are carried out; `core::Proxy` wraps winit's proxy (`send_event` takes
  any `Into<Msg>`); `mod core` keeps `#[expect(dead_code, reason)]` until the contract is used
  whole; `Note::Probe`/`Facts::probe` only under `cfg(test)`; `Os::CURRENT` reads
  `platform::IS_WINDOWS`; `APP_FIELDS` must shrink.

## 2026-12-22: step 3, leaf features (T010-T015)

- T010 `appearance`: `theme.rs`, `i18n.rs` moved to `features/appearance/logic/` (their system
  reads, `sys_locale` and `platform::theme`, to `io.rs`); theme pick, system theme and language
  pick as events; the language switch's stage timing in `io.rs`, the "switch to first image"
  timing on `Ui` (`time_switch`, `take_switch`, `time_language_stages`).
- T011 `tray`: icon create/remove, labels, activity (tray icon and taskbar button); publishes
  `Facts::tray_shown` (read by `App::close` and the hidden start).
- T012 `power`: one rule (`power::logic::want`), the union of `hold_display` and `update_awake`,
  tested for every case of both; `crates/platform/src/awake.rs` and its two OS files folded into
  `power.rs` (`DisplayHold::new(reason)` + `keep_surface(window)`; Linux: bus inhibit plus the
  Wayland surface inhibitor, which keeps its window alive until it is destroyed; Windows: one
  power request, `windows` crate only; `windows-sys` lost its `Power` and `SystemServices`
  features).
- T013 `notices`: `notices.rs` moved to `features/notices/logic.rs`; settings notices are data
  (`Notice` enum) and their texts, like the event notices', are read in `ui.rs`; focus, the event
  notice shown, its serial and the unseen live end live in the feature; `Note::ShowNotice` is the
  way in (App's `event_notice` tells it).
- T014 `settings_panel`: Start in fullscreen, Start with the system (the executor reads autostart
  when the panel opens, FR-009), notification position, the Folders rows and dialog. The Language
  and Theme selects are bound by `appearance::ui::bind`, Keep in tray by `tray::ui::bind`.
- `App::drain` runs at the end of `about_to_wait`, so a message queued outside a drain (window
  events, timers) is handled before the loop waits.
- Boundary test: `PLATFORM_DATA` now matches whole paths (`tray::Activity`, the one entry).
- T015 Linux (`44f718b`): fmt and clippy clean, 1215 passed, 10 ignored, release build green; a
  12 s release run with the card: system theme read by `appearance`, the card playing (first
  frame 0.45 s after open), `display: kept on (preview)` and the screen saver's hold taken
  (`power`), no warning or error of ours (the usual `sctk_adwaita` line only).

## 2026-12-22: step 4, hotkeys and screenshot (T016-T017)

- T016 `hotkeys` (`02b1cc5`): actions are `hotkeys::Action` (an enum; its `name()` is the
  platform's and Slint's string); bindings, recorder, modifiers held and the desktop's reported
  keys in the logic; `platform::Hotkeys` in `io.rs`; the Hotkeys category, the tooltips and the
  winit key conversion in `ui.rs`. A press tells `Note::HotkeyPressed(action)`, routed to
  `Msg::Legacy(UserEvent::HotkeyPressed)` (App runs the action). The window's key handling reads
  `Facts::window_keys` (`WindowKeys::takes`) to keep a recorded key, or a window-only bound key,
  from Slint, then dispatches `hotkeys::Event::WindowKey`; `ModifiersChanged` dispatches
  `Event::Modifiers` at once so the next key sees them.
- Platform: `HotkeyEvent::DesktopOwned` (sent by the Linux portal when its session exists)
  replaces `Hotkeys::changed_by_desktop()`, which the logic could not read; a later `WindowOnly`
  ends it. Built and tested on Linux, not run under Wayland yet (step 13 regression pass).
- T017 `screenshot` (`7850cc0`): `screenshot.rs` became `features/screenshot/io.rs` (worker, PNG,
  folder, `LocalTime`); requests under way, the output rule (not running → "Not recording"/"Not
  live", no pipeline → nothing), the notices and `--screenshot-every` (a `Tick` with
  `next_wake`, the router's first) in the logic; `picked_folder` and `short_folder` in the logic.
  `Shared` gained the video thread's `inbox`. The sound is `Note::PlaySound(Sound)` (to App until
  #7 sounds moves); `--screenshot-every` tells `Note::ScreenshotDue` (App answers with the
  preview's state). Quit: `screenshot::Event::Exiting` stops the worker where the old code did.
- Linux after step 4 (`7850cc0`, build and tests only, no run): clippy clean, 1235 passed, 10
  ignored.

## 2026-12-22: step 5, window (T018)
- T018 `window`: `placement.rs` and `frame.rs` became `features/window/logic/` (frame's types are
  the logic's own: `Edge`, `Pointer`, `Rect`; saving the placement is `placement::save`, applied
  as `Edit::Placement`), `cursor.rs` became `features/window/io/cursor.rs`. The logic holds the
  open/gone/reopen flags, the backdrop, placement changed, awaiting size, the fullscreen leave
  deadline, the resize edge, the UI pacing (last image, refresh, `ui_waits`) and publishes
  `window_gone`, `window_edge`, `monitor_refresh`. The executor holds the snap flyout, the grab
  hands, the monitor handle and its refresh, the snapped rect, the last cursor, snap button and
  scene (caches of what the system or the video thread was last given), draws the UI
  (`Command::Draw`) and makes the window (`io::create_window`). `ui.rs` binds the title bar and
  converts winit (own keys, edges, cursors, monitors, `on_screen`).
- `App` keeps making and dropping the window and its video thread (`open_window`, and
  `UserEvent::WindowGone` stops the thread and drops the window); `Shared` gained `video` and
  `event_loop` (custom cursors need it; `App::handle_with` passes it from the drain). `App` sets
  `self.window` inside `open_window`, before the video thread starts, so the executor attaches
  first as before.
- Every window event is dispatched (drained at once), as the hotkeys' keys already were;
  `about_to_wait` hands `window::Event::Idle { animating }` (placement save, draw when due) and
  the window's fullscreen leave and UI refresh are its `next_wake` (the `Tick` comes before the
  screenshot's). A feature wake already past is moved 1 ms on, as the UI's was.
- New notes: `WindowFocus` (notices, and on a loss the hotkeys), `WindowShown` (App's
  `update_power`), `WindowHidden` (App: power, preview hidden), `WindowGone` (notices, then App),
  `QuitAsked` (App's `quit`). `UserEvent::Window` and `Snap` are gone; `ShowInfo` is queued
  after `window::Event::MonitorCheck` so the bubbles read a refresh just read (Wayland).
- Built, clippy and tests only: the app was not run on screen after T018 (no foreground run asked
  yet). The window's paths (fullscreen and its leave, snap, resize edges, grab hands, tray hide and
  show) are checked by the regression pass (steps 13, 14), and on Linux at T024.

## 2026-12-22: step 6, preview (T019)
- T019 `preview` (`7025013`): `preview.rs` became `features/preview/logic/machine.rs` (`Machine`;
  camera access is a value set by the logic, no reader closure; `Open` keeps the device name and
  the playing format). The logic (`logic.rs`) holds the machine, the menus cache, the held session
  (device, session, fps, number), monitor and its access, the relist queue, the 1 s tick and the
  wake gap; it publishes `Facts::preview` (`Published`: state, device, hidden, menus' range,
  previewed session, stats source). `io.rs` holds the `capture::Monitor`, the camera access read
  and the hub calls (`Shared` lends the source hub until it becomes a service in step 8); `ui.rs`
  binds the toolbar, menus, Try again and the toggle.
- Notes to `App` (until their readers move): `PreviewClosed` (sound and feed), `PreviewOpened`
  (feed, sound, bubbles), `PreviewJoined`, `PreviewState` (the state message, still composed in
  `App::show_preview_state` until the view moves, T022), `PreviewChanged` (audio, record and
  stream rows, view), `MenusPicked`. Recording and live tell the preview with
  `Event::Recorded`/`Streamed` (its locks).
- Tests: 17 logic tests (every event, R8 cases 2 and 3, the edits). `capture::Device` compares
  without its GStreamer handle (manual `PartialEq`).
- Accepted differences (same end state, FR-001): the camera access is read for each preview
  event (four registry reads on Windows) instead of on demand; the preview's 1 s tick runs as the
  features' `Tick`, before the recording and live ticks still in `App`; sound, feed and bubbles
  after a join arrive through queued notes (R8 case 3); a session acquired too late is dropped
  without opening and closing sound and feed; the device monitor stops at the start of quit,
  before the recordings are dropped.
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).

## 2026-12-22: step 6, bubbles (T020)

- T020 `bubbles` (`939dc97`): `bubbles.rs` and `latency.rs` became
  `features/bubbles/logic/arrangement.rs` and `logic/latency.rs` (`latency::Platform` gone: the
  estimate and calibration take `core::Os`; `arrangement::reset` gone: Reset saves
  `Arrangement::default()`). The logic holds the fade-in time, ready and the last second's
  summary, decides when the bubbles appear and builds their texts (`Info`, the mode tag as
  `Tag::Named`/`Custom`; the Custom text is read by `ui.rs`); displays and arrangement are
  `Edit`s. `ui.rs` binds the display menus, drag, Pin and the settings panel's Reset;
  `SettingChange` lost its six bubble rows (recording and live displays stay in `App`).
- What the video area shows still comes from `App::show_info` as `Event::Show(Option<Shown>)`
  (the viewed source or the preview fact) until the view moves (T022); the bubbles ask for it
  with `Note::InfoDue` (→ `UserEvent::ShowInfo`) after a second, the fade-in's end (their
  `Tick`) and a latency or fps display pick. `Note::PreviewState` reaches the bubbles (their wait)
  before `App`'s state message; `UserEvent::PreviewState` has no field now.
- `UserEvent::Second` stays in `App`: the window's `MonitorCheck` first, then the bubbles'
  `Second`, so the window's `Refresh` answer is queued before the show (as before).
- Tests: 10 logic tests (every event; the wait for the fade-in and the first second; a new
  source; Custom; the estimate per system and monitor; displays; pin, move, reset keeping the
  displays), the `InfoDue` route.
- Accepted differences (same end state, FR-001): the fade-in's end and a display pick show the
  bubbles through a queued note in the same drain instead of at once.
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).

## 2026-12-22: step 6, backdrop (T021)
- T021 `backdrop`: `Backdrop` became `features/backdrop/logic.rs` `Look` (watermark and shadow
  strength, from `settings::Preview`); the logic saves Background, Watermark, Shadow and the ambient
  light (slider and wheel, `crate::audio::Wheel` until the preview audio moves) as `Edit`s and
  shows the look it leaves (`Command::Show`: `video_black`, the ambient button, a redraw). `ui.rs`
  binds the three settings rows and the ambient button; `SettingChange` lost Background,
  Watermark, Shadow and Ambient, `UserEvent::AmbientWheel` and `App::ambient_wheel` are gone.
- The window keeps no copy of the backdrop: its `Draw` reads `Look::from(&ctx.settings.preview)`;
  `window::Event::Backdrop` and `Window::new`'s backdrop are gone.
- `app/src/shadows.rs` stays where it is: it makes the raised surfaces' images for Slint's
  `Theme.surface` (menus, selects, notices), not the video's shadow; it is a generic Slint helper
  beside `ui.rs` (data-model.md updated).
- Tests: 4 logic tests (every event and edit, the wheel's notches and clamp, watermark tone,
  shadow strength); the window's draw test reads the saved backdrop.
- Accepted differences (same end state, FR-001): a backdrop change reaches the next draw through
  the settings instead of a queued window event; a Background or Watermark change also sets the
  ambient button to its saved values (unchanged).
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).

## 2026-12-22: step 6, view (T022)

- T022 `view` (`4364358`): `app/view.rs` became `features/view/logic.rs` (`View`: who is viewed, the
  preview's feed, what the bubbles describe of the viewed source). It decides **View in preview**
  (`can_view`, the last pressed wins, back to preview), the video thread's session, the hub's
  viewed device (`Command::MarkDevice` through `Shared::sources`), the footers' buttons and the
  toolbar (`Controls`) and the video area's state message (`State`: the preview's state with its
  device's name and the waiting rule, or the viewed source's; "Recording continues"). `ui.rs`
  shows them and names screens (`screen_name`); `io.rs` holds `ViewSink` and the inbox sink.
- It publishes `Facts::view` (`viewing`, `shown`); `view::logic::shown(facts)` says what the
  video area shows (the viewed source, else the preview's playing device). The bubbles read it on
  `bubbles::Event::Show` (no payload now); `Note::InfoDue` routes to them directly.
  `App::show_info`, `UserEvent::ShowInfo`, `App::new_source_info`, `App::device_viewable` and
  the `preview_feed`/`viewing` fields are gone.
- New notes: `NewSource` (→ bubbles) and `StateShown` (→ `UserEvent::StateShown`: `App` shows
  the audio state and runs `update_power`, until the sound and the power move).
  `Note::PreviewClosed`/`PreviewOpened` reach the view first (feed), then `App` (sound);
  `UserEvent::PreviewOpened` lost its feed. The test video hands its feed to the view.
- `App` keeps thin wrappers (`view_sources`, `start_view`, `end_view`, `toggle_view`,
  `view_changed`, `show_view`, `show_preview_state`, `device_plays`): it builds the recording's
  and the live's `Sources` payload for every view event and makes and removes the screens' view
  taps itself (`view_screen`), since the screen hub and the held screens stay in `App` until
  step 8. `end_view` removes the tap before the view's `End`, so a release still untaps before
  it closes the screen.
- Tests: 10 logic tests (every event; can view; last pressed wins with the device marks; back to
  preview with the feed kept while viewing; minimized; footers; the preview's state; a closed
  preview), 2 route tests; the bubbles' tests publish the shown source as the view does.
- Accepted differences (same end state, FR-001): the bubbles describe the viewed source as
  reported at the last view event, not read again at each second (every change of it reaches the
  view through `view_changed`, the language through the state message); a new source reaches
  the bubbles through a queued note in the same drain; on a start that replaces the other
  consumer's source, its screen tap goes after the new session is set (the inbox drops frames of
  another session); the footers, toolbar and state message are set before the new screen tap.
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).


## 2026-12-22: step 6, router tests and Linux check (T023-T024)

- T023 (`d8a9f3f`): three router tests in `core/route.rs`, with the real router, routing table
  and preview logic and a fake hub (`PreviewRun`): R8 case 2 (the `Added` command runs before the
  preview's `Open` in the same turn), case 3 (a join gives, in the same drain, the view's feed,
  the sound's `PreviewOpened`, then `PreviewJoined` for `App` to replay the session's events; the
  preview holds the session), and the tick part of case 7 (window, screenshot, preview, bubbles;
  only the due ones).
- The tick order moved from `features::Bound::spread` into the routing table:
  `route::ticks(Wakes, now)`; `All::wakes()` gives the wakes, `All::next_wake` their earliest.
  No behavior change. The recording and live ticks, display hold and audio access check still run
  in `App::tick` after the features' ticks (T019 accepted difference).
- T024 Linux (`932b4af`, CachyOS, KDE Wayland, card in the Linux PC): fmt and clippy clean, 1304
  passed, 0 failed, 10 ignored (Windows 1323: the same 19 Windows-only tests as at T015), release
  build green. A release run with `--stats`, card in the preview, Keep in tray on for the run:
  - Tray (T018 destroy and reopen): closing the window hides it in the tray (window gone, GPU
    performance released, card and its audio closed, idle rules back); the icon's Activate makes
    the window again at its placement and reopens the card (first frame 443-449 ms); twice in a
    row. The preview state stays `Playing` while hidden, as on `main` (the machine's `Hidden`
    is unchanged).
  - Recording (Ctrl+Shift+F10) of a v4l2loopback test camera (`/dev/video10`) while the card
    plays: **View in preview** (Record footer's eye) shows the camera in the video area, the
    toolbar and the bubbles; hiding and showing the window during it keeps the view and the
    recording (record tap 2 goes to capture while the preview is closed, back to the preview
    after); **Back to preview** shows the card again; the stop saves a plain MP4 (H.264
    1920x1080@60, 3 AAC tracks, 54.7 s, copied in 175 ms) and the Saved notice.
  - No warning or error of ours in the log. Settings, the virtual camera and the test file were
    removed after the run (helpers: `~/capx/t024.sh` on the Linux PC).

## 2026-12-22: step 7, audio service (T025)

- T025 (`eeeebbd`): `app/src/services/audio.rs` (`Audio`: the monitor, the preview's `Feed`, the
  sessions closing, `CLOSE_WAIT`, the quit wait; `Feed`, `Closed`, `Closing` with their tests).
  `App` owns it and lends it through `Shared::audio`; `Sound` took it as a parameter until
  T026-T028. 1324 passed, 11 ignored.
- Decision: the service keeps one closing list; an apps capture (`ClosingKind::Apps`) holds no
  device, so it never holds a new preview session back (`Audio::held`), only the quit waits for
  it, as before with its own list. The preview's `Feed` lives in the service, not in the session:
  the inputs route taps to it and the sounds mix their voice over it.

## 2026-12-22: step 7, preview audio (T026)

- T026 (`157bdcf`): `app/src/features/preview_audio/` (logic with `AudioController` in
  `logic/controller.rs`, moved from `app/src/audio.rs`; `io.rs` with the preview part of
  `sound.rs`; `ui.rs` with `show_audio` and the audio rows from `ui.rs`). `Wheel` moved to
  `app/src/core/wheel.rs`. The fact `Facts::preview_audio` (inputs, paired input, sound output,
  output format) and the note `PreviewAudioChanged`. R8 case 5:
  `an_audio_pick_is_saved_before_the_open_it_leads_to` (router) and
  `a_picked_input_is_saved_before_the_controller_hears_it` (logic). 1344 passed, 11 ignored.

## 2026-12-22: step 7, inputs (T027)

- T027 (`6448148`): `app/src/features/inputs/` (logic `Inputs` around the `InputHub`, moved to
  `logic/hub.rs` from `app/src/inputs.rs`; `io.rs` with the capture streams, the taps and
  System's and the apps' captures from `sound.rs`; `io/tap.rs` from `app/src/sound/tap.rs`, its
  `Taps` imported by `services/audio.rs`). The preview audio's bridge commands `MonitorHeard`,
  `InputLive`, `InputLost` and its calls into `Sound` became notes: `AudioMonitor`,
  `PreviewInputAsked`, `PreviewInputLive`, `PreviewInputLost`, `PreviewAudioClosing`,
  `PreviewAudioClosed` (to the inputs) and `AudioReleased` (a capture stream's `Closed`, to the
  preview audio's `Released`). `UserEvent::Capture` and `AppsCapture` are gone: the captures send
  `inputs::Event`s. R8 test: `the_inputs_hear_an_open_before_the_executor_tries_it` (logic).
  1356 passed, 11 ignored.

## 2026-12-22: step 7, event sounds (T028)

- T028 (`cb81290`): `app/src/features/sounds/` (logic `Sounds` with `Router` and `Queue` in
  `logic/router.rs`, moved from `app/src/sounds.rs`; `io.rs` with the embedded sounds, the voices
  and the output-only session). `app/src/sound.rs`, `Shared::sound`, `App::sound`,
  `UserEvent::SoundSession` and `UserEvent::PlaySound` are gone. `Note::PlaySound` reaches
  `sounds::Event::Play`; the preview audio's commands `OutputOpen` and `OutputClosed` became the
  note `PreviewOutput(OutputState)`; an output-only session's `Closed` tells `AudioReleased`. R8
  test: `the_inputs_and_the_event_sounds_hear_an_open_before_the_executor_tries_it` (preview audio
  logic) and `the_preview_opening_closes_its_own_session` (sounds logic). 1365 passed, 11 ignored.

## 2026-12-22: step 7, Linux check

- On `cb81290` (CachyOS, KDE Wayland, card in the Linux PC): fmt and clippy (workspace) clean,
  1346 passed, 0 failed, 10 ignored (Windows 1365: the same 19 Windows-only tests), release build
  green. A release run with `--stats`, card in the preview, a 440 Hz tone from `gst-launch-1.0`:
  - Event sounds: Screenshot, RecordStart and RecordStop `asked on the default output` and
    `playing at 48000 Hz` on the preview's feed. With the preview audio set to No audio, a
    screenshot opened the output-only session (`sound session 1: open None`, opened 73 ms later),
    played, and the session closed 4.9 s after the play (the sound plus the 3 s wait).
  - Recording (Ctrl+Shift+F10) with the card's input, System and an app track (`gst-launch-1.0`,
    excluded from System): 3 sources; the card's input taps the preview (`record tap 2: Preview`).
    Picking another preview input while it records: the record tap moves to a capture of its own
    (`Capture(1)`, opened 54 ms later) as the preview session reopens on the new input; Auto back:
    the tap returns to the preview and the capture closes. The stop saves a plain MP4 (H.264
    1920x1080@60, 4 AAC tracks Mix, System, the card's input and the app, 22.6 s, copied in 77 ms);
    the tone is in the app track and the Mix (-17 dB), System and the card's input silent (nothing
    else played).
  - No warning or error of ours in the log (only `sctk_adwaita` button warnings, a library's).
    Settings restored, test files removed (scripts: `~/capx/s7.sh`, `~/capx/s7b.sh`).

## 2026-12-22: step 8, hubs to services (T029)

- T029 (`0a97ef4`): `git mv` of `app/src/sources.rs` and `app/src/screens.rs` into
  `app/src/services/`, their tests with them; only the paths changed (`crate::services::sources`,
  `crate::services::screens`). Their callers stay `App` and its `app/` files until each consumer
  moves (T030-T032). 1365 passed, 11 ignored.

## 2026-12-22: step 8, device source (T030)

- T030 (`1e0bb43`): `app/src/features/device_source/` (logic `DeviceSource` with one `Hold` per
  consumer: id, waiting until, missing, native; one `START_WAIT`; `io.rs` with the hub's calls:
  `hold`, `release`, `tap`, `untap`, `tap_dropped`, and `Command::RetrySignal`).
  `app/src/app/live_device.rs` is gone; `app/src/app/device_source.rs` keeps only `App`'s side for
  both consumers (the device each chooses, `Prepared`, and `held_device_changed`), consumer-generic.
  `Recordings::device` and `Lives::device` are gone: `App` reads the holds from the fact
  `Facts::device_source`. `TAP_DEPTH` moved to `services/sources.rs`. New notes: `DeviceHeld`,
  `HeldDeviceChanged`, `PreviewSessionEvent`, `DeviceSignalLost`. R8 case 1 logic test:
  `a_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry`. Clippy,
  fmt and 1378 tests green; no app run (as T026-T028).

## 2026-12-22: step 8, screen source (T031)

- T031 (`eb6ca27`): `app/src/features/screen_source/` (logic `ScreenSource` with one `Hold` per
  consumer: target, stage `Casting`/`Opening(until)`/`Framing(until)`/`Ready`/`Failed`, size,
  choices, token, resized, joined, session number, portal serial, cast ended; `OPEN_WAIT`,
  `FRAME_WAIT`; the reopen at the size `Playing` gave, the minimized start, the hub's changes and
  the portal's events decided there; `Edit::Token` saves the portal's token). `io.rs` keeps the
  handles per consumer (the portal's session and stream, the feed's last frame, the precise
  timers) and the hub's calls; `io/sessions.rs` is `app/src/app/screen_sessions.rs` (`git mv`),
  whose first frame now goes straight to the feature (`Event::Frame`; `UserEvent::ScreenFrame` is
  gone). The screen hub stays `App`'s field, lent as `Shared::screens`. `app/src/app/screen_source.rs`
  keeps `App`'s side, one method per action taking the consumer; `Recordings::screen` and
  `Lives::screen` are gone: `App` reads the holds from the fact `Facts::screen_source`. New note
  `HeldScreenChanged`. 18 logic tests, the two moved io tests, a route test. Clippy, fmt and 1395
  tests green; no app run (as T026-T030).

## 2026-12-22: step 8, source tabs (T032)

- T032 (`633ad32`): `app/src/features/source_tabs/` (logic `SourceTabs`: the card tab shown, the
  Screens and Windows lists in their places, listing, the next list time, the thumbnails wanted,
  the windows picked in this run; per panel the Screen or window tab shown, the portal asked
  (picker or restore), the stream open, the card (name, window, size), restored once;
  `Edit::Token`). `io.rs` keeps the list worker, `Thumbnails`, the images and icons, and per panel
  the portal session asked, the open stream, the card image's session and image, a stream handed
  back. `ui.rs` reads what the panels show (`view`), sets the tabs' start (`init`) and shows the
  cards. `Handed` and `OpenCast` moved to `app/src/services/cast.rs`. `app/src/app/source_cards.rs`
  and `source_portal.rs` are gone; `app/src/app/source_tabs.rs` keeps `App`'s side (the lock, the
  picks' effects, the Title bar switches, take and hand back, the panels shown on their cast tab,
  the facts read). `App` fields `cards` and `portals` gone. New notes `SourcePicked(Panel, Pick)`
  and `PanelCastChanged(Panel)`; new fact `Facts::source_tabs`; `UserEvent::SourceCards`,
  `SourceCast`, `CastImage` replaced by `UserEvent::SourceTabs(TabsUi)`. Boundary test:
  `capture::Screen`, `Window`, `Thumbnail`, `Rgba` added to the platform data a logic may name. 15
  logic tests and a route test. Clippy, fmt and 1411 tests green; no app run (as T026-T031).

## 2026-12-22: step 8, router tests (T033)

- T033 (`a1fe286`): three router tests in `app/src/core/route.rs` with the real router, routing
  table and logic (fake executors, as T023). Case 1
  (`a_device_session_event_reaches_the_recording_then_the_live_then_the_preview_then_the_retry`):
  `Playing` reaches `App` as the recording's `Plays`, then the live's, then the preview's session
  event; No signal: the recording's `Missing`, the live's, the preview's event, then the
  executor's retry. Case 4 (`a_screen_s_first_frame_starts_the_recording_then_the_live_in_the_same_drain`,
  `a_screen_that_plays_with_a_frame_starts_the_live_in_the_same_drain`): a shared session's first
  frame tells the recording's `Ready` then the live's in the same drain; when `App` handles each
  `Ready`, `Facts::screen_source` already shows the hold `Ready` with its size (same end state as
  `main`). 1414 passed, 11 ignored.

## 2026-12-22: step 8, Linux check (T034)

- On `a1fe286` (CachyOS, KDE Wayland, card in the Linux PC): fmt and clippy (workspace) clean,
  1395 passed, 0 failed, 10 ignored (Windows 1414: the same 19 Windows-only tests), release build
  green. Release runs with `--stats` (script `~/capx/t034a.sh` for the card; the portal part by
  hand over SSH, with screenshots):
  - T030, the card: a recording and a live that follow the preview join its session; with the
    preview on a virtual camera, the recording opens the card itself (`waiting for ... to play`,
    plays at once) and the live joins it. The card made missing in software during both (its USB
    device 4-3 unbound on its own controller, nothing touched): the recording's `missing` then
    the live's, the last frame held (the viewer kept getting bytes), the preview audio
    Disconnected; bound again: the session reopened for both, the recording's `back` then the
    live's. Files: H.264 1920x1080@60 with 3 AAC tracks, 12.0 s and 38.3 s (missing 10.5 s noted).
  - T031, the portal: the live with no token opens the Stream panel on Screen or window; the
    picker cancelled (`the picker was closed; the source stays as it was`); a recording of the
    screen through its saved token (no picker) while the live runs; the system stopping each
    sharing (the KDE portal's `Session.Close` on its session object): `recording: the sharing
    stopped`, file saved with reason SharingStopped (70.4 s), then `live: the sharing stopped`,
    notice "Transmissão encerrada · Compartilhamento encerrado". The GStreamer errors of the
    PipeWire source as its node goes are expected.
  - T032, the tab: Choose shows the screen's image and "1920 × 1080"; Change then cancel keeps the
    source and the session; Go live takes the panel's session (no second picker); after a restart
    the saved source is restored on the tab's first show (no picker); Stop from the open panel
    hands the session back (`keeps portal session 2`); the Devices tab closes it. The restore runs
    once per run (`restored`, as on `main`): shown again, the card keeps the choice without a
    session and Go live opens one from the token. Quit leaves no portal session.
  - No warning or error of ours beyond the expected ones of the card's removal. Settings
    restored, test files removed.

## 2026-12-22: step 9, shared panel code (T035)

- T035, the shared panel code (hygiene B3): `app/src/panel_common.rs` became `app/src/panels/`:
  `mod.rs` (`Panel`, `chosen_device`, `DeviceRow`, `device_rows`, `device_choice`), `cards.rs`
  (the source tabs' cards and images, unchanged), `audio.rs` (the Audio list's rows and edits from
  `record_panel.rs`, with their tests, and one `AudioUi`), `quality.rs` (one `QualitySource`,
  `QualityRows` with the panel's own rows in `PanelRows::{Record, Stream}`, one `QualityUi`,
  `typed_mbps`, `mbps_text`) and `ui.rs` (the `bind_shared!` macro for the 20 callbacks both panels
  share: Audio, Resolution, FPS, Bitrate and the source tabs' cards and cast; the Devices tab's
  model, the Add device rows, the source's name, the Native items, `move_shown_source`).
  `record_panel.rs` and `stream_panel.rs` keep each panel's own builders; the two `AudioUi`, the
  two `QualityUi` and `stream_rows::bind_audio` are gone. The Stream panel's Slint callback
  `quality-rate-picked` is now `quality-fps-picked`, as the Record panel's. 1414 passed, 11
  ignored; clippy clean.

## 2026-12-22: step 9, recording, first commit (T036)

- T036, first of two commits (`34c1aae`): `app/src/recording.rs` became
  `app/src/features/recording/logic.rs` (git mv). The machine is `Machine` with its `Step`s; the
  feature `Recording` wraps it (`impl Logic`), keeps the encoder table (`Encoders`, from
  `app/src/app/recorder.rs`), Start's measures and plan, what the footer and the bubble show, and
  publishes `facts.recording` (phase, footer values, quit, table, live encoder). `io.rs` keeps the
  recorder (`Running`, its serial filter in `Io::current`), the copies, the probe, the folder
  (`folder`, `default_folder`, moved from the logic: a platform call) and the measures; `ui.rs`
  binds the recording bubble's display menu (`SettingChange::RecordingDisplay` gone).
  `UserEvent::{Encoders, Recorder, Copied}` gone; `RecordingBuilt`, `RecordingReleasing`,
  `RecordingChanged`, `EncodersChanged` reach `App` from the notes of the same names (`WindowAsked`
  becomes `ShowWindow`). The boundary test allows `screencast::CastKind` and
  `audio::SYSTEM_IN_PARTS`. 1424 passed, 11 ignored; clippy clean. 10 new tests cover every new
  `Event` variant and the release order.

## 2026-12-23: step 9, recording, second commit (T036)

- T036, second commit (`d90f607`): the Record panel moved into the recording feature.
  `app/src/record_panel.rs` became `app/src/features/recording/logic/panel.rs` (git mv) with the
  panel's state (`Panel`: the rows last shown, the window picked, its Audio list) and decisions
  (device pick, picks, Audio edits, Quality choices, Title bar, category); the executor side is
  `app/src/features/recording/panel.rs` (the rows into Slint, the screens and windows listed while
  Quality shows, the known apps, a typed or picked executable named); `ui.rs` binds the whole Record
  panel (`bind_record` gone). `app/src/app/record_audio.rs` became `app/src/app/apps.rs` (the
  watcher, Escape over a sheet, the Stream panel's known apps and dialog);
  `app/src/app/record_quality.rs` is gone. New service `app/src/services/apps.rs` (`Apps`: the
  watcher, the running apps, the icons, the dialog, `typed_app`), lent through `Shared::apps` and
  used by `App` for the Stream panel. `App` fields `record_devices`, `record_audio`,
  `record_quality`, `record_apps` gone (`apps` added as a shared service); `recordings` keeps the
  taps alone. `UserEvent::{RecordAudio, RecordQuality, EncodersChanged}` and
  `SettingChange::RecordCategory` gone, `UserEvent::RecordWindowPicked` added; `Note::EncodersChanged`
  gone, `Note::RecordWindowPicked` (to `App`, which tells the cards both panels' windows) and
  `Note::RecordSourceChosen` (to the source tabs' `Show`) added. 1431 passed, 11 ignored; clippy
  clean; 7 new tests (every new `Event` variant, the two routes).

## 2026-12-23: step 10, one pipeline shape (T037)

- T037 (`20d4071`): one `Running` for the recording and the live in
  `app/src/panels/running.rs` (serial, `Recorder`, encoder, `--stats` plan and clock;
  `Running::start` builds it, `stats_due` and `print_stats` pace and print the line, the pure
  `due` tested). One clock and sample in `app/src/stats.rs`: `PipelinePlan` (was `RecordPlan`),
  `PipelineSample` (`server: None` gives `[record]` with `size=`, `Some` gives `[live]` with
  `chunks= out= viewers= skips=`), `PipelineClock` (was `RecordClock` and `LiveClock`); the lines
  are byte for byte as before (the format tests unchanged). `App::print_record_stats`,
  `recording_sample`, `print_live_stats` and `live_tap_dropped` became one
  `App::print_pipeline_stats(consumer, now)` (app/src/app/recorder.rs), called for the recording
  then the live, as before. 1433 passed, 11 ignored (2 new tests); clippy clean.

## 2026-12-23: step 10, live, first commit (T038)

- T038, first of three commits (`2bb055e`): `app/src/live.rs` became
  `app/src/features/live/logic.rs` and `app/src/router.rs` became `app/src/features/live/router.rs`
  (git mv). The machine is `Machine` with its `Step`s; the feature `Live` wraps it (`impl Logic`,
  `Event` = `Input { event, uptime, chunks }`): the port and the password the server has, the
  encoder of the last pipeline, whether a pipeline, a server and the router openings run, the parts
  still stopping (`Ended` follows when none is left and the sources are let go), the mix
  (`Mixed`), the sleep check, the footer's second, and the steps held while `App` lets the sources
  go (`Release::Feeding` for an Apply, `Release::All` for the end, as the recording's `steps`). It
  publishes `facts.live` (`Published { machine, mixed, quit }`). `io.rs` keeps the server (with
  its serial filter in `Io::current`), the live `Running`, the router keeper and the cleanup;
  `ui.rs` binds the live bubble's display menu (`SettingChange::LiveDisplay` gone).
  `UserEvent::{LiveServer, LiveRecorder, LiveStopped, Router}` gone (their events are `Msg::Live`);
  new notes `LiveStarting`, `LiveEnded` (to the notices), `LiveEncoderFailed` (to the recording),
  and to `App` until the glue, the Stream panel and Access move: `LiveBound`, `LiveBuilt`,
  `LiveSwap`, `LiveReleasing`, `LiveShown`, `LiveRouterStarted`, `LiveRouterFound`,
  `LiveServerClosed`, `OpeningsSaved` (`App` flushes the settings). `App` keeps in `Lives` the
  window picked, its Audio list, `from`, `lower`, the taps, the pending shown and `viewed`;
  `App::event_notice`, `App::play_sound` and `Running::encoder` went (no reader left). 1448
  passed, 11 ignored (15 new tests: every new `Event` variant, the release order, the end once
  every part stopped, the sleep, UPnP off, the old server's events); clippy clean.

## 2026-12-23: step 10, live, Stream panel (T038)

- T038, second of three commits (`5f274e1`): `app/src/stream_panel.rs` became the logic's
  `app/src/features/live/logic/panel.rs` (`Panel`: the rows last shown, the window picked in this
  run and its Audio list; `Part`, `Listed`, `Opened`; its pure rules and tests, in
  `logic/panel/tests.rs`); `app/src/app/stream_rows.rs` became the executor's
  `app/src/features/live/panel.rs`; `bind_stream` became `features::live::ui::bind`. New live
  events `Show`, `MenusReset`, `Category`, `Device`, `Audio`, `Quality`, `TitleBar`, `Picked`,
  `Screens`, `KnownApps`, `AppResolved`; commands `ShowDevices`, `ListAudio`, `ShowAudio`,
  `ListScreens { windows, portal, device }`, `ShowQuality`, `ShowTitleBar`, `MoveShown`, `Volume`
  (answered `VolumeApplied` when a pipeline runs), `Browse`, `DialogClosed`, `ResolveApp`; edits
  `Live` (the live settings whole) and `KnownApps` (`recording.apps`, one list for both panels).
  `facts.live` publishes `window` and `window_audio`. Notes `LiveWindowPicked` and
  `LiveSourceChosen` route as the Record panel's (`UserEvent::RecordWindowPicked` became
  `WindowsPicked`); `LiveChoicesChanged` asks `App` for the pending changes. The Link row
  (`LinkRow`, `link_row`, `picked_link`, their tests) went to `app/src/app/access.rs`, moving with
  T039. `SettingChange::LiveCategory`, `App::stream_rows`, `live_known_apps`, `browse_live_app`,
  `pick_live_*`, `drop_live_window`, `show_source_cards` and `portal_source` went. 1454 passed,
  11 ignored (6 new tests: each new `Event` variant, the window's own list, the volume reaching
  the mix, the apps named by the executor, Quality, the Title bar and the category); clippy clean.

## 2026-12-23: step 10, live, pipelines, taps and the view's sources (T038 3a, 3b-1)

- T038, third commit part 3a (`d3fca56`): the pipelines service, the feeds and the audio taps
  leave `App` (`App::recordings`, `Lives::inputs`, `attach_*`, `detach_*`, `start_tap`,
  `drop_tap` gone); design and accepted differences in the handoff's Decisions. 1460 passed, 11
  ignored; clippy clean. No app run.
- T038 3b design settled (handoff's Decisions); commit 1 (`e409166`): the view reads its sources
  itself (`view::logic::Input`, `view::io::sources`) and tells its screen taps (`Note::ViewTap` →
  `screen_source::Event::View`); `App::view_sources`, `viewed`, `screen_viewed`, `device_viewed`,
  `view_screen`, `device_plays`, `held_device`, `recording_continues` gone. 1462 passed, 11
  ignored; clippy clean. No app run.

## 2026-12-23: step 10, live, the release on the features (T038 3b-2)

- T038 3b, commit 2 (`617d22e`): `device_source::Event::Release` and `screen_source::Event::Release`
  (were `Released`, told by `App` after its own hub calls) let the hold go through their executors
  (`Command::Release`); a portal session still alive goes into the cast service's slot
  (`services::cast`, lent as `Shared::casts`, an `App` field allowed in `feature_boundary.rs`), and
  `source_tabs::Event::Return(panel)` asks its executor to take it back (`Command::TakeBack`,
  answered `HandedBack`). `route::release(consumer)` is the shared list (`View(End)`,
  `DeviceSource(Release)`, `ScreenSource(Release)`, `SourceTabs(Return)`); `RecordingReleasing` and
  `LiveReleasing(All)` route the taps, that list, then the consumer's `Released`, with no `App`.
  `App::recording_releasing`, `live_releasing`, `release_live_sources`, `take_held_screen`,
  `give_back_cast`, `device_source::io::release`, `UserEvent::RecordingReleasing`/`LiveReleasing`
  and the `Lives::lower` resets gone; `App::release_sources(consumer)` hands `route::release` at
  once where a start does not go on. 1463 passed, 11 ignored (1 new router test); clippy clean. No
  app run.

## 2026-12-23: step 10, live, the holds on the features (T038 3b-3, part 1)

- T038 3b, commit 3, part 1 (`b687a72`): the holds on the features. `device_source::Event::Hold`
  (device, mode, range) is the executor's `Command::Hold`, answered `Held { playing }` (the hub's
  mode, format and range, none while it opens); `Change::Plays(Box<Playing>)` carries them, told at
  `Held` when it already plays, else on the session's `Playing`/`Range` (`Event::Session` carries
  `playing`, read by `App::session_event`); `Playing` and its `video()` moved into the logic;
  `device_source::io::hold`, `tap`, `untap` private. `screen_source::Event::Hold` is the executor's
  `Command::Hold` (the hub's acquire, the panel's lent stream, or the token's cast), answered `Held`,
  which tells `Ready` when the hold gives frames already. The cast service is `cast::Handover`:
  `lend`/`borrow` (the tab's stream for Start or Go live, put in by `App::prepare_screen` until the
  choice moves) beside `put`/`take` (handed back). `App`: `hold_device` asks; `prepare_device` and
  `prepare_live_device` answer `Waiting`; `recording_video_ready`, `live_device_plays` (the lower
  output and its log) and `live_video_ready` go on with `Plays`' video; `swapped` shared with
  `swap_sources`; `prepare_screen` lends the tab's stream and asks; a screen's `Ready` still comes
  back to Start and Go live, which find it held and ready. 1466 passed, 11 ignored (3 new: the
  device's and the screen's hold, and a router test of a device that plays at once); clippy clean.
  No app run.

## 2026-12-23: step 10, live, the choice in the consumers (T038 3b-3, part 2)

- T038 3b, commit 3, part 2 (`ff7ec70`): the choice in the consumers. `app/src/panels/source.rs` holds what
  both share: `Found` (the screens, the windows when one is picked, the portal, the source hub's
  sessions with whether the live holds each alone, the consumer's screen session alone and
  missing), read by `source::read` in `features::Bound::handle` for the events a logic's
  `wants_found` names; `Prepared`, `waiting`, `record_device`, `live_device`, `live_device_native`,
  `prepare_screen` (with `asked`, the repicked cast, the lent stream, the empty token as
  `NoToken::ShowTab`/`Nothing`, the live's reopen through `Hold::reapply`) and the guarded
  releases, all telling notes. New notes: `ReleaseSources`, `ReleaseDevice` (View End, then the
  device), `ReleaseScreen { hand_back }` (View End, the screen, then `SourceTabs(Return)` or the new
  `Discard`), `HoldDevice`, `LendCast` (the new `source_tabs::Event::Lend`, which takes and lends the
  tab's stream; `Taken` and `Io::take`'s `pub` gone), `HoldScreen`, `ReopenScreen` (the new
  `screen_source::Event::Reopen` → `Command::Reopen`, answered `Held`), `CastTabAsked` (to `App`'s
  `show_cast_tab`), `SourceChanged` (`View(Changed)`), `LiveSwapped` (to `App`, the view after an
  Apply); `LiveSwap` routes `App` (notes the view) then `live::Event::Swap`. The recording: `Input
  { event, found }`; `StartAsked`, `KeyPressed`, `HeldDevice(Change)`, `HeldScreen(Change)`
  (`Begin` became the method `begin`), `Command::InputRange`. The live: `Input.found`; `GoAsked`,
  `ApplyAsked`, `Swap`, `HeldDevice`, `HeldScreen` (`Go` and `Swapped` now its own), `lower` and
  `from` fields, `Command::InputRange`, `choices_now` (shared with `App::live_choices` for the
  pending changes). `App`: the choice, the prepare paths, the held changes, `Lives::lower`/`from`,
  `release_*`, `take_panel_cast`, `panel_cast_open`, `previews_device`,
  `UserEvent::HeldDevice`/`HeldScreen` gone; `start_recording` and `go_live` hand the events.
  1475 passed, 11 ignored (9 new: 4 recording, 3 live, the screen source's reopen, a router test of
  the new notes; the Discard and Lend cases in the source tabs' test); clippy clean. No app run.

## 2026-12-23: step 10, live, commit 4 (T038 4a-4d)

- T038 3b, commit 4, in four commits. (4a, `f460135`) The view: `view::Event::Toggle(consumer)`
  (the footers' buttons, bound in `features/{recording,live}/ui.rs`), `Swap` and `Swapped`
  (`Note::LiveSwap` routes `View(Swap)` then `Live(Swap)`; `LiveSwapped` routes `View(Swapped)`);
  `Event::Start` gone (Toggle starts); `RecordUi`, `StreamUi::View`, `App::toggle_view`,
  `start_view`, `view_changed`, `Lives::viewed`, `UserEvent::LiveSwap`/`LiveSwapped` gone; Start is
  bound straight to `recording::Event::StartAsked`. (4b, `790d42e`) The device source and the screen
  source tell `Note::SourceWaiting(consumer)` when a consumer's wait begins or ends (routed to
  `Recording`/`Live(SourceWaiting)`); the recording and the live work out "Starting…" (the live: and
  the port's lock) after each of their events and tell `Command::ShowStarting` when it changed;
  `LiveChoicesChanged` and `LiveShown` route `live::Event::ShowPending`, which reads the hub's
  sessions and the portal (`source::read_sessions`, `Live::wants_sessions`) and tells
  `Command::ShowPending` when it changed; Go live and Apply bound straight to the live; `App`'s
  `stream_ui` keeps Access only and queues `ShowPending` after it (the password). `Lives`,
  `show_pending`, `live_choices`, `show_*_starting`, `UserEvent::LiveChoicesChanged` gone;
  `live::choices_now` private. (4c, `f8d4903`) `panels::running::StatsWake` in each logic (asks when
  the run begins, at each line due on a tick, and after a rebuild during a live) and
  `running::stats` in each executor (`Command::Stats(StatsAsk)`, answered `StatsDue`); the tap's
  drops read in `features::Bound::handle` on a tick (`features::tap_dropped`, `Input.tapdrop`).
  `App::print_pipeline_stats`, `app/device_source.rs`, `screen_tap_dropped`, `screen_source_ref`
  and the recording's `Published::status`/`run` gone. (4d, `5afa781`) `source_tabs::Event::CastTab`
  saves `Edit::SourceCategory` and asks `Command::ShowCastTab` (`ui::show_cast_tab`), answered
  `CastTabShown { view, window }` (tells `WindowAsked` when the panel opened, then the view as
  `Viewed`); `App::show_cast_tab` and `UserEvent::CastTab` gone. 1485 passed, 11 ignored (10 new);
  clippy clean. No app run.

## 2026-12-23: step 10, access (T039)

- T039, one commit (`9831fc0`, `refactor: move Access into its own feature`).
  `app/src/features/access/`: the logic (`Access`: what was found, the lookups, the copy that
  waits, the live's UPnP switch, the next gathering as its wake; `link_row`, `picked_link`,
  `public_address_valid` and their tests moved in), the executor (the PC's addresses and the port's
  holder, `router::check` and the STUN thread, answered `CheckFailed`/`LookupFailed` when no thread
  starts, the clipboard, the rows) and the interface (Access's own callbacks and the settings'
  Streaming rows; the live's `category_changed` and `view_changed` tell `access::Event::Shown`).
  `features::Bound::handle` reads whether Access shows, the live's `bound()` and, when the event
  gathers (`Access::wants_net`), the PC's side. `LiveBound`, `LiveRouterStarted`,
  `LiveRouterFound`, `LiveServerClosed` route to Access; `Note::ViewerLimitPicked` to
  `live::Event::ViewerLimit` (`Command::SetViewerLimit`). Gone: `app/src/app/access.rs`,
  `App.access`, `StreamUi`, `StreamingRow` in `App`, `open_streaming_settings`,
  `live_set_viewer_limit`, `live_server_bound`, `live_bound`, `tick_access`, `access_wake`,
  `UserEvent::StreamUi`/`LiveBound`/`LiveRouterStarted`/`LiveRouterFound`/`LiveServerClosed`/
  `RouterChecked`/`Stun`, the Streaming `SettingChange`s, `All::live_ref`; the boundary test's
  list lost `access`. 1495 passed, 11 ignored (10 new); clippy clean. No app run.

## 2026-12-23: steps 9 and 10, Linux check (T040)

- On `4317b80` (CachyOS, KDE Wayland, card in the Linux PC): fmt and clippy (workspace) clean,
  1476 passed, 0 failed, 10 ignored (Windows 1495: the same 19 Windows-only tests), release build
  green. Steps 9 and 10 add no R8 case, so no router test came with this check. Release runs with
  `--stats`, driven over SSH with `ydotool` and screenshots (output in `~/capx/out/t040x`):
  - The card: Go live from the Stream panel (instant, the preview's session joined) and a recording
    by the Record key; a headless viewer pulled the stream. Copy put the link in the clipboard
    (`http://<public IPv4>:8787`, read through Klipper). The viewer limit set to 1 during the live
    was saved and a new viewer was refused (403) while one watched.
  - Apply to another size: 720p picked during the live showed the pending dot on Quality and
    Apply; Apply rebuilt the pipeline at 1280x720 from the card's 1920x1080 and the dot went.
    Apply to another source: the Screen or window tab's Choose, the portal's picker, the screen;
    Apply took the panel's portal session (no second picker) and let the card go for the live (kept
    for the preview and the recording). View in preview showed the live's screen session; an Apply
    to 480p moved the view to the new session (852x480) by itself; Back to preview returned the
    card. The headless viewers end at each Apply (the page gets `restarting` then `live` and
    reconnects, as designed; the script does not reconnect).
  - Stats lines: `[record]` and `[live]` every 5 s, with the source, the encoder and the size each
    Apply gave (`src=device` 1920x1080, then 1280x720, then `src=portal` 1280x720 and 852x480).
  - Access: when shown it checked the router (the real one gives no UPnP answer: `no router`,
    the row's "No UPnP" chip) and the STUN lookup gave the public IPv4. During the live the PC's
    addresses were read again every 30 s exactly (strace: `/proc/net/route`, netlink,
    `/proc/net/if_inet6` at :48, :18, :48), without a lookup. With the fake IGD
    (`~/capx/fakeigd.py`) the row showed its address and a green UPnP chip; Go live mapped the port
    (`AddPortMapping 8787`) and Stop removed it (`DeletePortMapping`).
  - The settings' Streaming rows: Port 8788, UPnP off and a Public address were saved and the Link
    row followed them (`http://teste.example.org:8788`, no chip); set back through the same rows.
    During a live the Port field is locked (padlock).
  - The empty token's tab: the Live key with the live's source on a screen and no token opened the
    Stream panel on Screen or window (`no portal token; showing the Screen or window tab`), no
    picker. "Starting…": the Record key with a refused token opened the picker, and while it was
    open the Record popover's Start was grayed with the tooltip "Iniciando…". A window: picked
    there, the recording reopened it at its own size (1720x720) and saved a plain MP4 (H.264
    1720x720@60, 3 AAC tracks, 8.9 s; the new token saved). The card's recording: H.264
    1920x1080@60, 3 AAC tracks, 347.6 s.
  - No warning or error in the app's log. Settings restored, test files removed.
  - The test PC, not the app: at the start no window got pointer events from `ydotool` (KWin moved
    the cursor, but neither CapturaX nor a fresh `kcalc` got `wl_pointer` events; a reference run
    without the app). Killing `kwin_wayland` (its wrapper restarts it; Plasma 6.8 apps reconnect)
    fixed it.

## 2026-12-23: step 11, the quit as a router step (T040 record, T041)

- T040, no code: the Linux check of steps 9 and 10 passed (handoff history).
- T041: the quit as a router step, one commit; the R8 case 6 router test with the recording's and
  the live's real logic (`core/route.rs`).

## 2026-12-23: step 11, `App` the router (T042)

- T042 in five commits (`be1acc4`, `f8a3d78`, `dca723d`, `f10b884`, `257eb90`): the inputs straight
  to their features; the power and the screenshot read the facts; what follows the preview, the
  recording and the live routed in `core/route.rs`; the panels' view, the app watcher, the sheets'
  Escape and the notices' buttons in their features; the test video in the view, `ui.rs`'s
  feature helpers in their features, the final field list. Decisions: handoff.

## 2026-12-23: step 12, coverage pass (T043)

- T043, the coverage pass. Every variant of the 23 `Event` enums in the features' logic (21
  features; `preview` and `preview_audio` also have their machine's) is sent in a test, outside a
  comment; the ones written once were read one by one: each is a real send or a helper that
  sends. The seven R8 cases each have a router test in `core/route.rs` (1 `a_device_session_event_
  reaches_the_recording_then_the_live_then_the_preview_then_the_retry`, 2 `a_new_device_reaches_the_
  hub_before_the_preview_opens_it`, 3 `the_preview_joining_a_session_…`, 4 `a_screen_s_first_frame_
  …` and `a_screen_that_plays_…`, 5 `an_audio_pick_is_saved_…`, 6 `a_quit_reaches_…`, 7 `a_tick_
  reaches_the_due_features_…`). Gaps filled: four `Note`s routed but never in a router test
  (`LiveStarting`, `LiveEnded`, `LiveEncoderFailed`, `PreviewOutput`: two new tests), and the
  live's handling of `router::Event::Closed` (in the router's own tests, never sent to the live).
  The boundary check was tightened: it pooled a feature's tests, so `preview`'s and
  `preview_audio`'s two enums could hide each other's untested variant (shared names: `Monitor`,
  `Session`, `TryAgain`, `VideoChosen`…), and a comment counted; now each enum is checked against
  its own file's tests (`logic.rs`'s with `logic/tests.rs`), comments out (contract updated). The
  sources' `Change` variants are all produced in their tests. Not a check: every `Note` in a router
  test (today all 74 are; left as is, outside the contract).

## 2026-12-23: step 12, scratch check (T044)

- T044, the scratch check (SC-006, quickstart §2). Each scratch change made
  `cargo test -p capturax --test feature_boundary` fail naming file and line, then was edited back
  (files copied aside and restored; the boundary test passes again, 5 of 5):
  - `let _ = std::time::Instant::now();` in `appearance/logic.rs` → `feature_logic_does_no_input_
    or_output`: "app/src/features/appearance/logic.rs:91: `Instant::now` in a feature's logic…".
  - `use slint::ComponentHandle;` there → the same test: "app/src/features/appearance/logic.rs:13:
    `slint` in a feature's logic…".
  - A `TryAgain2` variant in `preview/logic/machine.rs`'s `Event` (its two `match`es extended so
    it compiles), written only in `preview/logic/tests.rs` as the outer `Event::TryAgain2` →
    `every_event_variant_is_tested`: "app/src/features/preview/logic/machine.rs:62:
    `Event::TryAgain2` is never written in its file's tests". The T043 tightening holds: a name in
    the outer file's tests does not cover the machine's variant.

## Decisions T010-T041 (moved out of the handoff on 2026-12-23)

The per-task decisions and accepted differences (FR-001) of steps 3 to 11 up to T041, kept for
the regression pass (T046-T053), which judges a difference against them.

- The agent (T041): `Note::QuitAsked` (the window closed with no tray) and the tray's **Quit**
  queue `Msg::Quit`; `Bound::spread` turns it into `route::quits()` (recording, then live: the
  only features whose `Event` has a `Quit`). The loop exits when `All::quit_ready` (the recording's
  and the live's `quit_ready`, false until their machine said `Quit`) holds, checked after the
  drain as before; their `QUIT_LIMIT`s were already in their `next_wake`. `App::quit`,
  `UserEvent::Quit` and the `quit` field of both `Published` are gone (`quit_ready` says it).
  Accepted difference (FR-001 behavior kept): the two quits reach their features as queued
  messages in the same drain (before: at once, nested in `App`'s handler).
- The agent (T039): the PC's side (addresses, the port's holder) is read in `features::Bound::handle`
  only for the events that gather (`Access::wants_net`, with the port the event's own edit gives),
  as the preview's camera access is; whether Access shows and the live's `bound()` are read for
  every Access event. The logic folds its own edits into a copy of the settings for the rest of the
  event (a port, an address, IPv4 when IPv6 goes). It names `core::net::Ipv4Addr` (the boundary
  test denies `std::net`; `core` has no input or output). The settings' Streaming rows are Access's
  (their changes were only Access's and the live's, which reads them at Go live); Presentation stays
  in `App`. The viewer limit reaches the server through the live (`Note::ViewerLimitPicked`), whose
  executor holds it.
- The agent (T039), accepted differences (FR-001 behavior kept): Access's events reach it as queued
  messages (same drain); the pending changes follow the password only (before: every Access
  event; the others change nothing pending, and `ShowPending` shows only a change); the 30 s
  gathering runs among the features' ticks, after the live's (before: after `App`'s tick); a
  router check or a lookup with no thread answers as a queued event after the row shown (before:
  inside the gathering; the row then shows the lookup's failure on `LookupFailed`); the viewer limit
  reaches the server after its save, through the live, in the same drain (before: at once).
- The agent (T038, 3b, commit 4): four parts, each its own commit (4a the view, 4b "Starting…" and
  the pending changes, 4c the stats lines, 4d the empty token's tab). "Starting…" is worked out by
  its consumer after each of its events from its machine and the source's wait in the facts; the
  sources tell `SourceWaiting` when a wait begins or ends, so no loop-turn poll is left. The pending
  changes are the live's own, on the notes that already followed a choice and the footer
  (`LiveChoicesChanged`, `LiveShown`, routed back to the live so the saved choice is read), reading
  only the hub's sessions and the portal (no screen or window list each second). The stats line's
  clock stays in `Running` (the pipelines service); the logic keeps only its wake (`StatsWake`),
  and the tap's drops are read in `features::Bound::handle` on a tick, as the live's chunks are.
- The agent (T038, 3b, commit 4), accepted differences (FR-001 behavior kept): **View in preview**,
  Start, Go live and Apply reach their features as queued messages from the callback, not through
  `App` (same drain); "Starting…" and the port's lock follow within the drain that changed them
  (before: the next loop turn); the pending changes no longer follow Go live and Apply themselves
  (nothing pending changes there: idle shows none, and an Apply's new choices show at the footer
  that follows) and follow Access's password as a queued message; the stats line's clock after an
  Apply starts at the build (before: the next loop turn), and a line is printed on the live's or the
  recording's tick (before: on the loop turn at or after its time); the empty token's tab saves its
  Source category before the panel shows (before: after), and the window is asked to show after the
  tab's view is read (before: before).
- The agent (T038, 3b, commit 3): in two parts, each its own commit: part 1 the holds on the
  features, part 2 the choice in the consumers (both done). A device's `Plays` carries the
  hub's `Playing` (its mode too: the live's lower output comes from the mode's even size and whole
  rate, `live::lower_output`, not from the video). The tab's stream reaches the screen source's
  executor through the cast service (`Handover::lend`), not a note payload (an `OpenCast` owns the
  portal's descriptor). In part 1 a screen's `Ready` still brings Start and Go live back to the
  choice, which finds the hold ready; part 2 decides with the consumers' events.
- The agent (T038, 3b, commit 3, part 2): what the choice reads of the system and the hubs is one
  value, `panels::source::Found`, read in `features::Bound::handle` only for the events that
  choose (Start, the Record key, Go live, Apply, the swap, a screen's `Ready`, the live's device
  `Plays`), so the logic stays pure and nothing is listed on other events. A screen's `Ready` runs
  the choice again, as on `main` (the Record panel is free while its source opens, so a new pick
  then is chosen). The live's `choices_now` is one function for the live's `Source` and Apply and
  for `App`'s pending changes until commit 4. The empty token's tab stays `App`'s
  (`Note::CastTabAsked`), as the panels' view (`source_view_changed`) is still there; **View in
  preview** across an Apply stays `App`'s (`LiveSwap` notes it, `LiveSwapped` shows it) until
  commit 4 moves `Lives::viewed`.
- The agent (T038, 3b, commit 3, part 2), accepted differences (FR-001 behavior kept): a release,
  a hold, a lent stream and a reopen of the choice run as queued notes after the consumer's event,
  same drain and same order (before: at once, inside the choice); a refusal's notice (no device, no
  source) is queued after the release it follows, as before; **View in preview** follows an Apply's
  new source after the live handled `Swapped` (before: just before it); the empty token's tab shows
  from a queued note; the view follows a held source's change as a note after the consumer's
  machine event (before: inside it, after); a recorded or streamed device's range reaches the
  pipeline from the consumer's executor (same log line).
- The agent (T038, 3b, commit 3, part 1), accepted differences (FR-001 behavior kept): Start, Go
  live and an Apply go on with the video `Plays` brings, without choosing and holding the device
  again (before: they ran again, found the same device held and playing, and told `Held` again,
  whose second `DeviceHeld` changed nothing for the preview); a source that already gives frames
  answers in the same drain after the hold's queued notes (the preview's lock), not inside the
  call; a device that opened gets its native height and rate at its `Plays` (before: at that second
  `Held`).
- The agent (T038, 3b design, 2026-12-23): the choice and the holds move into the features, as
  queued messages in the same drain (plan decision 3: the hubs are services called by executors,
  their answers come back as events), not a synchronous call: T042 leaves no `App` method to call.
  What a logic needs from a hub or another executor is read in `features::Bound::handle` as the
  event is handled (as the screen source's `intake`), never kept as a copy. 3b is four commits:
  (1) the view reads its sources itself (`view::logic::Input`, built in `Bound::handle` from the
  facts, the hubs and the screen source's portal; the screen name resolved there), and the view's
  tap on a held screen is the view's note `ViewTap` to the screen source; `App::view_sources`,
  `viewed`, `screen_viewed`, `device_viewed`, `view_screen`, `device_plays` go (the power reads the
  view's `device_plays` fact); (2) the release on a note (`ReleaseSources`): the view's end, the
  device source, the screen source (a live portal cast handed back to the panel through the cast
  service), then the consumer's `Released`; (3) the hold on a note: the consumer's logic chooses
  (its executor reads the screens, the windows, the portal and the hub's session for the device) and
  tells `HoldDevice`/`HoldScreen`; the source features hold through their executors and tell
  `Plays`/`Ready` at once when the source already gives frames; Start, Go live, Apply and
  `LiveSwap` become the consumers' events; `HeldDeviceChanged`/`HeldScreenChanged` go straight to
  them; (4) the pending changes, "Starting…" and the port's lock, **View in preview**'s buttons and
  the `[record]`/`[live]` lines into the features.
- The agent (T038, 3b, commit 2): no `Note::ReleaseSources`: no feature tells it, so the shared
  list is a function, `route::release(consumer)`, used by the two routes and by
  `App::release_sources` (handed at once with `handle_now`, as the prepare paths need the old
  hold gone before the new one). The cast handed back passes through a service slot keyed by panel
  (`services::cast::Returned`), not a note payload (an `OpenCast` owns the portal's descriptor);
  the repicked portal in `prepare_screen` releases through the feature and closes what the slot
  got. `Lives::lower` is no longer reset at a release: it is set at every Ready before
  `App::prepared` reads it, so the reset was never read.
- The agent (T038, 3b, commit 2), accepted differences (FR-001 behavior kept): **View in preview**
  is asked to end once per release, before the device (before: before each kind held; it does
  nothing when not viewing, and a viewed source is always held); a portal session handed back
  reaches the tab's logic as the executor's queued answer, after the consumer's `Released` (before:
  at once, inside the release); the screen source logs "released" from its logic, after the hub
  call (before: before it).
- The agent (T038, 3b, commit 1), accepted differences (FR-001 behavior kept): the view's tap on a
  held screen is made or dropped as a queued note just after the view's own commands (before: just
  before End, just after Start and Changed); a frame of the old session meanwhile is dropped by
  the inbox (it takes only the session set); the power reads whether the viewed device plays from
  the view's fact, set at each view event (before: from the hubs at each 1 s tick; a held device's
  missing and back reach the view as `Changed`).
- The agent (T038, third commit): in two parts, each its own commit: 3a the pipelines and the
  feeds (done), 3b the holds and the rest (next step). 3a's design: the `Running` of the recording
  and of the live moved from their executors into the service `services/pipelines.rs` (lent as
  `Shared::pipelines`; only the feature's own executor puts it in or takes it out), so the
  pipeline's gstreamer handles never pass through a logic or a note. The recording's
  `OpenSources` and the live's tell `Note::PipelineBuilt { consumer, audio }` (`audio`: the
  sources in effect as `inputs::logic::Tapped`, by their number in the plan; the live's from the
  choices it built with, so the taps match its tracks), routed to `DeviceSource(Feed)`,
  `ScreenSource(Feed)`, `Inputs(Feed)` in today's order (device, screen, audio). Each feeder's
  logic asks its executor (`Tap`, `Feed { framed }`, `Tap { audio }`), which reads the pipeline from
  the service; the inputs' executor keeps each consumer's taps and hands each tap's ratio to
  `Running` (`add_ratio`), so the stats printer reads `Running::ratios`. `RecordingReleasing` is
  routed to `Inputs(Unfeed)` then `App`; `LiveReleasing(Feeding)` to the three `Unfeed`s then
  `Live(Released)` with no `App`; `LiveReleasing(All)` to `Inputs(Unfeed)` then `App`. The screen
  source tells the live's pages a minimized window as `Note::LiveMinimized` (`live::Event::
  Minimized` → `Command::SetMinimized`).
- The agent (T038, 3a), accepted differences (FR-001 behavior kept): a pipeline's feeds run as
  queued messages just after the build, same drain (before: inside `App`'s handling of the note);
  an input tap's `TapAdded` and `TapRemoved` reach the inputs' logic after all the consumer's taps
  started or went (before: each at once), so a capture stream's open or close is asked later in the
  same drain; the live's pages hear a minimized window as a queued note; the live's taps follow the
  choices it built with rather than the settings read again at the note (equal within the drain).
- The agent (T038): three commits, not two: (1) the machine, the server, the pipeline and the
  router keeper (done); (2) the Stream panel's rows and choices and the window picked with its
  Audio list (done); (3) the source glue and the taps leave `App` for both the recording and the
  live (`App::recording_source`/`live_source`, `attach_*`, `release_*`, `Lives::lower` and the
  taps, "Starting…" and the port's lock, and `App::print_pipeline_stats`, which becomes each
  feature's own line by its wake), with Go live, Apply, **View in preview** (`StreamUi`, as
  `RecordUi`), `from`, `viewed` and the pending changes (`live_choices` needs the held sources'
  native size and the hub), since the glue is shared and moving it for the live alone would
  split it.
- The agent (T038, second commit): the Quality source needs the capture hub (the session open for
  the live's device and whether the live alone holds it): the logic names the device in
  `ListScreens { device }` and the executor answers `Listed.device` (`Opened`), as the screens.
  The panel's choices are saved whole (`Edit::Live`), the known apps apart (`Edit::KnownApps`);
  every Stream panel choice tells `LiveChoicesChanged`, so `App` shows the pending changes.
- The agent (T038, second commit), accepted differences (FR-001 behavior kept): Quality is read
  and shown only while the Stream panel shows it (before: whenever the Devices rows were shown,
  also hidden; `App::apps_view_changed` shows it when the panel opens, as the Record panel's);
  the pending changes follow a choice as a queued note (same drain) and no longer follow the
  Devices rows being shown again (a change by itself shows within the second, by `LiveShown`);
  a pick, the Title bar and a typed app reach the live as events and the cards as queued notes;
  the Audio list and Quality show once the executor answered (same drain).
- The agent (T038): the sleep check keeps `platform::uptime` (read in `features::Bound::handle`
  as each live event is handled, with the server's chunks, `live::logic::Input`), not
  `Ctx::wall`: the wall clock jumps when the time is set, and `uptime` is what `main` measures
  (FR-001). `Ctx::wall` stays for the window's `WAKE_GAP` when it moves.
- The agent (T038), as T036: `App` prepares Go live's source and hands `Event::Go { from, source }`
  at once (`handle_now`) with the choices it was prepared with (`live::Source`: the video, the lower
  output, the settings in effect and the held cast's pick); an Apply's source is asked as
  `Note::LiveSwap` and answered by `Event::Swapped`. The pipeline just built is told as
  `Note::LiveBuilt`; `DropPipeline` and `Release` wait for `App`'s `Event::Released` after
  `Note::LiveReleasing(Feeding | All)`, with every step after them, so the taps push nothing into
  a pipeline dropped (FR-001 order kept). Back to idle with nothing built, the logic asks `App`
  to let the sources go (the old end of `live_event`). The server's, the pipeline's and the router's
  answers are queued events (`Bound`, `BuildFailed`, `RouterStarted`, `ServerStopped`); the logic
  counts the parts stopping from what it asked, and a build's own refusals (no source, no
  encoder) are handled after the steps, as `live_event` did.
- The agent (T038), accepted differences (FR-001 behavior kept): Access hears the bind, the router
  start and the server's close as queued notes, later in the same drain (before: inside the
  command); the footer's second and the sleep check follow the live's own clock (every second while
  it starts, runs or ends; before: `App`'s 1 s grid, also when idle, where nothing happened);
  "Starting…" and the port's lock are read every loop turn, as the recording's "Starting…"
  (before: with each footer shown); the tray, the taskbar, **View in preview** and the pending
  changes follow the footer as the queued note `LiveShown`; the tray's Live when idle and the
  Linux cast tab show the window from the drain (`ShowWindow`), not in `about_to_wait`; a failed
  encoder reaches the Record panel's Codec as a note before the machine's refusal; the openings'
  list is written to disk on the queued `OpeningsSaved`; the router cleanup at start is handed to
  the live at once (`handle_now`) from `App::clean_router`.
- The agent (T037): R2's "one event loop" is the router's drain: the recording's own loop went
  with T036; the live's (`App::live_event`, with its sleep check) went with T038's first commit.
  The printer reads the taps, so it stays an `App` method until the taps leave `App` (T038's
  third commit); then it becomes the features' wake (each feature's executor prints its own
  line through `Running`). The line's kind is chosen by the sample's `server` (None: `[record]`).
- The agent (T036, second commit): the logic keeps the panel's rows, the window picked and its
  Audio list (published in `facts.recording` for Start's source); what needs the system is asked of
  the executor and answered, as `Measure`: `ListAudio` → `KnownApps`, `ListScreens` → `Screens`
  (None while Quality does not show, so nothing is read), `ResolveApp` → `AppResolved`. A panel
  event applies its edits to a copy of the settings, so what it shows next reads them
  (`panel::save`); `Edit::Recording` saves the changed recording settings whole.
- The agent (T036, second commit): the apps service keeps an icon while either panel's last
  known list has its app; an icon change shows both panels' rows again (`Apps::take_stale`), the
  Stream panel's at its next show. `App` keeps until the live moves: Start, **View in preview**,
  "Starting…" (it reads `App`'s source glue), the watcher with the remembered apps, Escape over a
  sheet and the sheet closed with the panel, the Record Title bar forwarded from the source tabs'
  glue, and a pick's window app name (`Event::Picked { name }`, from the watcher).
- The agent (T036, second commit), accepted differences (FR-001 behavior kept): the Audio list and
  Quality show once the executor answered, later in the same drain (before: at once); a moved row
  moves in the shown list when its event is handled, not in the callback (FR-009, both panels); the
  Record panel's own changes no longer show the Stream panel's rows again (it is hidden then, and
  shows them when it opens); the sheet a picked executable goes to is read when its name comes back,
  and a typed app is added then (same drain); Codec shows a new table from the recording's own
  event, not from a note.
- The agent (T036): T036 is two commits: first the machine, the recorder, the copies, the encoder
  table and probe, Start's measures and plan, the footer and the bubble; then the Record panel (the
  Devices rows, the Audio list and its apps, Quality, the window picked with its Audio list, the
  Title bar switch, `on_source_moved` as an event for both panels, FR-009), which empties
  `App::recordings` and the `record_*` fields.
- The agent (T036): until the live moves, `App` keeps the source glue it shares with the live (the
  device and screen holds, the audio taps). Start: `App` prepares the source and hands
  `Event::Begin { source, settings }` (the settings in effect, the window's Audio list) at once;
  the logic asks `Command::Measure`, the executor answers `Event::Measured` (folder made, free space,
  local time, the names taken, found by `file_name`'s own loop so the check is the same
  `Path::exists`), the logic plans. The recorder built is told as `Note::RecordingBuilt`; `App`
  attaches through `All::recording_ref`. A step that needs the sources let go first (end of stream,
  discard, release, refusal, the exit) asks `Note::RecordingReleasing` and waits, with every step
  after it, for `App`'s `Event::Released` (`Recording::steps`), so the machine's order holds.
- The agent (T036): the `[record]` line stays in `App` (`Io::running`) until T037 shares the stats
  printer with the live. The live reads its encoder from `facts.recording.live_encoder` and tells a
  failed one as `Event::EncoderFailed`.
- The agent (T036), accepted differences (FR-001 behavior kept): the footer's second follows the
  recording's own clock from `Started` (before: `App`'s 1 s grid); the start's and the quit's limits
  tick by the recording's wake, after the other features' ticks (before: in `about_to_wait`); the
  steps after a release (the end of stream, the drop, the file removed, the refusal notice) run
  later in the same drain, once `App` answered, in the same order; what follows a recording outside
  the panel (the view, the preview's state, the Devices tab, the tray) comes as a queued note after
  the footer shows (before: inside `show_recording`); the Codec shows a failed encoder's loss from a
  queued note; the tray's Record when idle and the Linux cast tab show the window from the drain
  (`ShowWindow`), not in `about_to_wait`; the sounds and notices are notes (queued, same drain).
- The agent (T032): the logic keeps no serial or session number. The executor routes a portal
  session's events by serial (`App::cast_news` asks `Io::cast`, which answers the tab's
  `Event::Cast` with `asked` for the picker's answer, else hands the event back for the screen
  source) and drops the events of a card image session already closed (`Io::current`, in
  `features::Bound::handle`). The card image's session events and first frame go straight to the
  feature (`Event::Shot`, `Event::ShotFrame`): `App`'s check between the tabs and the screen
  source on `UserEvent::Screen` is gone.
- The agent (T032): until the recording and the live move, `App` keeps the Record panel's lock
  (it hands a pick, Choose or a card click to the logic only when the panel is free), the Title
  bar switches, what a pick makes the source (the window picked in this run, its Audio list) and
  the panels shown on their cast tab; it tells `Event::WindowsPicked` each time a picked window
  changes, and `Event::Show` where it showed the cards before. Start and Go live take the
  panel's stream through the executor (`Io::take`, then `Event::Taken`); an end hands it back
  (`Io::hand_back`, then `Event::HandedBack`, the logic keeping or closing it at once).
- The agent (T032), accepted differences (FR-001 behavior kept): a pick reaches `App` as a queued
  note (same drain), so a card the picker just chose first shows with the choice before it and
  shows chosen when `App` saves it; the card image's session opens before `App` saves the
  portal source (before: after); a cast pick shows every card again, not only the cast card; the
  restore's Devices tab follows a queued note; the shown tab's list is read again by the
  features' wake, before `App`'s tick (before: every loop after it); the quit closes the
  panels' portal sessions through the drain, at the same place in the sequence.
- The agent (T031): the screen hub keeps the sessions' state, so its bookkeeping of an event
  (`playing`, `lost`, `first_frame`, the tick's window checks and missing screens) runs in the
  executor as the event arrives (`Io::intake`, called in `features::Bound::handle`, as the inputs
  read the audio service), and the logic gets it as `Report`: the hub's changes, whether the hub
  took a loss, per consumer whether the window is minimized, held alone and framed, and the hub's
  next check, which the logic keeps for its wake (no other event changes it).
- The agent (T031): `App` still chooses the source (the choice, the panel's cast, the token, the
  live's Apply) and needs Start's and Go live's answer at once, so it holds through the executor
  (`begin`, `acquire`, `take_cast`, `start_cast`, `open`) and tells `Event::Held` with the hold at
  once (`handle_now`), as T030; a release tells `Released`. The pure parts are `Hold` methods
  (`acquired`, `stream_from`, `reapply`), tested. The portal's events: `App` keeps the panel's
  check, the executor keeps the stream (`Io::cast`) and the logic gets `CastNews`.
- The agent (T031), accepted differences (FR-001 behavior kept): what changes for a held screen
  reaches the recording and the live as a queued note, not inside the event (same drain; a ready
  source starts them in the same drain, R8 case 4, its router test in T033); a refusal (did not
  play in time, lost before frames, the portal failed) is told once and the hold waits as
  `Failed` until the consumer lets it go, where on `main` the release came inside the event; the
  hub's checks and the waits tick with the features by their wake, after the device source, before
  `App`'s 1 s tick (before: after it, in `about_to_wait`); a screen that goes away while idle logs
  "missing" before `App` lets it go.
- The agent (T030): `App` still chooses the device (record_device, live_device, the live's reopen
  in another mode) and needs Start's and Go live's answer at once, so it holds the device through
  the executor's `hold` and tells the logic at once (`handle_now(Held)`, with the native mode when
  it plays), as T027 does for the taps; a release tells `Released`. `App::session_event` reads the
  hub (the device, whether it plays, the preview's own session number) and whether the recording
  records, and hands one `device_source::Event::Session`; the logic tells the recording's change,
  the live's, the preview's session event, then the No signal retry, in that order (R8 case 1).
- The agent (T030), accepted differences (FR-001 behavior kept): a device that plays, fails,
  changes range, goes missing or comes back reaches the recording and the live as a queued note,
  not inside the session event (same drain, same order between them); the preview's session event
  is queued after them instead of handled at once, also when the preview joins a running session
  (R8 case 3: same end state); the waits tick with the features by their wake, the recording's
  then the live's, before `App`'s recording and live ticks (before: the recording's every loop
  after `App::tick`, the live's in `tick_live`). As on `main`, a wait that ran out keeps failing on
  each tick until the consumer releases the device, and only the live forgets `missing` when it
  prepares again (`// #10c:`).
- The agent (T028): the event sounds read the output a sound plays on (`sound_output`) and the
  format the preview's output opened in (`output`) from the preview audio's fact as each event is
  handled; how the output is (Closed, Opening, Open) comes as the note `PreviewOutput`, since a
  change must act at once (an Open plays a waiting sound, an Opening closes the own session) and a
  fact read later could skip a state. The preview audio tells `Opening` before its `Open` (first
  of its notes), so the sounds' close is among the sessions closing when the held decision runs,
  as T027 does for the inputs; `Closed` after its `Close`, as the executor did.
- The agent (T028): the executor decodes the sounds (`Io::new(audio)`, nothing without sound) and
  hands each one's length to the logic (`Sounds::new`); it answers each play with `Played(length)`
  (None: it did not begin), which the queue reads. `App::play_sound` stays for the recording and
  the live until they move (steps 9, 10): it hands `sounds::Event::Play` over at once
  (`handle_now`), as the sound played at once before.
- The agent (T028), accepted differences (FR-001 behavior kept): the sounds hear the preview's
  output just after the preview audio acts on it, not inside its executor (same drain); the queue
  hears that a viewer sound began from the executor's answer, later in the same drain; the
  sounds' timers tick with the features by their wake, before `App`'s recording and live ticks;
  the quit asks their session to close in their own step, after the inputs' captures and before
  the preview session (before: after it), and the preview audio's quit still waits for them all;
  a reopen of the output tells `Opening` even with no session open or queued (the executor
  ignored it then; the controller asks a reopen only with a session).
- The agent (T027), how the order of today is kept (FR-001): `Sound` gave up an input its
  capture stream held exclusive before the executor decided whether a new preview session waits.
  Now the preview audio's `Command::Open` always queues the session (the executor answers
  `Queued`, its `told` reset so the answer always comes) and the logic tries it
  (`OpenQueued`) on that answer only: the notes to the inputs, told before the `Open`, are queued
  ahead of the answer, so the capture's close is among the sessions closing when the held
  decision runs. The logic forgets its own `queued` wake when it asks an `Open`, so no other event
  tries the session before the answer. Same drain, no time added.
- The agent (T027): whether the preview's closing session still holds its input (today: the
  executor knew it was open, not only queued) is read from the audio service as the inputs'
  `PreviewClosing` is handled (`Audio::is_closing`, in `features::Bound::handle`); the preview
  audio's logic tells the number of the session it last asked to open (`asked`).
- The agent (T027): until the recording and the live move (steps 9, 10), `App::start_tap` and
  `App::drop_tap` start and let go of their taps through the inputs' executor
  (`All::inputs_io`) and tell the logic at once (`handle_now`: `TapAdded`, `TapRemoved`), since
  the recorder needs the tap's number at once; `All::tap_ratio` gives the `[record]` and `[live]`
  ratios. Tap numbers come from the executor (`Io::last_tap`), no longer from the hub.
- The agent (T027), accepted differences (FR-001 behavior kept): the inputs hear the monitor and
  a reopened input just after the preview audio acts on them, not just before (same drain; the
  session's reopen and the capture's close are both asked of their own threads); their retries
  and release waits tick with the features by their wake, after the preview audio, not on every
  loop in `App`; the quit asks the inputs' captures to close in their own step, just before the
  preview audio's quit, which still waits for them all.
- The agent (T026): the executor answers `Event::Queued(wake)` when the queued-session wake
  changes and `Event::Opened` when a session opens (starts the `--stats` `[audio]` clock).
  Microphone access and the device's audio link are read in `features::Bound::handle` per event
  (`Input`), the link only when `PreviewAudio::wants_link` says so. `--no-audio` and the test
  video: only Volume and Wheel act.
- The agent (T026), accepted differences (FR-001 behavior kept): microphone access is read per
  preview audio event, not only at decision points; its check runs every 3 s by its own wake, not
  on the 1 s App tick; the queued open follows the wake and `Released`, not a poll every loop;
  `show_stream_audio` runs only when the published fact changes; the preview audio ticks with the
  features, before App's tick.
- The agent (T018): `App::update_power` still reads `on_screen` from the window live; the window
  publishes no shown/focused fact yet (no reader). When the power reads facts (steps 6, 9, 10),
  the window must report shown on every change, or a minimize with no window event (X11) is seen
  late, where today the 1 s tick reads it.
- The agent (T022): until the recording, the live and the screen source move (steps 8-10), `App`
  hands the view their sources as a payload with each event (`view::logic::Sources`, as the
  screenshot's T017 payloads) and makes the screens' view taps around the view's events; the
  view decides everything else. They become facts and executor commands when those move.
- The agent (T021): the window's draw reads the backdrop from the settings, not from a fact (the
  T018 plan): the settings are its only source and are saved before the next event, so there is
  no copy, and no wrong first frame while the facts are still empty before the first `handle`.
- The agent (T018): what the system reports (fullscreen, sizes, the monitor) comes as payloads
  or executor answers, never as a copy kept in the logic: the compositor may change fullscreen
  itself. The title bar's fullscreen toggle reads it first (`Command::ReadFullscreen`).
- The agent (T010): executors get `features::Shared` (the `Ui`, the window, the video inbox, the
  proxy, `--stats`), lent by `App` for each message through `features::All::bind`.
- The agent (T010-T017): until a reader's feature moves, cross-feature inputs come as event
  payloads or as `Msg::Legacy` in the routing table. `power::Event::Seen` is built by
  `App::update_power`; `tray::Event::Activity` by `App::show_activity`; `screenshot::Event::Take
  { shows_image }` and `TakeOutput { runs, pipeline }` by `App::request_screenshot` and
  `request_output_screenshot`. They become facts when those features move (steps 6, 9, 10).
- The agent (T017): a shared key runs the screenshots before Record or Live (recording FR-036).
  With App building the screenshot's payload, a queued request would land behind Record's stop,
  so App hands it over at once (`App::handle_now`, the drain's own handling) and asks a running
  recording or live pipeline for its frame itself before the logic decides; the logic pairs each
  output frame with its oldest request and drops one whose request was refused (busy). Both go
  when the preview, recording and live move.
- The agent (T017): the event sound is a note, so it plays in the same drain just after the frame
  is handed to the worker (before: just before); the dock button stays bound in `App` until the
  preview moves (it needs `shows_image`).
- The agent (T014): `SettingChange` keeps the rows of features not moved yet (backdrop, bubbles,
  presentation, volume, ambient, categories, streaming); each leaves with its feature.

## 2026-12-24: step 12, SC-005 audit (T045)

- T045, the SC-005 audit. Zero left of each kind after one commit:
  - R2 duplicates, each searched by name: `START_WAIT` once (device source), `START_LIMIT` once
    (the live re-exports the recording's), `QUIT_LIMIT` two values on purpose (decision), one
    `typed_mbps`, `chosen_device`, `QualitySource`/`QualityRows` (`panels/`), one `Running` and
    its `print_stats` (`panels/running.rs`; `render::print_stats` is the stats writer it calls),
    no `*_screen_gone`/`*_audio_ui`/`show_*_quality` pairs, `platform::keep_displays_on` gone
    (`DisplayHold` only, in the power), the glow values checked by `app/tests/glow_values.rs`.
    Found and fixed: `who()` twice in `source_tabs` (logic and executor; the executor now uses the
    logic's). Kept, not duplicates: `record_device`/`live_device` and the live's `live_alone`
    (the recording joins the preview's session, the live picks a mode); five one-line callback
    bindings on both the `Record` and `Stream` globals (two Slint types, each to its own
    feature's event; the shared ones are bound once in `panels/ui.rs`).
  - Lint exceptions: 35 `allow`/`expect` attributes in `app/` and `crates/`, every one with a
    `reason` (the library crates warn on one without, `allow_attributes_without_reason`). None
    stale: every `allow(dead_code)` and the `allow(clippy::too_many_arguments)` turned into
    `expect` in a scratch copy, `cargo clippy --workspace -- -D warnings` (the app's code, no
    tests) passed on Windows and on Linux (branch sent by bundle, the scratch patch applied and
    taken back there), so each still suppresses a warning on the system it names; the `expect`s
    check themselves. The `\x27` escapes in `core/router.rs`'s reasons were folded back into
    T042's commit as plain apostrophes.
  - Slint values (Perl scripts in the session's scratch folder, not committed): 1742
    declarations; every global member read as `Global.member` or through Rust's `get_`/`invoke_`,
    every callback invoked and handled, every component property read inside its component or
    through a named instance, every struct field and enum value read. Found and removed:
    `Toggle.has-focus` (an `out` property nothing read, since the app shell). Kept:
    `Palette.ground-black`, read only by `app/tests/contrast.rs` as the ground the state message
    tones are checked on (the renderer paints the black itself), like the glow values' test.
  - Windows: fmt, clippy (`--all-targets -D warnings`), 1512 passed, 11 ignored.
- T044 (scratch check): [handoff-history.md](handoff-history.md), "step 12, scratch check".


## 2026-12-24: T046, T047 (moved out of the handoff)

- T045 (SC-005 audit): [handoff-history.md](handoff-history.md), "step 12, SC-005 audit".
- T046: `main` at `8a2fa9d` (worktree `~/Projetos/CapturaX-main`) and the branch at `b21ab80`
  built on the Linux PC with one target folder; the binaries in `~/capx/sbs/main/` and
  `~/capx/sbs/branch/`, each run with its own `capturax.toml` written from `~/capx/sbs/base.toml`.
  Kept for T048 and T049. [measurements.md](measurements.md).
- T047, §3.2 on Linux, four 10-minute runs (main, branch, main, branch): pass. Frames, gaps,
  chunks, drops and the viewer's stream the same in all four; one figure 0.1 ms past the bound
  (b1's p95 of the per-second `ready_ms` max) taken as noise; the live's repeated frames (the
  portal giving no new screen frame) come in bursts at random moments in both builds. Table:
  [measurements.md](measurements.md). Scripts `~/capx/sbs/t047.sh` (`DUR`, arguments
  `label:main|branch`) and `t047-an.sh`; the live of the portal starts with the saved token
  (`~/capx/sbs/token`, carried from run to run), no picker.


## 2026-12-24: T048, Linux regression pass, agent part (moved out of the handoff)

The notes kept while it ran (method, helpers, coordinates, pitfalls); the results are in
[measurements.md](measurements.md), "Regression pass". The Direct link and Hardening steps added the
scripts `llib.sh`, `l1.sh`-`l6.sh`, `h1.sh`-`h3.sh` (Stream panel at 580,270: tabs x 654, y 356 + 48
per row; Start 1294,752, Aplicar 1161,753; Acesso: Copy 1296,413, limit 1196,482 (its rows y 538 +
38 each), password 1196,540; Áudio: System switch 1294,386; Qualidade: Resolution 1196,418 (720p
1196,512, native 1196,474); Configurações › Transmissão 662,596, Porta 1268,354). After Stop the
panel stays open: Esc before the next dock click. KDE lists an inhibition only after about 5 s;
read `RequestedInhibitions` (busctl) or `org.freedesktop.PowerManagement.Inhibit.HasInhibit`, not
`/ScreenSaver`. `mpv` in a script reads its stdin: run scripts with `< /dev/null`. A KDE action with
no key is invoked with `kglobalaccel` `invokeShortcut`.

- Done, every step the same as `main` or as expected: **App shell**, **Device preview**, **Preview extras**,
  **Preview audio** and **Screenshot** ([measurements.md](measurements.md), "Regression pass"). One finding, the
  same on `main`, so not a regression: `chmod 000` on the card's node shows "Nenhum dispositivo",
  not the blocked state (tell the maintainer at the end of T048, with where it belongs). Noted, the
  same on `main`: while the card is unbound, the Virtual Cam's Auto row reads `Auto (ezcap…)`
  (before: `Auto (none)`); mention it with the other finding.
- Method: the branch build with its own settings; the device a virtual camera (`/dev/video10`)
  showing a still picture (`~/capx/t048/still.sh`, `still_on`), so screenshots repeat; visual
  steps run on both builds and compared pixel by pixel (only the panel's clock and the latency
  figure differ); the card "unplugged" by unbinding its USB device 4-3 (alone on its
  controller). Helpers in `~/capx/t048/lib.sh` (`run b|m`, `quit`, `win` and `setgeo` through
  KWin, `snap`, `kq`, `dlgok`); scripts `a1.sh`-`a6.sh` (App shell), `d1.sh`-`d5.sh` (Device
  preview), `pa1.sh`-`pa3.sh` (Preview audio), `ss1.sh`, `ss10.sh`, `ss14.sh`-`ss16.sh`
  (Screenshot; 13 by hand), `pe1.sh`-`pe4.sh` (Preview extras), `cmp.sh <prefix>` (b vs m screenshots,
  6 % fuzz). **Recording**: done, every check the same as `main`
  ([measurements.md](measurements.md), "Recording"); scripts `rlib.sh` (helpers: `setup`, `fresh`,
  `files`, `probe`, `reckey`, `sink`, `notif`), `r1.sh`-`r11.sh`, `bands.py` (tone level per track).
  Noted, the same on `main` (mention with the other findings): on Linux a closed window ends the
  recording as "Compartilhamento encerrado" (the portal does not tell it from a stopped sharing),
  a minimized window keeps sending frames (no "Janela minimizada"), and a monitor turned off (DPMS)
  gives black frames with no "missing" notice (KWin keeps the screen). KDE's picker (`r8.sh`):
  the window `org.freedesktop.impl.portal.desktop.kde` at 591,134; the screen's card 960,365, the
  first window's 777,640; KDE's sharing indicator is the Breeze-red (`#DA4453`) dot in the tray
  (its x moves; `r8.sh`'s `dot`), its menu's Finalizar 37 px right and at y 1011. At 640 × 360
  (window 100,100): dock Record 696,361, the panel's Fonte 140,224, Áudio 140,271, Qualidade
  140,319, its close 705,166 (`r11.sh`). Record panel coordinates (window 100,157 1720 × 720):
  dock Record 1776,560 (Live 1776,614); panel 580,270 800 × 540; Fonte 654,356, Áudio 654,404,
  Qualidade 670,452, Start 1294,752; Dispositivos 855,345, Tela ou janela 967,345 (its card 930,447);
  rows: card 940,397, Virtual Cam 940,461; Áudio: System apps 1068,450, System slider 1106–1200 at
  450, Adicionar dispositivo 905,506 with System alone (its list: card's input 1008,461, Concluir
  1266,749); Quality: Mode/Resolution 1180,417, FPS 1180,475, Codec 1215,534, Automático 1294,595,
  Mbps field 1100,595. A bottom-left in-app notice's button 561,827 ("Mostrar"), "Escolher fonte"
  415,833; KDE's notification button 1198,962; REC bubble 1712,835, its settings button 1734,780
  (glide up from the bubble). Tray menu by D-Bus (`r3.sh` `layout`, `menu <label>`). The SSH shell is
  fish: send scripts with `'bash -s' <<'EOF'`. Pitfalls: the preview button toggles, so check the state first (`pe2.sh`'s `hide`/`show`
  read the last `preview state` line); a KWin `setgeo` sometimes misses (rerun the shot); `top` needs
  `LC_ALL=C` (comma decimals); no `bc` there.
  More pitfalls: a virtual camera loaded while the app runs is not seen as plugged (use the
  card's unbind); keep the ssh timeout above the script's length (a cut run can leave the card
  unbound: check `/sys/bus/usb/drivers/usb/4-3`); the second start's "already open" kdialog must
  be OK'd (`dlgok`): killing it makes the app try zenity and wait. `lib.sh`'s moves are relative
  to `/tmp/capx.pos`: start a script's clicks with `home` (a wrong saved position misses by the
  difference). A KDE key change reaches the app only from System Settings (the portal's signal),
  not from kglobalaccel's D-Bus.
- Sound without a person: a tone on the PC's HDMI output (`alsa_output.pci-0000_01_00.1.hdmi-stereo`)
  reaches the card's input; the app plays on a null sink `capx-test` recorded with `pw-record`
  and marks (`an2.py` levels per step). `pw-record` follows the system default even with a
  target: read an output move from `pactl list sink-inputs` (the app's stream has
  `media-role:game`). Never pick the HDMI output as the app's output (feedback into the card).
  Screen coordinates (window at 100,157, 1720×720): toolbar selects Device 490,232, Mode 800,232,
  Range 1115,232, Audio 1425,232 (show it first: glide to 960,300 then 960,200); volume button
  144,559 (click mutes, wheel 5 points a notch); settings 144,613 (glide over 144,560 first). The
  Device menu: card 298, Virtual Cam 348 while showing; while hidden the short list has Virtual Cam
  288, card 340. Card mode 1280×720 row 700,684; range Completa 1012,331. Bulb 144,507 (slider
  204-345 at y 506); right dock preview button 1776,452; latency bubble 1736,834 (its pin 1715,780);
  Settings › Preview: Restaurar 1262,586; a "conectado" notice's Abrir 510,835. Right dock's camera 1776,506
  (glide over the top first); settings categories x 662, y 356 + 48 per row (Pastas 500,
  Atalhos 548); Pastas' Alterar 1127,357, Abrir 1227,357, Restaurar 1297,357; a bottom-left
  notice's first button 352,835.
- Left for the end of the Linux pass: sleep and wake with the preview (`rtcwake`), both builds.
- For T049 from these six specs: only the picture and sound themselves (Preview audio: the
  sound by ear, no clicks, the delay feel; Screenshot: the outline flash and the capture sound,
  the paste in Discord or WhatsApp Web; Preview extras: the glow's smoothness by eye with a game,
  the C920's light off within 1 s of Hide, the bubbles' grab and closed hands; Recording: a file
  played with sound in VLC, the system player and a browser).


## 2026-12-24: T048 done (moved out of the handoff on 2026-12-25)

- T048 (Linux §4 regression pass, agent part): done, every step of the eight specs the same as
  `main` or as expected, sleep and wake included ([measurements.md](measurements.md), "Regression
  pass"). Differences seen, none of them behaviour: some log lines in another order within a
  millisecond (T042's accepted differences); the branch's "missing: NoSignal; the last frame holds"
  (`main`: "missing: NoSignal").
- Findings, the same on `main`: `chmod 000` on the card's node shows "Nenhum dispositivo", not the
  blocked state; while the card is unbound, the Virtual Cam's Auto audio row reads `Auto (ezcap…)`.
  The maintainer (2026-12-25): both go to #10c (written in the roadmap). From the system, not ours
  (noted only): a closed window ends a recording as "Compartilhamento encerrado", a minimized
  window keeps sending frames, a monitor turned off gives black frames with no notice.

## 2026-12-25: T049 to T051 done

- T049 (the maintainer's Linux sitting): done, pass ([measurements.md](measurements.md),
  "Maintainer sitting"). Glass to glass: `main` median 30.5 ms (p95 33.1), the branch 29.9 ms
  (p95 33.3); the `--stats` of both runs the same. Every eyes-or-ears check of the eight specs as
  expected (preview audio, glow, bubbles, the C920's light at Hide, screenshot and paste, a
  recording in VLC, Haruna and Firefox, the page in Firefox, on the phone and on Windows, the tray
  with a live and a recording, the C920 unplugged and back). Scripts and logs: `~/capx/t049/`.
- Left on the Linux PC: a ufw rule allowing 8787/tcp (the maintainer asked to keep it); VLC
  installed; a speaker on the onboard analog output (now the default sink). The branch's
  `capturax.toml` in `~/capx/sbs/branch/` has Keep in tray on (rewritten from the base file by
  `conf` at each run).
- Roadmap (committed alone, the UI review hunks still unstaged): T048's two findings in #10c; #13's
  Configure firewall action covers Linux (the maintainer wants the option).
- T048: [handoff-history.md](handoff-history.md), "T048 done".
- T050: the card moved to the Windows PC. T051: the §3.2 runs pass (measurements.md, "Windows").

## 2026-12-25: T052 done (moved out of the handoff)

- T052 (Windows regression pass, agent part): done, pass ([measurements.md](measurements.md),
  "Regression pass, agent part (T052, §4)"). Both builds ran every step; none behaves differently.
  Scripts and logs: `target\t052\` (the older folders `cachy`, `lan`, `pm`, `target`, `void` there
  are from another spec).

## 2026-12-25: T053 done

- T053 (the maintainer's Windows sitting): done, pass ([measurements.md](measurements.md),
  "Maintainer sitting (T053…)"). Glass to glass: `main` median 29.2 ms, the branch 29.7 ms (bound:
  +2 ms). Nothing behaves differently from `main`. Not covered: No signal on Windows.
- Found, the same on `main`, not fixed here (maintainer, 2026-12-25): the tray menu held open stalls
  the main loop and then reads as a wake from sleep. In the roadmap's #10c.
- The ezcap gives no frames after the PC sleeps, without CapturaX too: the card's own fault. It was
  left in that state; a restart of the PC should bring it back (not tried).
- Scripts and logs: `target\t053\` (`go.py <m|b> <clip|play|stop>`), `target\t052\v1.py`; the
  sitting's test recording and screenshots are in `target\t053\out\`.
- T049 to T052: [handoff-history.md](handoff-history.md).

## 2026-12-25: T054 done

- [research.md](research.md) R6 is one table per area (what we do, references, verdict, spec), with
  every source marked checked or not; R10 says what the moves taught. The marks come from what the
  reports say; no source was opened again.

## Decisions T042 (moved out of the handoff on 2026-12-25)

- The agent (T042): the router's own work is `Msg::Shell` (`ShowWindow`, `WindowGone`,
  `FlushSettings`), done by `App::drain`, never by a feature. Raw inputs that need a hub to read
  them come as `Msg::Session { number, event }` (a device session) and `Msg::Cast { serial, event }`
  (a portal session) and become the feature's event in `features::Bound::handle` (the cast's
  `Handed` wrapper is gone). The tray's menu tells notes (`WindowAsked`, `QuitAsked`,
  `TrayRecordPicked`, `TrayLivePicked`); the platform's `tray::TrayEvent` and `apps::App` are in
  the boundary test's data list. Presentation is the settings panel's (`Command::Present`).
- The agent (T042): the power has its own 1 s wake (`power::logic::CHECK`) and reads what shows
  from the facts, the window's state read in `Bound::handle`; the screenshot reads the facts, knows
  `--test-video` from its construction, and asks a running pipeline's still through its executor
  (`Event::OutputAsked`). The window picked in this run is read by the source tabs from the
  recording's and the live's facts (the `*WindowPicked` notes are gone); a picked window's app name
  is filled in `Bound::handle`; the preview audio's `VideoChosen` gets the hidden device in its
  `Input`. The panels' view is read by the source tabs' executor and told (`Note::PanelsViewed`);
  the recording runs the app watcher (both panels' lists, `Note::AppsChanged`); Escape over a sheet
  is the window's (`Note::SheetEscaped`); a notice's button is the notices' `Event::Action`, its
  `Show` done by their executor, the rest told as `Note::NoticeActed` and routed to its feature;
  the Record panel's tabs lock while recording in the source tabs' logic. The test video is the
  view's (`Event::TestVideo`, closed at its `Exiting`, where `App` closed it). Every message from
  the proxy moves Slint's clock to now before its drain, as the old handling did. The router's
  `drain` and `Features::next_wake`/`quit_ready` are used only by its tests (`App` drains itself for
  `Shell`): marked so, with the reason, instead of the module-wide `dead_code` allowance.
- The agent (T042), accepted differences (FR-001 behavior kept): the inputs, the sheets' Escape and
  the notices' buttons reach their features as queued messages in the same drain (before: at once,
  nested); the power's tick comes last among the ticks; on a hide the power checks before the
  preview hears `WindowHidden` (before: after); "window hidden in the tray" is logged by the
  window's logic; the second's monitor check and the bubbles' second are two proxy messages; the
  extra redraw after `LiveShown` is gone (the footer redraws); the watcher's remembered apps are
  saved through the router's `Save` (saved only when changed, as before).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |
| 4 hotkeys, screenshot (T016-T017) | 1254 | 11 |
| 5 window (T018) | 1279 | 11 |
| 6 preview (T019) | 1297 | 11 |
| 6 bubbles (T020) | 1307 | 11 |
| 6 backdrop (T021) | 1311 | 11 |
| 6 view (T022) | 1320 | 11 |
| 6 router tests (T023) | 1323 | 11 |
| 7 audio service (T025) | 1324 | 11 |
| 7 preview audio (T026) | 1344 | 11 |
| 7 inputs (T027) | 1356 | 11 |
| 7 event sounds (T028) | 1365 | 11 |
| 8 hubs to services (T029) | 1365 | 11 |
| 8 device source (T030) | 1378 | 11 |
| 8 screen source (T031) | 1395 | 11 |
| 8 source tabs (T032) | 1411 | 11 |
| 8 router tests (T033) | 1414 | 11 |
| 9 shared panel code (T035) | 1414 | 11 |
| 9 recording, first commit (T036) | 1424 | 11 |
| 9 recording, Record panel (T036) | 1431 | 11 |
| 10 one pipeline shape (T037) | 1433 | 11 |
| 10 live, first commit (T038) | 1448 | 11 |
| 10 live, Stream panel (T038) | 1454 | 11 |
| 10 live, pipelines and taps (T038 3a) | 1460 | 11 |
| 10 live, the view reads its sources (T038 3b-1) | 1462 | 11 |
| 10 live, the release on the features (T038 3b-2) | 1463 | 11 |
| 10 live, the holds on the features (T038 3b-3, part 1) | 1466 | 11 |
| 10 live, the choice in the consumers (T038 3b-3, part 2) | 1475 | 11 |
| 10 live, View in preview in the view (T038 4a) | 1476 | 11 |
| 10 live, Starting… and the pending changes (T038 4b) | 1481 | 11 |
| 10 live, the stats lines by their wakes (T038 4c) | 1484 | 11 |
| 10 live, the empty token's tab (T038 4d) | 1485 | 11 |
| 10 access (T039) | 1495 | 11 |
| 11 quit as a router step (T041) | 1496 | 11 |
| 11 the inputs straight to their features (T042, 1) | 1497 | 11 |
| 11 power and screenshot read the facts (T042, 2) | 1500 | 11 |
| 11 what follows the preview, recording, live routed (T042, 3) | 1501 | 11 |
| 11 panels' view, app watcher, notice buttons (T042, 4) | 1509 | 11 |
| 11 test video to the view, `App` the router (T042, 5) | 1510 | 11 |
| 12 coverage pass (T043) | 1512 | 11 |
| 12 scratch check (T044, no code committed) | 1512 | 11 |
| 12 SC-005 audit (T045) | 1512 | 11 |

Linux after steps 3, 4, 6, 7, 8 and 10: handoff history (T024: 1304 passed, 10 ignored, and a run with
the card: tray hide and show, a recording with View in preview and Back to preview; step 7: 1346
passed, 10 ignored, and a run with the card: the event sounds, the output-only session, a
recording with the card's input, System and an app track, a preview input switch while it
records; step 8: 1395 passed, 10 ignored, and runs with the card: the card shared and on its own
for a recording and a live, missing and back; the portal's picker, cancel, saved token, the system
stopping each sharing; the Screen or window tab's restore, Change, take and hand back, close;
steps 9 and 10 (T040): 1476 passed, 10 ignored, and runs with the card: a live and a recording of
the card, Apply to another size and to the portal's screen, View in preview across an Apply, the
stats lines, Access with the real router and the fake IGD, the settings' Streaming rows and the
port's lock, the empty token's tab, "Starting…" while the picker is open, a recording of a window).
Linux not checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026
to T042 (as T018: build, clippy and tests per step; the Linux runs covered them up to T040, the
regression pass, T046-T053, covers T041 and T042).
