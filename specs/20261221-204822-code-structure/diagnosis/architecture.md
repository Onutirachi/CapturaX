# CapturaX app architecture diagnosis (spec 10b "code structure")

Read-only survey of `app/src` on `main` at 8a2fa9d. Line references are `file:line`.
All paths are relative to `d:\Arquivos\Projetos\CapturaX\app\src\`.

## 0. Size and shape

| Area | Lines | `#[test]` |
|---|---|---|
| `app.rs` | 4022 | 2 |
| `app/*.rs` (13 files: access, device_source, live_device, record_audio, record_quality, recorder, screen_sessions, screen_source, source_cards, source_portal, stream_rows, streamer, view) | 6720 | 6 (screen_source 4, view 2) |
| Pure or mostly pure modules (preview, audio, live, recording, inputs, sounds Router/Queue, screens, sources, panels, bubbles, latency, placement, frame, theme, i18n) | ~17k | ~380 |
| Total `app/src` | 40 789 | ~460 |

So about 10.7k lines (26 %) are `impl App` code, and they carry 8 tests. Almost every test in the
app is in a pure module; the code that decides *in App* is essentially untested.

`App` (`app.rs:447-608`) has **81 fields**. `UserEvent` (`app.rs:83-247`) has **52 variants**.

---

## 1. Map of App

### 1.1 Fields by feature

| Feature | Fields (app.rs line) | Notes |
|---|---|---|
| Core / shell | `options` 448, `process_start` 449, `store` 450, `ui` 451, `proxy` 606, `exit_code` 607, `instance` 562 | `store` and `ui` are touched by every feature (see 1.3). |
| Window & presentation | `window` 453, `video` 454, `inbox` 456, `video_started` 458, `window_gone` 461, `reopen_fullscreen` 462, `last_ui` 539, `refresh` 540, `monitor_refresh` 542, `monitor` 544, `resize` 546, `cursor` 548, `grab_cursors` 550, `placement_changed` 552, `awaiting_size` 555, `leave_fullscreen_at` 557, `snapped_rect` 560, `snap` 571, `snap_button` 572, `scene` 534, `focused` 583 | 21 fields. `inbox` is shared by preview, view, screenshot, window (9 uses app.rs, 6 view.rs). |
| Theme & language | `switch` 575, `language_stages` 578, `system_theme` 580 | `switch` is also set by theme. |
| Backdrop / ambient (preview extras) | `backdrop` 536, `ambient_wheel` 595 | Read by `update_ui` (scene) and `watermark`/`shadow_strength`. |
| Tray & taskbar | `tray` 565, `activity` 567, `tray_available` 568 | `activity` derived from recording + live machines. |
| Display kept on | `awake` 464, `display_hold` 497 | **Two mechanisms** for the same concern: `platform::keep_displays_on` (crates/platform/src/awake.rs, device preview FR-035) and `platform::DisplayHold` (crates/platform/src/power.rs, hardening FR-011). `update_awake` app.rs:1888 and `hold_display` app.rs:1013 both run. Duplicate candidate. |
| Device preview | `preview` 468, `menus` 470, `monitor_devices` 483, `monitor_access` 486, `relisting` 489, `relist_queued` 490, `relist_at` 512, `wake_over_at` 514, `tick_at` 493, `tick_wall` 500, `previewed` 522, `preview_feed` 525, `source` 530, `test_video` 466, `info_at` 495, `info_ready` 499, `second` 532 | 17 fields; the `Preview` machine holds only part of the preview's state; relist/wake/access timing lives in App. `tick_at`/`tick_wall` are the global 1 s tick, also used by recording/live. |
| Info bubbles | `info_at`, `info_ready`, `second` (above) + `monitor_refresh` | `show_info` app.rs:1907 mixes viewed source, latency estimate, settings. |
| View in preview | `viewing` 528 (+ `preview_feed`) | Logic in app/view.rs. |
| Preview audio | `sound` 591, `audio_menus` 471, `audio_access_at` 516, `volume_wheel` 593 | `sound` (sound.rs `Sound`) also runs the recording/live audio inputs and the event sounds: three features in one field. |
| Screenshot | `screenshots` 502, `screenshot_at` 504, `screenshot_worker` 506 | |
| Hotkeys | `hotkeys` 508 | |
| Settings panel (folders) | `picking_folder` 510 | Other settings-panel state lives in Slint globals. |
| Notices | `notices` 452, `event_notice` 586, `event_notice_serial` 589, `unseen_end` 588 | |
| Recording | `recordings` 597 (struct `Recordings`, app/recorder.rs:93: machine, encoders, running, device, screen, window, window_audio, inputs, serial, copies, quit, show_window), `record_devices` 473, `record_audio` 475, `record_quality` 477, `record_apps` 479 | |
| Live | `lives` 599 (struct `Lives`, app/streamer.rs:72, 20 fields: machine, server, running, video, lower, password, shown_pending, viewed, device, screen, window, window_audio, from, inputs, mixed, port, stopping, router, router_before, serial, seen, quit, show_window), `access` 601, `stream_rows` 481 | |
| Shared capture infra | `sources` 518 (device session hub), `screens` 520 (screen hub), `cards` 603 (Screens/Windows tabs, both panels), `portals` 605 (Linux portal tabs, both panels) | |

### 1.2 `impl App` methods per file and feature

**app.rs** (impl App at 610-2695; ApplicationHandler at 3177-3957)

