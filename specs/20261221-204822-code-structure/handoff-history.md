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