| Lines | Method | Feature |
|---|---|---|
| 611 | `new` (246 lines: field init + ~30 Slint callbacks + `bind_record/stream/prefs`) | shell |
| 857, 883 | `sync_tray`, `show_activity` | tray |
| 898, 915, 939, 958 | `start_monitor`, `preview_event`, `relist`, `tick` | preview (tick is global) |
| 1013 | `hold_display` | display (hardening) |
| 1043, 1094, 1105, 1170, 1185, 1342 | `show_menus`, `show_locks`, `previews_device`, `show_range`, `reset_menus`, `picked` | preview UI (show_menus also drives audio, record, stream, view) |
| 1115, 1147 | `show_record_devices`, `pick_record_device` | recording panel |
| 1200, 1271, 1331, 2565 | `show_audio`, `audio_picked`, `exclusive_changed`, `set_volume` | preview audio |
| 1348 | `run` (preview Command executor, 75 lines) | preview |
| 1423, 2153, 2159 | `event_notice`, `notify`, `show_notice` | notices |
| 1466, 1485, 1539, 1545, 1641, 1653 | `start_hotkeys`, `show_hotkeys`, `save_hotkey`, `hotkey_ui`, `record_hotkey`, `hotkey_action` | hotkeys |
| 1580 | `folder_ui` | settings panel (folders) |
| 1668, 1698, 1739, 1750, 1760, 1795 | `request_screenshot`, `request_output_screenshot`, `output_still`, `still`, `shot_taken`, `write_screenshot` | screenshot |
| 1831, 1888, 1907, 1980, 1986, 2005, 2012, 2030, 2044 | `show_preview_state`, `update_awake`, `show_info`, `close_session`, `close_video`, `new_source_info`, `joined`, `session_event`, `previewed_session_event` | preview / bubbles / sources |
| 2078, 2093, 2115 | `tray_labels`, `close`, `destroy_window` | tray / window |
| 2142, 2148 | `renderer_unavailable`, `options` | shell |
| 2179, 2222, 2237 | `apply_language`, `apply_theme`, `system_theme_changed` | language / theme |
| 2246, 2258, 2270, 2278 | `watermark`, `shadow_strength`, `apply_backdrop`, `set_ambient` | backdrop |
| 2288, 2299, 2331, 2340, 2364, 2407, 2435, 2458, 2470, 2495, 2503, 2516, 2526, 2578, 2612, 2669 | `request_redraw`, `show_window`, `update_shown`, `update_refresh`, `update_ui`, `sync_snap_button`, `act`, `set_fullscreen`, `apply_fullscreen`, `set_resize`, `update_cursor`, `make_grab_cursors`, `window_key`, `save_placement`, `open_window`, `create_window` | window |
| 3178, 3266, 3644, 3777, 3919 | `resumed` (86), `user_event` (376), `window_event` (131), `about_to_wait` (140), `exiting` (37) | router |

Free functions in app.rs: `show_folders` 2699, `bind_prefs` 2717 (137 lines), `bind_stream` 2858 (99), `bind_record` 2960 (104), notification position helpers 3068-3094, `hotkey_description` 3096, `key_text` 3108, `refusal_text` 3132, `set_language_items` 3140, `describe` 3155, `on_screen` 3173, `camera_access` 3960, `show_arrangement` 3970, `display_reason` 3979. Plus the type definitions `Previewed`, `AudioMenus`, `Backdrop`, `HotkeyUi`, `Folder`, `FolderUi`, `SettingChange`, `WindowAction` (250-445).

**app/access.rs** (live / Access category): `access_shown` 73, `access_ui` 77, `gather_access` 132, `check_router` 170, `router_checked` 185, `access_live_router` 201, `access_router_state` 212, `look_up_unknown` 222, `access_settings_changed` 233, `look_up_ipv4` 245, `stun_answered` 264, `show_access` 276, `copy_link` 317, `put_link` 327, `access_live_started` 349, `access_live_ended` 357, `access_wake` 370, `tick_access` 375.

**app/device_source.rs** (recording's device source): `record_device` 56, `prepare_device` 78, `device_waiting` 116, `device_wait_until` 124, `tick_device` 129, `device_not_playing` 136, `attach_device` 142, `device_tap_dropped` 154, `release_device` 161, `recorded_session_event` 178, `held_device_state` 224, `held_device` 236, `device_viewable` 243, `device_viewed` 250, `recording_continues` 267. (Also defines `Prepared` and `TAP_DEPTH` used by live and screens.)

**app/live_device.rs** (live's device source; near copy of device_source.rs): `live_device` 48, `prepare_live_device` 77, `live_device_waiting` 133, `live_source_waiting` 139, `live_device_wait_until` 144, `cancel_live_wait` 151, `live_device_native` 164, `live_source_not_playing` 181, `attach_live_device` 196, `detach_live_device` 208, `live_tap_dropped` 216, `release_live_device` 224, `streamed_session_event` 243.

**app/record_audio.rs** (Record panel Audio category): `apps_view_changed` 72, `close_record_sheet` 94, `record_apps` 105, `known_apps` 119, `known_app_lists` 133, `audio_source_row` 146, `app_sheet_row` 164, `keep_app_icons` 182, `app_image` 214, `show_record_audio` 224, `record_audio_ui` 283 (84 lines), `add_app` 367, `exclude_app` 373, `edit_audio` 380, `running_app_name` 387, `browse_app` 397 (used by both panels), `app_dialog_closed` 417, `set_system_volume` 422, `set_source_volume` 433.

**app/record_quality.rs** (Record panel Quality): `quality_shows` 29, `show_record_quality` 34 (97 lines), `quality_rows` 131, `quality_device` 182, `record_quality_ui` 193, `apply_quality` 206; free `init` 308 (Slint binding).

**app/recorder.rs** (recording executor): `recording_settings` 121, `drop_record_window` 130, `probe_encoders` 138, `encoders_ready` 151, `record_ui` 156, `record_key_pressed` 167, `start_recording` 181, `recording_source` 226, `source_waiting` 254, `show_record_starting` 260, `recording_kind` 270, `recording_sample` 277, `print_record_stats` 294, `attach_sources` 323, `release_sources` 359, `recorder_event` 371, `copied` 389, `quit` 400 (also stops the live), `recording_event` 407, `run_recording` 418, `release_recorder` 499, `copy` 506, `show_recording` 526, `drop_recordings` 558.

**app/screen_sessions.rs**: no `impl App`; `ScreenSessions` is the GStreamer `screens::Backend`.

**app/screen_source.rs** (screens/windows/portal for recording and live): `HeldScreen` methods 212-381; `impl App` from 398: `held_slot`, `held`, `prepare_screen` 421 (170 lines), `reopen_live_screen` 591, `reopen_held`, `detach_live_screen`, `live_screen_missing`, `screen_waiting`, `live_screen_waiting`, `screen_kind`, `screen_tap_dropped`, `screen_framed`, `feed_screen`, `attach_screen`, `attach_live_screen`, `release_held_screen`, `take_held_screen`, `release_screen`, `release_live_screen`, `screen_not_ready`, `screen_gone`, `screen_missing`, `recording_screen_gone` 831, `live_screen_gone` 859, `screen_event` 884, `screen_playing`, `held_playing` 945, `screen_frame` 992, `screen_changed`, `recording_screen_changed` 1018, `live_screen_changed` 1058, `screen_ready` 1092, `cast_event` 1113, `tick_screen` 1171, `view_screen` 1212, `screen_viewed` 1233, `screen_wake` 1258.

**app/source_cards.rs** (Screens/Windows tabs, both panels): `source_cards_event` 77, `listed`, `keep_icons`, `cards_view_changed`, `shown_card_tab`, `list_cards`, `tick_cards` 250, `cards_wake` 258, `sync_thumbnails`, `thumbnail_image`, `show_source_cards` 299, `screen_card`, `window_card`, `pick_record_screen` 384, `pick_record_window` 404, `pick_stream_screen` 427, `pick_stream_window` 438; free `init` 450.

**app/source_portal.rs** (Linux portal tab, both panels): `cast_ui` 151, `cast_chosen`, `cast_tab_shown`, `cast_view_changed`, `ask_cast`, `close_panel_cast`, `cast_panel`, `panel_cast`, `panel_cast_event` 301, `answered` 334, `show_devices`, `take_cast_image`, `shot_panel`, `cast_shot`, `cast_shot_event`, `cast_image`, `panel_cast_open`, `take_panel_cast`, `give_back_cast`, `show_cast_tab`, `show_live_cast_tab`, `portal_source`, `show_cast_card`, `show_casting`, `drop_panel_cast`; free `init` 640.

**app/stream_rows.rs** (Stream panel Source/Quality/Audio): free `bind_audio` 72 (Slint); `show_stream_devices` 148, `pick_stream_device` 178, `show_stream_quality` 201 (136 lines), `stream_quality_ui` 337, `input_choices` 368, `show_stream_audio` 388, `stream_audio_ui` 443 (100 lines), `edit_live_audio`, `live_volume`, `close_stream_sheet`.

**app/streamer.rs** (live executor): `open_streaming_settings` 136, `stream_ui` 144, `go_live` 163, `apply_live` 190, `live_pending` 198, `show_pending` 205, `live_choices` 222, `live_source_available` 244, `swap_sources` 268, `live_source_ready` 286, `live_source` 299, `live_choice` 320, `prepare_live_screen` 334, `pick_live_screen` 353, `pick_live_window` 365, `drop_live_window` 379, `live_settings` 387, `live_kind`, `live_set_minimized`, `live_set_viewer_limit`, `live_recorder`, `attach_live_sources` 421, `drop_live_inputs`, `print_live_stats` 465, `release_live_sources`, `live_event` 513, `live_settled`, `run_live` 548, `start_server` 610, `build_live_pipeline` 646, `live_failure`, `restart_server`, `drop_pipeline`, `stop_server`, `open_router`, `start_keeper`, `clean_router` 788, `router_event` 798, `live_part_stopped`, `live_stopped`, `release_live`, `live_server_event` 841, `live_server_bound`, `live_recorder_event` 864, `show_live` 883, `live_wake` 911, `tick_live` 921, `drop_lives` 935.

**app/view.rs** (View in preview): `can_view` 91, `toggle_view`, `start_view`, `stop_viewing`, `end_view`, `viewed` 149, `device_plays`, `view_changed` 166, `set_preview_feed` 196, `show_view` 206.

### 1.3 Shared state (fields touched by several features)

Counted with `grep self.<field>` per file:

| Field | Files that touch it | What it is |
|---|---|---|
| `store` | app.rs 69, streamer 15, stream_rows 13, source_cards 8, access 7, record_quality 7, source_portal 7, recorder 4, record_audio 3, live_device 2, screen_source 2, device_source 1 | Settings: read everywhere with `store.get()` (clones the whole `Settings`, crates/settings/src/store.rs:74) and written with `store.update` (~65 sites). Every feature writes its own section directly. |
| `ui` | app.rs 90, source_portal 16, source_cards 11, record_audio 10, streamer 9, stream_rows 8, recorder 5, access 4, view 4, record_quality 3 | Slint handle; every feature writes its own globals (`Record`, `Stream`, `Prefs`, `AppWindow`). |
| `recordings` | recorder 38, device_source 12, app.rs 11, screen_source 9, source_cards 7, record_audio 4, record_quality 4, source_portal 2, streamer 2, view 1 | The recording's state, reached from 10 files. |
| `lives` | streamer 88, live_device 17, screen_source 12, stream_rows 7, app.rs 5, + 5 others | Same for the live. |
| `preview` | app.rs 35, device_source 7, live_device 7, record_quality 2, stream_rows 1, streamer 1 | Recording and live write into the preview machine: `preview.set_recorded(..)` (device_source.rs:89), `preview.set_streamed(..)` (live_device.rs), to lock its toolbar (FR-024). |
| `sources` | live_device 13, device_source 9, app.rs 8, screen_source 4, + 3 | Device session hub: preview, recording, live, view. |
| `screens` | screen_source 22, app.rs 1 | Screen hub: recording and live. |
| `sound` | app.rs 17, recorder 4, streamer 4, stream_rows 1 | Preview audio + record/live inputs + event sounds (screenshot, recording, live sounds). |
| `inbox` | app.rs 9, view 6 | Video thread mailbox: preview feed, view feed, screenshot still request, flash, presentation, refresh, shown. |
| `viewing` | view 11, app.rs 3, streamer 2 | Who the preview shows. |
| `window` | app.rs 27, record_audio 1 | winit window (record_audio uses it for the file dialog parent). |
| `proxy` | used in 9 files (`self.proxy.clone()` then a closure sending a `UserEvent`) | Every thread-spawning call site wires its own callback. |

---

## 2. Event flow

### 2.1 Entry points

1. **`UserEvent`** (`app.rs:83`, 52 variants) arrives through `EventLoopProxy` from: Slint callbacks (via `send` closures, see 2.3), the capture crate's threads (`Monitor`, `Session`, `Screen`, `ScreenFrame`, `Cast`, `CastImage`), the audio threads (`Audio`, `SoundSession`, `Capture`, `AppsCapture`), the video thread (`Second`, `Still`), worker threads (`Written`, `Copied`, `Encoders`, `Relisted`, `RouterChecked`, `Stun`, `RecordApps`, `SourceCards(Screens/Windows/Image)`), the server/pipeline (`LiveServer`, `LiveRecorder`, `Recorder`, `LiveStopped`, `Router`), platform (`Tray`, `Snap`, `SystemTheme`, `Hotkey`, `ShowWindow`, `NoticeAction{system:true}`).
2. **`user_event`** (`app.rs:3266-3642`, 376 lines) is one `match`. Arm sizes:
   - `Setting(SettingChange)` 3345-3449: **~105 lines, 27 sub-arms**; each does `store.update` + a UI write or a feature call. Logic here: language resolution, autostart set, bubble arrangement ops, which `show_*` to call after each change (e.g. `LiveCategory` → `show_stream_quality` + `access_ui(Shown)`).
   - `NoticeAction` 3283-3340: **~58 lines**: decodes the tag and opens panels/categories by writing Slint globals and settings directly (`Prefs`, `Record`, `Stream`), calls recording/live start.
   - `Hotkey` 3537-3547 (11), `VolumeWheel` 3551-3560 (10), `AmbientWheel` (7), `ColorRange` (8), `DevicePicked`/`ModePicked` (10 each), `Relisted` 3619-3631 (13, relist queue logic), `Second` (11, monitor refresh workaround), `Snap` (9), `Screen`/`Cast` (routing between panel portal and held screen by serial lookup, 9 each), `Monitor` (6, `sources.added` before preview).
   - Remaining ~30 arms are one-line delegations to a method (`RecordUi`, `StreamUi`, `LiveServer`, ...).
   - `UserEvent::Audio` goes to `sound.handle` then `show_audio`; `SoundSession`/`Capture`/`AppsCapture` go straight into `Sound`.
3. **`window_event`** (`app.rs:3644-3775`, 131 lines): window ops inline (close, focus → notice/hotkeys cancel, resize pacing, move, scale, redraw pacing, keyboard routing to hotkey recorder / window-only hotkeys / F11-Esc, pointer → resize edges and cursor, rest to Slint via `ui.window_event`). Decisions inline: focus side effects (`unseen_end`, hotkey cancel), redraw pacing (`last_ui + refresh`).
4. **`about_to_wait`** (`app.rs:3777-3917`, 140 lines): the scheduler. It takes `recordings.show_window`/`lives.show_window` flags, saves placement, paces UI (`update_ui`), leaves fullscreen, runs `info_at`, the 1 s `tick`, `--screenshot-every`, then polls each feature for its tick and wake time: `tick_device` + `device_wait_until`, `tick_screen` + `screen_wake`, `tick_cards` + `cards_wake`, `show_record_starting` (every turn), recording `start_by`/`quit_by` (inline, 3860-3874), `print_record_stats`, `print_live_stats`, `tick_live` + `live_wake`, `tick_access` + `access_wake`, quit check (`recordings.quit && lives.quit`), and `sound.print_stats/open_queued/tick_sounds/tick_inputs` + 4 `next_*`. ~13 hand-written `wake = min(wake, at)` merges. Inconsistent: recording's deadlines are handled inline here, the live's through `tick_live`.
5. **`tick`** (`app.rs:958-1009`, every 1 s): sends `recording::Event::Tick` and `live::Event::Tick`, `hold_display`, sleep detection by wall-clock gap (`WAKE_GAP`) → `preview::Event::Resumed`, `WakeOver`, the 3 s relist / camera-access logic (monitor restart when access came back), `update_awake`, microphone access check. All of this preview-side scheduling is App logic, not in `Preview`.
6. **Slint callbacks**: wired once in `App::new` (app.rs:631-749, ~30 callbacks for window, toolbar, bubbles, volume, ambient), `bind_prefs` (2717, ~35 callbacks), `bind_stream` (2858, ~20), `bind_record` (2960, ~25), plus `stream_rows::bind_audio` (app/stream_rows.rs:72), `record_quality::init` (app/record_quality.rs:308), `source_cards::init`, `source_portal::init`. Each turns a Slint callback into a `UserEvent`. Some do conversions/validation inside the closure: `public_address_valid` (2848), port clamp (2841), `bubbles::kind_at` (670), `record_audio::move_shown_source` reaching back into the Slint model (3011-3019), `prefs.on_opened` calling `autostart::state()` directly (2727, I/O inside a UI callback, bypassing App).
7. **`resumed`** (3178-3264): window creation, theme watch, test video, monitor start, sound start, hotkeys, tray, start-hidden branch, fullscreen, show.

### 2.2 Where decisions live inside App (not in a pure module)

- **Preview**: relist scheduling, monitor restart on camera access, sleep/wake detection (`tick`); `previewed_session_event` session-number mapping; `show_preview_state` decides "opening" before first list and "Recording continues" (1855-1874); `show_info` decides when bubbles show (`info_at`, `info_ready`) and computes latency; `run(Command::Open)` decides whether audio follows (same device) (1357).
- **Preview audio**: `show_audio` filters the menu by video state (1213-1220); `audio_picked` maps a row to an `audio::Event`, writes settings, handles "OpenPrivacy" (1271-1327); volume wheel arithmetic in `user_event`.
- **Screenshot**: `request_screenshot` decides `shows_image` (1670); `request_output_screenshot` decides "not recording/not live/no pipeline" by reading `recordings` and `lives` (1698-1736); `shot_taken` interprets `screenshot::Command` but also takes time and folder.
- **Hotkeys**: `hotkey_action` dispatches on action strings (1653); `hotkey_ui` / `record_hotkey` / focus loss logic.
- **Recording**: `start_recording` builds `StartFacts` with file system + platform calls (create_dir_all, free_space, SystemTime) then calls the pure `recording::plan` (recorder.rs:181-222): good split, but the "source waiting" state (`HeldDevice.waiting`, `HeldScreen.stage`) and its deadlines are App state; `record_key_pressed` (cancel vs start vs stop) is App logic; `run_recording` loops events returned by commands.
- **Live**: `go_live` decides waiting/cancel (streamer.rs:163); `live_event` detects sleep from uptime/chunk counters and injects `Event::Sleep`, injects `Event::Ended` when `stopping==0`, releases sources when idle (513-541); `live_source_available`, `live_choices` computed in App with platform calls; `swap_sources` touches view.
- **Screens**: `held_playing` (reopen at own size, minimized, alone) and `tick_screen` (Opening/Framing deadlines) are a state machine written as App methods (screen_source.rs:945-988, 1171-1209), ~1100 lines with 4 tests.
- **Access**: whole gather/lookup/regather state machine (`Access` struct, app/access.rs:49) as App methods, 0 tests.
- **Cards / portals**: list re-read timing, thumbnail sync, portal ask/answer flow as App methods, 0 tests.
- **View**: `can_view`/`toggle_view`/`view_changed` decisions in App (2 tests only for `Viewed` helpers).
- **Notices**: delivery choice (focused → balloon, else system) in `event_notice` (1423); `unseen_end` handling spread between `window_event` and `run_live`.
- **Window**: fullscreen leave delay, snapped rect, Esc semantics (partly pure in `frame::escape`), placement save rules (2578).
- **Display**: `hold_display` + `update_awake` (two rules for one concern).
- **Tray/activity**: derived in `show_activity`.

---

## 3. Existing state-machine modules

| Module | Entry | Event / Command | Returns | Pure? | Time | Tests |
|---|---|---|---|---|---|---|
| `preview.rs` | `Preview::handle(event, &Settings)` :467 | `Event` / `Command` (17/13 variants) | `Vec<Command>`; private helpers take `out: &mut Vec<Command>` | Yes; camera access injected as closure (`with_access`) | none (timing kept in App) | 83 |
| `audio.rs` | `AudioController::handle(event, &Settings)` :660 | `Event` / `Command` | `Vec<Command>`; helpers `&mut Vec` | Yes; mic access injected (`with`, :335); `Default` calls `platform::access` | none (access cadence in App) | 54 |
| `recording.rs` | `Recording::handle(event, now)` :678 | `Event` / `Command` | `Vec<Command>` | Yes (plus pure planning fns `plan`, `video_choice`, `recorded_sources`); `folder()` calls `platform::videos_folder` :41 | `now` passed | 52 |
| `live.rs` | `Live::handle(event, now)` :463 | `Event` / `Command` | `Vec<Command>` | Yes; `slept()` pure | `now` passed | 43 |
| `inputs.rs` | `InputHub` methods (`preview_asked`, `monitor`, `tick`, `remove_tap` ...) :132-252 | no `Event`; `Command` | `Vec<Command>` per method | Yes | `now` passed | 17 |
| `sounds.rs` | `Router::play/preview/tick` and `Queue::ask/tick` pure; `Sounds` executor in same file | `Action` (not `Command`) | `Vec<Action>`; `Queue::tick -> Option<Play>` | Router/Queue pure; `Sounds` does I/O (calls `Instant::now()`, opens sessions, holds proxy) | mixed | 15 |
| `screens.rs` | `Hub<B: Backend>` methods; `tick(now) -> Vec<Change>`, `lost(..) -> Option<Change>` | `Change{what: What}` out; no Event | I/O through injected `Backend` trait | Pure core over trait | `now` passed | 13 |
| `sources.rs` | `Hub<B: Backend>` methods (`acquire`, `release`, `event`, `retry_signal`, `added`) | `Acquired` out; no Command | performs I/O synchronously via `Backend` | Pure core over trait | none | 14 |
| `screenshot.rs` | `Screenshots::request(bool) -> Result<Command, Refused>`, `taken(serial) -> [Command; 2]`, `not_taken`, `written -> EventNotice` | `Command` (Take/PlaySound/Write) | fixed array / Result | Counter pure; same file has PNG writing, `std::fs`, worker thread (:354-400) | none | 19 |
| `hotkeys.rs` | `AppHotkeys::event(HotkeyEvent) -> Vec<&'static str>`, `window_key`, `record(&KeyEvent) -> Option<Recorded>` | stringly action names | Vec of `&str` | Mixed: owns `platform::Hotkeys` thread and calls `self.hotkeys.set(..)` inside methods; `Recorder` and binding logic pure | none | 18 |
| `notices.rs` | `Notices::push/current/dismiss`, `UnseenEnd`, `EventNotice::text(&Texts)` | no Event/Command | n/a | Queue pure, but texts call Slint `Texts` (UI type in model) | none | 5 |
| `router.rs` | `Keeper::start`, `clean`, `check` | `Event` (out, from thread) | n/a | I/O (threads, UPnP); `record()` pure | n/a | 11 |
| `record_panel.rs`, `stream_panel.rs`, `panel_common.rs` | free functions building row models / editing settings | n/a | n/a | Pure (no Slint) | n/a | 34 / 20 / 12 |
| `stats.rs` | counters, clocks, line formatting | n/a | n/a | Pure | `now` passed | 18 |
| `bubbles.rs`, `latency.rs`, `placement.rs`, `frame.rs`, `theme.rs`, `i18n.rs` | helpers | n/a | n/a | Pure (i18n `system_locale`, latency `Platform::current` are the only reads) | n/a | 7/12/12/4*/4/8 |
| `sound.rs` | `Sound::handle(event, &Settings)` (no return) | executes `audio::Command` + `inputs::Command` + `sounds::Action` | n/a | Executor (shell) | `Instant::now()` | 6 |

(*frame.rs has 7.)

### Inconsistencies

1. **Naming**: `Event`/`Command` (preview, audio, recording, live), `Command` without `Event` (inputs, screenshot), `Action` (sounds), `Change`/`What` (screens), `Acquired` (sources), `&'static str` actions (hotkeys), `Recorded` (hotkeys), `Pick` for menu rows (preview, audio).
2. **Signature**: `handle(event, &Settings)` (preview, audio) vs `handle(event, now)` (recording, live) vs per-method APIs (inputs, screens, sources, screenshot, hotkeys). Preview and audio take no time, so their timers live in App (`relist_at`, `wake_over_at`, `audio_access_at`); recording and live expose `start_by()/quit_by()` deadlines that App polls.
3. **Return**: `Vec<Command>` (most), `Result<Command, Refused>` / `[Command; 2]` (screenshot), `Option<Change>` (screens), `EventNotice` (screenshot::written).
4. **Event loops after commands**: recording and live executors push back events returned by commands (`run_recording -> Option<Event>`, `run_live -> Option<Event>`), preview's executor does not (it calls `preview_event` re-entrantly via `joined` -> `session_event`).
5. **Purity**: screenshot.rs, hotkeys.rs and sounds.rs mix pure state with I/O in the same file; audio/preview take a platform reader closure (fine, but `Default` calls the platform).
6. **Settings writes**: pure modules never write settings, but the executors in App write settings in ~65 places directly; preview has `SaveChoice/SaveMode/SaveRange/SaveHidden` commands while audio's picks are written by App *before* the event (`audio_picked`, app.rs:1292), recording/live choices are written by panel code in App.
7. **UI models**: preview and audio expose `menus()` / `menu()` / `tag()` read by App and compared against `menus`/`audio_menus` caches in App; recording/live expose `status(now)`; panels compute rows in pure modules but caches (`record_devices`, `record_audio`, `record_quality`, `stream_rows`) live in App.
8. **Logging**: state-change logging is done by the executor (`preview_event`, `Sound::handle`) with `Event::reason()`; recording/live have no `reason()`.

---

## 4. Concerns split across many places; coupling

### 4.1 One feature, many files

- **Recording**: `recording.rs` (machine + plan), `record_panel.rs` (rows), `panel_common.rs` (shared rows), `app/recorder.rs` (executor), `app/device_source.rs` (device), `app/screen_source.rs` (screens, shared with live), `app/record_audio.rs`, `app/record_quality.rs`, `app/source_cards.rs` + `app/source_portal.rs` (shared with live), `app.rs` (`bind_record`, `show_record_devices`, `pick_record_device`, about_to_wait deadlines, tray), `sound.rs` (taps), `stats.rs` (`RecordClock`). **12 files.**
- **Live**: `live.rs`, `stream_panel.rs`, `panel_common.rs`, `router.rs`, `app/streamer.rs`, `app/live_device.rs`, `app/access.rs`, `app/stream_rows.rs`, `app/screen_source.rs`, `app/source_cards.rs`, `app/source_portal.rs`, `app.rs` (`bind_stream`, settings arms for Streaming, NoticeAction), `sound.rs`, `stats.rs` (`LiveClock`), crates/live. **~14 files.**
- **Preview**: `preview.rs`, `sources.rs`, `app.rs` (~900 lines: run, show_menus, show_preview_state, show_info, tick, session_event...), `app/view.rs`, `ui.rs` (`state_message`, `menu_item`), `latency.rs`, `bubbles.rs`, `render/`.
- **Preview audio**: `audio.rs`, `inputs.rs`, `sound.rs`, `sound/tap.rs`, `sounds.rs`, `app.rs` (show_audio, audio_picked, exclusive_changed, set_volume, wheel arms, tick access), `ui.rs` (`audio_items`, `audio_label`, `audio_tag`, `endpoint_rows`).
- **Screenshot**: `screenshot.rs`, `app.rs` (6 methods + `Still`/`OutputStill`/`Written` arms + `--screenshot-every` in about_to_wait), `Folder` enum in app.rs, `render` (still request, flash).
- **Hotkeys**: `hotkeys.rs`, `app.rs` (6 methods, 3 helpers, `window_event` keyboard arms, focus arm, `apply_language` re-register).

### 4.2 Duplicates

- **`app/device_source.rs` vs `app/live_device.rs`** (270 / 284 lines): same "hold a device in the hub, wait up to `START_WAIT` (5 s, defined twice) for Playing, give `SourceVideo`" logic, one per consumer, with small differences (live reopens on mode change, computes `native`/`lower`). `recorded_session_event` vs `streamed_session_event` parallel. Should be one `DeviceHold` parameterized by consumer.
- **`screen_source.rs`**: already one hook for both consumers but with paired methods `recording_screen_gone`/`live_screen_gone`, `recording_screen_changed`/`live_screen_changed`, `release_screen`/`release_live_screen`, `attach_screen`/`attach_live_screen`, `screen_waiting`/`live_screen_waiting`.
- **Record vs Stream panel audio**: `record_panel::edit_audio`/`audio_in_effect`/`window_audio` and `stream_panel::edit_audio`/`audio_view`/`live_in_effect`; App side `record_audio_ui` (84 lines) vs `stream_audio_ui` (100 lines); `record_quality.rs` `show_record_quality` (97) vs `stream_rows.rs` `show_stream_quality` (136); `record_panel::typed_mbps` (583) and `stream_panel::typed_mbps` (302); `record_panel::QualitySource`/`QualityRows` and `stream_panel::QualitySource`/`QualityRows` are separate types.
- **Event executors**: `recording_event` and `live_event` duplicate the queue-of-events loop.
- **Display on**: `awake` (DisplayGuard) and `display_hold` (DisplayHold) — two platform modules, two App methods.
- **Recording and live `Running`** structs (recorder.rs:84, streamer.rs:61) with the same `serial/recorder/stats` shape; `print_record_stats`/`print_live_stats` parallel.
- **`who(consumer)`** helper defined in screen_source.rs:383, view.rs:81, source_portal.rs:135.

### 4.3 Cross-feature coupling (one feature reaching into another's state)

- Recording/live → preview machine: `self.preview.set_recorded/set_streamed` + `show_locks` (device_source.rs:89, live_device.rs).
- Screenshot → recording/live: `request_output_screenshot` reads `recordings.machine`, `recordings.running.recorder`, `lives.machine`, `lives.recorder()` (app.rs:1699-1705).
- Tray/activity and display hold read `recordings.machine` and `lives.machine` (app.rs:884, 1024).
- `quit()` lives in recorder.rs but drives the live (`live_event(Quit)`, recorder.rs:402); `about_to_wait` checks `recordings.quit && lives.quit`.
- `show_menus` (preview) calls `show_audio`, `show_record_audio`, `show_record_devices` (which calls `show_stream_devices` and `show_record_quality`), `show_view`: preview UI refresh fans out to recording and live panels (app.rs:1043-1064). `reset_menus` clears the caches of 5 features.
- `show_audio` (preview audio) calls `show_stream_audio` (live) first (app.rs:1202).
- Live → access (`gather_access`, `access_live_*`), live → view (`start_view`, `view_changed` in `swap_sources`), live → notices (`unseen_end`).
- Screens/cards → recording and live: `pick_record_window` sets `recordings.window`, `pick_stream_window` sets `lives.window`; `screen_ready` calls `start_recording` / `live_source_ready` directly (screen_source.rs:1106-1109).
- Recording executor → sound (`sound.record_input`, `record_apps`, `drop_record_input`, `play`); live executor same.
- `Sound` itself couples three features: preview audio session, record/live input taps, event sounds.
- `session_event` (sources) fans out to recording, live and preview (app.rs:2030-2041).
- `UserEvent::Monitor` calls `sources.added` before the preview (app.rs:3498).
- `NoticeAction` arm writes Record/Stream/Prefs Slint globals and recording/live settings directly.

---

## 5. Proposed target layout

### 5.1 Principles

- One module per feature under `app/src/features/<name>/` (or flat `app/src/<name>/`): `mod.rs` (pure state machine: `State`, `Event`, `Command`, `handle`), `view.rs` (pure: state → view model, no Slint), optional `tests.rs`.
- One uniform signature: `fn handle(&mut self, event: Event, ctx: &Ctx) -> Vec<Command>` where `Ctx { now: Instant, settings: &Settings }` (read-only). No `&mut Vec` in the public API (private helpers may keep it).
- Platform reads that decisions need (camera/mic access, free space, screen list, uptime) come in as `Event` payloads or `Ctx` fields, measured by the executor before calling `handle` (the recording's `StartFacts` already does this).
- Settings writes become commands: `Command::Save(SettingsEdit)` or a feature-specific `Save*`; only the executor calls `store.update`.
- Timers: each feature returns `fn next_wake(&self) -> Option<Instant>`; the router collects them and sends `Event::Tick` to features whose time came. No inline deadline code in `about_to_wait`.
- Cross-feature talk: a feature emits `Command::Tell(Notify)` (a typed cross-feature message) that the router turns into another feature's `Event`. Read-only "facts" other features need (is recording? is live? preview device?) are published by the router in a small `Facts` snapshot passed in `Ctx`, not by reaching into another feature's struct.

### 5.2 Feature modules (state, Event, Command)

| Feature | Owns (state) | Event (main variants) | Command (main variants) |
|---|---|---|---|
| `window` | placement-changed, fullscreen leave deadline, snapped rect, resize edge, cursor, refresh, monitor, focused, gone/reopen flags, last_ui | `Resized, Moved, Focused(bool), ScaleChanged, Key(F11/Esc), Action(WindowAction), Show, Hide, RedrawDue, Snap(..)` | `SetFullscreen(bool), SetCursor, SavePlacement(rect), DragMove, DragResize, Minimize, ToggleMaximize, ShowWindow, HideWindow, Recreate, UpdateUi, Redraw` |
| `theme_language` | system theme, switch timing | `SystemTheme(..), ThemeSetting(..), LanguageSetting(..)` | `SetDark(bool), SelectLanguage(code), Save(..), Tell(LanguageChanged)` |
| `tray` | activity, available | `Activity{recording, live}, KeepInTray(bool), TrayClicked(..), LanguageChanged` | `CreateTray, DropTray, SetActivity, SetLabels, SetTaskbarIcon, Tell(..)` |
| `power` (display kept on) | why held | `Facts changed (preview playing on screen, recording, live)` | `Hold(reason), Release` (one mechanism; decide between DisplayGuard and DisplayHold) |
| `notices` | settings notices queue, last event notice + serial, unseen live end | `Push(Notice), Dismiss, Event(EventNotice), Focused(bool), Action(tag)` | `ShowBalloon(..), SystemNotify(..), Tell(NoticeAction)` |
| `preview` | `Preview` machine + menus cache, monitor access, relist queue, wake timing, previewed session, source, info timing | today's `preview::Event` + `Tick`, `Relisted`, `AccessRead(Access)`, `Locked(by)` | today's + `StartMonitor, Relist, ReadAccess, ShowMenus(model), ShowState(model), ShowInfo(model)` |
| `bubbles` (info overlay) | second summary, info_ready, arrangement ops | `Second(summary), SourceChanged, Pin/Move/Reset` | `ShowInfo(model), Save(..)` |
| `backdrop` (ambient, watermark, shadow) | `Backdrop`, wheel accumulator | `Setting(..), Wheel(delta)` | `Save(..), SetScene(..)` |
| `view` (View in preview) | `viewing`, preview feed | `Toggle(consumer), SourceChanged(consumer), Ended(consumer)` | `SetFeed(Option<Feed>), ClearVideo, ViewTap(consumer, on), ShowView(model)` |
| `audio` (preview audio) | `AudioController`, menus cache, access timing, volume wheel | today's `audio::Event` + `Picked(row)`, `Wheel(delta)`, `Tick` | today's + `Save(..), ShowMenu(model), OpenPrivacy` |
| `inputs` (record/live audio taps) | `InputHub` | today's methods as `Event`s | today's `Command` |
| `sounds` (event sounds) | `Router` + `Queue` | `Play(effect, output), PreviewOutput(..), Session(..), Tick` | `Action` renamed `Command` |
| `screenshot` | `Screenshots`, every-N timer | `Request(Source), Still(serial, frame?), Written(..), Tick` | `AskStill(serial), AskOutputStill(serial, output), PlaySound, Write(job), Notify(..)` |
| `hotkeys` | bindings, recorder, modifiers, reported keys | `Platform(HotkeyEvent), WindowKey(KeyEvent), Ui(HotkeyUi), Focused(false), LanguageChanged` | `Register(bindings), Save(..), ShowRows(model), Tell(Action)` with `Action` an enum not `&str` |
| `sources` (device hold, one for recording and live) | per-consumer `DeviceHold { id, waiting, missing, native }` | `Prepare(consumer), Session(..), Tick, Release(consumer)` | `Acquire/Release/Tap`, `Tell(SourceReady/NotPlaying/Missing/Back)` |
| `screens` (screen/window/portal hold) | `HeldScreen` state per consumer (minus GStreamer handles), stages | `Prepare(consumer, choice), Screen(n, ev), Frame(n), Cast(..), Tick` | `Open/Reopen/Close/Tap/ViewTap`, `Tell(..)` |
| `source_tabs` (cards + portal tabs, both panels) | `Cards`, `Portals` minus handles | `Ui(..), Listed(..), Image(..), CastAnswer(..), Tick` | `ListScreens/ListWindows, Thumbnails(items), AskCast, ShowCards(model), Save(..)` |
| `recording` | `Recording` machine + encoders table + window/window_audio + panel caches | today's `Event` + `Ui(RecordUi/AudioUi/QualityUi)`, `Encoders(..)`, `SourceReady` | today's + `Save(..)`, `ShowPanel(model)` |
| `live` | `Live` machine + Lives bookkeeping (port, stopping, mixed, password, pending) + stream rows caches | today's + `Ui(StreamUi)`, `ServerEvent`, `RouterEvent`, `Uptime(gap, chunks)` | today's + `Save(..)`, `ShowPanel(model)` |
| `access` | `Access` (found, lookup flags, next regather, row) | `Ui(AccessUi), RouterChecked, Stun, LiveStarted/Ended, Tick` | `CheckRouter(port), Stun, Copy(link), ShowAccess(model), Save(..)` |
| `settings_panel` | picking_folder, folder rows | `Folder(Folder, FolderUi), General(..)` | `PickFolder, OpenFolder, Save(..), Autostart(bool), ShowFolders(model)` |

### 5.3 How App routes

```
enum Msg { Window(window::Event), Preview(preview::Event), Audio(audio::Event), ..., Tick }
App::dispatch(msg):
   cmds = match msg { Msg::Preview(e) => self.preview.handle(e, &ctx).map(Cmd::Preview), ... }
   queue.extend(cmds)
   while let Some(cmd) = queue.pop_front() {
       match cmd { Cmd::Tell(note) => queue_events(route(note)),   // cross-feature
                   other => executor.run(other) -> Option<Msg> }  // I/O answer fed back
   }
```
`UserEvent` shrinks to `Msg` (feature-tagged); its 52 flat variants become one per feature. `user_event`/`window_event` become translation tables (winit/Slint/thread input → `Msg`). `about_to_wait` becomes: `for f in features { wake = min(wake, f.next_wake()) }` and send `Tick` to due ones.

### 5.4 Executors (the I/O)

One executor per feature, owning the feature's handles (not the state): e.g. `preview::Io { monitor: capture::Monitor, test_video }`, `recording::Io { running: Option<Recorder>, copies }`, `live::Io { server, recorder, keeper, router_before }`, `screens::Io { hub backend, casts }`, `audio::Io = Sound` (already that), `screenshot::Io { worker, clipboard }`, `hotkeys::Io { platform::Hotkeys }`, `tray::Io { Tray }`, `window::Io { Arc<Window>, snap, grab_cursors, VideoThread }`. Executors may only talk back by returning `Msg`s or sending them through the proxy. A shared `Effects` struct gives them `store`, `ui` (for `Show*` commands), `inbox`, `proxy`.

UI writes become `Show*(model)` commands executed by a `ui_sink` module per feature (the existing `app/*` UI code moves there: `show_record_quality`, `show_access`, `show_stream_audio`, etc.), keeping Slint out of the pure modules. Callbacks (`bind_*`) move next to each feature's ui_sink: `features/recording/bind.rs`.

### 5.5 Hard cases

1. **Video thread / render feed**: frames go capture thread → `Inbox` directly (good; keep). The "who feeds the inbox" decision (preview vs view vs test video) becomes `view` feature state; `Inbox` methods are executor calls (`SetFeed`, `ClearVideo`, `RequestStill`, `Flash`). `update_ui` (Slint draw + scene) stays in the window executor; the scene's backdrop values come from the `backdrop` feature as a value, not from reading App fields.
2. **Window ownership**: winit `Window` must be created in `resumed` with `ActiveEventLoop`; Wayland recreates it on show. Keep `Window`, `VideoThread`, snap and cursors in the window executor; the window feature's pure part decides (fullscreen leave delay, placement save rules, Esc, redraw pacing). Commands needing `ActiveEventLoop` (`Recreate`, `Exit`) are executed in the handler where it is available (pass `&ActiveEventLoop` to the executor run).
3. **Slint callbacks needing the Ui handle**: Slint callbacks are `'static` closures on the UI thread; they should only translate to `Msg` and send through the proxy (most already do). Exceptions to fix: `prefs.on_opened` calls `autostart::state()` (app.rs:2727), `record.on_source_moved` mutates the Slint model before sending (app.rs:3011), `on_public_address_valid` is a synchronous validator Slint needs to return a value (keep as pure fn binding, acceptable).
4. **Sessions shared across features (sources/screens hubs)**: the hubs are already pure cores over a `Backend` trait but perform I/O synchronously inside their methods. Option A (less churn): keep hubs as executor-side services and let features issue `Acquire/Release` commands whose answers (`Acquired`, `Seen`) come back synchronously as `Msg`. Option B: make hubs emit commands too. Recommend A.
5. **`Sound` holding three features**: split into `audio` (preview session), `inputs`, `sounds`, each with its executor, sharing one platform `Monitor` and the bridge `Feed`. The preview session's output state is a cross-feature fact (sounds need it) → `Tell(PreviewOutput)`.
6. **Re-entrancy**: today executors call `preview_event` from inside other executors (`joined` → `session_event` → `preview_event`; `screen_ready` → `start_recording`). A single queue in the router removes recursion and makes the order testable.
7. **Synchronous platform reads used in decisions** (`platform::capture::screens()`, `windows()`, `ScreenCast::available()`, `free_space`, `uptime`): measure in the executor before calling `handle` (as `StartFacts`), or pass a `Probe` trait in `Ctx` mocked in tests.
8. **Settings as shared store**: features read `&Settings` via `Ctx`; writes go through `Command::Save(fn edit)` executed in order, so a feature sees its own write on the next event (same as today's "write before event" pattern in `audio_picked`).
9. **Quit sequence**: recording and live both gate quit; make `Quit` a router-level event that collects `ready_to_quit()` from each feature.

### 5.6 Rough size of the moves

| Move | Lines touched (approx.) |
|---|---|
| `user_event` / `window_event` / `about_to_wait` / `tick` into a router + per-feature translation | ~800 from app.rs |
| Preview (+ bubbles, backdrop, view) out of app.rs into feature + ui sink | ~1100 (app.rs ~850 + view.rs 280) |
| Preview audio wiring (show_audio, picks, wheel, exclusive) | ~250 |
| Screenshot | ~250 (app.rs) + split screenshot.rs (pure ~150 / worker ~500) |
| Hotkeys | ~200 app.rs + split hotkeys.rs I/O (~120) |
| Window / theme / language / tray / notices / power | ~900 |
| Settings panel binding (`bind_prefs`, `SettingChange` arm, folders) | ~400 |
| Recording executor + panels (recorder, record_audio, record_quality, device_source, bind_record) | ~1750 |
| Live executor + panels (streamer, stream_rows, live_device, access, bind_stream) | ~2300 |
| Screens / cards / portals | ~2500 (screen_source 1372, source_cards 492, source_portal 651) |
| Merge device_source + live_device; record/stream panel duplicates | -300 to -600 net |
| New tests for the logic moved out of App (access, view, screens hold, cards timing, portals, device hold, window rules, notices delivery, hotkeys dispatch) | +1500 to +2500 |

In total about 10-11k lines move (nearly every line of app.rs and app/*.rs), plus targeted splits of screenshot.rs, hotkeys.rs, sounds.rs and sound.rs. The pure modules (preview, audio, recording, live, inputs, panels) mostly keep their logic and only get the unified signature and new events. Suggested order (each step leaves the app building and the tests green): router + Msg shell first; then the leaf features with no dependants (theme/language, tray, power, notices, hotkeys, screenshot, settings panel); then preview + view + bubbles; then audio; then the shared source holds (device + screens); then recording; then live + access; last remove the dead `App` methods and fields.
