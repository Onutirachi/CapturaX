# Handoff: Recording

**Updated**: 2026-12-09 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## Next (read first)

1. T069: the summary is written (measurements/acceptance.md "Summary (T069)"); waiting on the
   maintainer's acceptance against User Stories 1 to 5 (SC-011), then the pull request (push
   only when asked). Linux glass to glass is not needed (maintainer, 2026-12-09).

## Done (2026-12-09, Windows' SC-003 after the fix)

- **SC-003 on Windows passes** (maintainer, 2026-12-09): with one playback of the source,
  CapturaX read −19.1, −19.5, −20.1 ms over three app starts while a plain GStreamer capture
  between them read −18, +34, +31, −12 ms: the card's sound path through WASAPI lands per open at
  one of two offsets ≈ 50 ms apart; CapturaX adds nothing. **Not compensated nor corrected**: a
  problem that is not CapturaX's is left alone (maintainer). The way there (latency.md "Windows:
  SC-003 after the fix"): runs from separate app starts read −68 to +29 ms (also restarting mpv);
  the mux is faithful and the audio's QPC stamps right (probe, `target/t069/probe.patch`);
  Media Foundation hands frames over 9.3 ms after the device's time in every open
  (`target/t069/mfprobe`).
- The card is back on Windows. Twelve runs from the app's start (`target/t069/run.ps1`, `run2.ps1`),
  five DirectShow references (`refs.ps1`) and seven GStreamer ones (`gstref.ps1`, `run3.ps1`);
  files and logs in `target/t069/`. The settings were changed for the runs and restored
  (`target/t069/capturax.toml.before`). The recordings stay in Videos/CapturaX (18-01 to 19-22).
- `mfvideosrc` (1.28, source read through the GitHub mirror): PTS = the clock when the
  synchronous `ReadSample` returns; the device's `llTimestamp` is passed as null.

## Done (2026-12-09, T069's summary and SC-002's screen on Linux)

- SC-002 on Linux, the screen half (the only criterion run not yet measured on CachyOS): 30 min of
  the portal's screen with a 60 fps video, 99.99 %, pass (latency.md). Script
  `~/capx/lnx/sc002s.sh`; the settings restored, the app closed.

## Done (2026-12-09, the CachyOS look)

- Done by the agent over SSH (the PC has no screen nor keyboard): Finalizar, the killed files in
  mpv, Haruna and Firefox, the codec menu; all pass (measurements/acceptance.md "The look left
  for the maintainer, done by the agent"). Firefox shows "file corrupted" at the end of a killed
  file (the cut last fragment) after playing to about 1 s before the kill: accepted as is
  (maintainer). The maintainer looked at the 640 × 360 screenshots and the tray crops: ok.
- T033, T045, T056, T061, T066, T068 checked off. On CachyOS: the app closed, its settings back as
  before (`~/capx/lnx/look/`), two test recordings left (`14-48-32`, `14-49-13`).

## Done (2026-12-09, the SC-003 fix)

- Cause (latency.md "SC-003 on Linux: the cause and the fix"): `mp4mux` starts the video at
  `media_time = 0` whatever its first `pts`, so the picture moved earlier by the time the
  source's first frame took to come (75 ms for the ezcap on Linux), and the sound read 97–136 ms
  late. The feeder now pushes the first frame in every slot before its own (`Pacer::lead`,
  crates/record/src/feeder.rs); the flash-and-beep test starts the video 83 ms after zero.
  Research R4 and R8 updated. Linux after the fix: +42.2, +39.2, +41.2 ms against the
  reference's +27.4 ms, pass. Windows: fmt, clippy `-D warnings`, 838 tests green; CachyOS:
  clippy, 826 tests, the NVENC flash test, release built. Folded into T032a's commit `5ef9815`
  (fix: start every recorded track at the recording's zero) after the maintainer's validation;
  the tree after the rebase is the validated one.
- Earlier: the two Linux fixes were folded (the session numbers into the capture-only audio
  input's commit; the cast card's width into T042's commit). The ezcap's upside-down 1080p30
  (`XR24`) is not detectable reliably; the maintainer chose flip buttons as a future idea
  (docs/product.md "Future ideas"), nothing now.

## Done (2026-12-09, the Linux block on CachyOS, run by the agent over SSH)

- Every Linux check ran; results in measurements/acceptance.md "Linux" and latency.md "Linux,
  the long block". Pass: checks 1–4, FR-013a, T042, check 8 (but Finalizar), checks 9–11, T061
  W2–W5 (W1 needs a second video device), T066, T068, SC-001 (+0.1 ms median, +0.7/+0.8 ms p95),
  SC-002 (99.99 %), SC-005 (+5.3 %), SC-003's drift (−6.2 ms in 62 min). SC-003's fixed
  offset failed, then was fixed (above).
- KDE: the Record key had none; set to Ctrl+Shift+F10 with
  `gdbus call --session -d org.kde.kglobalaccel -o /kglobalaccel -m
  org.kde.KGlobalAccel.setForeignShortcutKeys "['capturax','record','CapturaX','Gravar']"
  "[([117440569,0,0,0],)]"` (kept).
- The CachyOS PC: clone at this branch's head (after the SC-003 fix), release built with
  it. Settings in `target/release/capturax.toml` back to the maintainer's (Keep in tray off,
  window not maximized), with this spec's sections; the original in
  `~/capx/lnx/capturax.toml.before-linux-block`. Scratch scripts in `~/capx/lnx/` (`long.sh`,
  `sc005.sh`, `small.sh`, `py/`). The reference capture for SC-003:
  `gst-launch-1.0 -e v4l2src device=/dev/video1 ! video/x-raw,format=NV12,width=1920,height=1080,framerate=60/1 ! queue ! nvh264enc ! h264parse ! queue ! mux. pulsesrc device=alsa_input.usb-ezcap_ezcap_Live_GAMER_ULTRA_00000001-02.analog-stereo ! audioconvert ! queue ! flacenc ! queue ! mux. matroskamux name=mux ! filesink location=/tmp/ref-gst.mkv`
  with mpv playing the sync video on the HDMI sink (`--audio-device=pipewire/alsa_output.pci-0000_01_00.1.hdmi-stereo`).

## State

**Every code task is built and committed** (T001–T067 but the manual ones), one commit per task,
local only (never pushed), fmt, clippy `-D warnings` and the workspace's tests green on Windows
(837, 8 ignored) and on CachyOS (824, 8 ignored, at `593e6af`, now `955d077`, release build too). T047 and T050
share one commit (`955d077`): their code is interleaved in `linux/pipewire.rs` and `linux/apps.rs`.
Manual tasks left: T033 (Linux half), T045, T056, and the Linux halves of T061, T066, T068
(their Windows halves passed on 2026-12-07: test-plan W1–W10), then T069; the Linux block's steps
are in [measurements/test-plan.md](measurements/test-plan.md). The CachyOS clone is at `593e6af`, from before the 2026-12-07 rebase that folded W1's finding
into T059 and changed the hashes from T059 on (update it as below: fetch a bundle, show with
`git diff FETCH_HEAD --stat` that nothing would be lost, then `git checkout -- . && git reset
--hard FETCH_HEAD`). CI runs only `cargo deny check licenses bans` (green). The full `cargo deny
check` fails on advisories, all in dependencies of Slint, tray-icon or zbus: RUSTSEC-2026-0543
(`chrono`) is ignored in `deny.toml` (maintainer, 2026-12-03); the others wait for the maintainer:
`url` 2.5.8 (vulnerability, fixed in 2.5.9, through the Slint compiler and `webbrowser`,
`Url::origin()` not called by the app) and unmaintained `pin-utils`, `proc-macro-error`,
`ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive` (no upgrade; zbus 6 replaces the last
three, but Slint's accessibility still pulls zbus 5).

## Done (2026-12-07, the maintainer's Windows run, W1–W10)

- Every check passed; results in measurements/acceptance.md "The maintainer's Windows run".
  W8 (disk full, low space) simulated by the agent with a 1.5 GB VHD as `W:` (diskpart and
  `format.com` elevated; diskpart's own `format` and `Format-Volume` failed with "invalid
  parameter" on this machine) and a filler file (`target/w8/fill.ps1`, ignored). Also checked:
  the window closed to the tray while recording (it goes on) and tray Quit while recording (the
  file finished, not copied, as the spec says).
- W5's first try showed every encoder: the app was still in the tray, so the new process with
  `CAPTURAX_ENCODER` only woke it. The test plan now says to quit from the tray.
- Finding folded into T059: the Quality Mode select used the toolbar's titled look ("Mode" twice,
  its icon and shadow standing out); now the plain look of the panel's other selects, same menu
  (tasks.md T059 reworded).
- Roadmap #17 UI review: a trial of icons beside the setting rows' names (maintainer).

## Done (2026-12-05 and 06, the batch T057–T067, without the maintainer)

- T057 `1abef90`: `recording::device_open_choice`: a device not in the preview opens for the
  recording in its `record_mode`/`record_range`; the Devices tab shows that mode.
- T058 `22f89ae`: `recording::resolution_choices`, `fps_choices`, `narrowed`; `HeldScreen` keeps
  the source's own size and opens the session and the plan at the narrowed one.
- T059 `a599f4b`: the Quality category (app/src/app/record_quality.rs, `record_panel::QualityRows`,
  `quality_rows`, `device_quality`, `typed_mbps`…); record-panel.slint `RecordQuality`,
  `QualityRow`, `QualitySourceRow`, `MbpsField`; the toolbar's Mode menu in a plain Select, Segmented
  (gained `enabled`), the plain Select now shows its item's tag (Codec), `LockMark.text`. The
  chosen items are separate `Record.quality-*` properties bound two-way (a select writes its own
  `current`). Rows built only while the category shows. Renders in `target/t059/` (q1 device, q2
  screen, q3 locked). pt-BR texts. The SC-005 test against the long block's file (+4.2 %).
- T060 `34ad680`: Codec refreshes after `EncoderFailed`; test of the table after failures.
- T062 `9f438f1`: shared keys: "Taken" removed (`Refusal::NotAllowed` only, reset never refused,
  `hotkey_refusal` field and its text gone), `hotkeys::registered` (each key once, on its first
  action; all actions as they are where the desktop owns the keys), `actions_on` (a press runs
  every action on the key in table order); `event`/`window_key` return lists;
  `hotkeys.recording_screenshot` in crates/settings and its Hotkeys row.
- T063 `28b7b3d`: `Recorder::still` (a one-shot probe on the encoder's sink pad, the buffer
  converted on its own thread by `d3d12download`/`videoconvert` to RGB; None after 1 s; contract
  changed to `Option<Still>`); `screenshot::Image` (`Frame` or `Still`); `Inbox::flash`;
  `EventNotice::NotRecording` ("Not recording").
- T064 `f8bd8e0`: `icon::with_dot`/`recording_icons` (red disc cut out of the icon at the bottom
  right); `tray::create` takes the dotted icons, `Tray::set_recording`, `TrayEvent::Record` (both
  systems), menu Open, Record / Stop recording, Quit; `Stop(StopFrom::Tray)` drives it.
- T065 `26e9025`: crates/platform/src/taskbar.rs `set_taskbar_recording` (Windows
  `ITaskbarList3::SetOverlayIcon`, a red dot `HICON` made once; Linux no-op); text
  `taskbar`/"Recording" → "Gravando".
- T047, T050 `955d077`: Linux apps and capture (research R11 "Built"): the `pipewire` thread keeps
  `Stream/Output/Audio` nodes, clients and ports (`Graph`); `linux::apps::listed`, `Rule`,
  `wanted_links`, `icon_paths` (pure, tested on CachyOS); System and App each create a
  `capturax.system.<pid>.<n>` null sink, link the taken apps' ports to it at every flush and record
  its monitor; App is one part (decision changed, research R11 and T050 updated: the sink sums the
  app's nodes). Checked on CachyOS with the examples (acceptance.md).
- T067 `9a0dd9a`: README (Recording section, Linux plugins, `CAPTURAX_ENCODER`), AGENTS.md
  status, product.md Spec column (F48, F50, F51), roadmap #9.
- Results in measurements/acceptance.md "The batch without the maintainer".

## Done (2026-12-05, T055 run by the agent)

- Run alone by the agent with the maintainer's leave (away): the ezcap fed by the **CachyOS PC's
  HDMI** (mpv playing `~/capx/gta25.mkv`, 25 min of T033's GTA V recording, sound on its HDMI
  output), the Windows UI driven by scripts (Record key, media Play/Pause, mouse, screenshots).
  Tools and files in `target/t055/` (ignored): `run_sc6.ps1`, `run_long.ps1`, `tracks.py`
  (titles, levels, a 7.3 kHz tone's prominence per track), `vol.py`, `click.ps1`, `shot.ps1`,
  `volume-log.patch` (a scratch `[t055]` log line in `Recorder::set_volume`, built into
  `target/t055/capturax.exe` only, never committed), the test settings per check
  (`capturax.toml.c9`, `.c10`, `.c11`).
- Checks 9, 10, 11 pass (ten tries each), SC-001's long block passes (+0.1 ms median, ≤ +0.2 ms
  p95, no replaced frames, `tapdrop=0`); details in measurements/acceptance.md and latency.md.
  The long block's file for T061's check 13: `CapturaX 2026-12-05 01-40-53.mp4`, 973 307 748
  bytes (GTA footage through the card, not the PS5; accepted for SC-005).
- Discord was open but in no call (silent); the excluded app was a tone played by PowerShell.
- **Open question (new)**: an app playing through GStreamer's `wasapi2sink` is listed Playing
  and joins System, but its process-loopback stream is silent (a PowerShell `SoundPlayer` is
  captured). Not looked into; see acceptance.md "Open question".
- The maintainer listened to every track (microphone, game, Spotify: all right) and accepted
  T055; the CachyOS footage counts for SC-005. The Spotify was paused at the end; mpv on CachyOS stopped
  (the file stays for T056).

## Done (2026-12-05, T053b, T054, T053a)

- T053b (FR-016, FR-021): app/src/record_panel.rs `MIX_TRACK`, `system_track`, `source_track`
  (the recorder's numbers + 2, tested against `recorded_index`), `SourceRow.track`,
  `AudioRows.system_track`, `move_source`. record-panel.slint: the **Track** column (`TrackCell`,
  head "Track", "–" for System off), the fixed **Mix** row (`stack_2.svg`, "All sources
  together"), `Grip` (`grip_vertical.svg`): pressed and moved 4 px it drags, the row follows the
  pointer on the top fill and the others slide 140 ms to make room (`SourceList`: rows at
  `index × 62 px`, so source rows now have one height and their names elide instead of wrapping);
  Alt+Up/Alt+Down move the focused grip's source and the focus follows; locked while recording.
  The drop calls `Record.source-moved`, whose Rust handler moves the shown rows in the same call
  (`record_audio::move_shown_source`, tracks kept with the places) before the saved move
  (`AudioUi::Move`), so nothing jumps back. The grab hands: `Record.grip-cursor` joins main.slint's
  `pointer-cursor` (`max` with the bubbles'), reset when the panel closes. In a panel under 500 px
  (compact) the sliders are 64 px so the switch and remove buttons fit (they were cut off with the
  new column).
- T054 (FR-020): `RecordSheet.choose`, opened by System's apps button; audio-sheets.slint
  `SwitchItem` (tags **Own track** then the state, the switch; own track: off and disabled),
  `StateTag`, `AudioSheet.switches` (no full line; the field always enabled); the field and
  **Browse…** exclude instead of adding (`Record.app-excluded`; Browse's answer goes by the open
  sheet). Rust: `AppRow.in_system`, `set_in_system`, `exclude_app` (the key in `exclude`, the name
  saved with the known apps), `AudioUi::InSystem`, `ExcludedApp`.
- T053a (FR-018a): `record_panel::WindowAudio`, `window_audio` (System off, the window's app alone
  at 100 %, named as running, else saved, else by key; none for an unknown key),
  `audio_in_effect`, `edit_audio` (System and sources to the window's list; `exclude` and `apps`
  still saved). `Recordings.window_audio`; `App::recording_settings()` (the plan, the attach hook,
  the volume track numbers and the Audio rows read it), `drop_record_window()` (a device, a screen
  or the portal's cast; replaces the four `window = None`); `pick_record_window` makes the list,
  the same window again keeps it. data-model.md updated.
- pt-BR: Track "Faixa", Mix, "Todas as fontes juntas", "Mover {}", "Apps no áudio do sistema",
  "Os desligados ficam fora da gravação", "Faixa própria". Preview file: tracks, a long name, the
  Choose apps sheet in the cycle. Renders in `target/t053b/` (audio.png, choose.png).
- Tests: 6 new (tracks, move, switches, typed exclusion, window list and its edits, another
  window); fmt, clippy `-D warnings`, the workspace's tests green on Windows (825, 7 ignored).
- Found at the check (maintainer, 2026-12-05), fixed in T053b: with the list long enough to
  scroll, a grip's drag often became a scroll, and a grip sometimes stayed lit after the release.
  Slint's Flickable holds a press 100 ms (`FORWARD_DELAY`) and takes a vertical move in the first
  500 ms; switching its `interactive` during the press made it worse. The Audio list's Flickable
  now has `mouse-drag-pan-enabled: false` (the wheel and touch still scroll; a mouse drag no
  longer scrolls this list, other panels unchanged); the lifted row hides its hairline.
- Checked by hand on Windows (maintainer, 2026-12-05, release build): the drag with a scrolling
  list, the lifted row, Choose apps' switches, a window's own list (its app alone, edits not
  saved, another window from its app, a screen or device brings back the saved list).
  Not done: auto-scroll while dragging at the list's edge (offered; Alt+arrows or the wheel).

## Done before that (2026-12-04, T053, and the Audio list redesigned)

- Spec first (maintainer, 2026-12-04, mockup page "CapturaX Adicionar Fontes",
  https://claude.ai/artifact/ACy3m8cGXYUEmFZgoc4t5u): **+ Add**'s menu replaced by **+ Add
  device** and **+ Add app**, each opening a sheet over the panel (FR-017 rewritten: a click adds,
  a second click on a checked row takes the source out, no "In the list"/"Own track" tags there,
  the sheet stays open until **Done**, Escape closes the sheet only); the Add app sheet lists the
  known apps as Choose apps does (Playing, Open, Closed, tags in the `app state` context), with a
  field for an executable name or path, **Browse…** and **Add**; icons (FR-016): System
  `squares.svg`, inputs `microphone.svg` (no tile), apps their icon or a gray letter tile; FR-020's
  field takes a path too and a typed app joins Choose apps switched off; contracts/platform.md
  `pick_executable`, `executable_name`; T053, T054 rewritten, **T053b** new (Track column, fixed
  Mix row, drag to reorder with the app's grab hand, Alt+Up/Down), replacing decision D2 (no track
  numbers on screen).
- app/src/record_panel.rs: `AudioRows.inputs` (`InputRow`: every input, `listed`), `.apps`
  (`AppRow`: the known apps, `own_track`), `typed_app`, `add_app`, `remove_listed`, `initial` (the
  tile's letter); the watcher helpers lost their `dead_code` expects. Tests for each.
- app/src/app/record_audio.rs: the app watcher runs while the Record panel is open (its list
  remembers apps seen playing; a Closed app's icon looked up once per run); icons at 24 px; the
  sheets' rows; add or remove on a row click; typed and browsed apps (a path's `FileDescription`
  as the name). app.rs: `UserEvent::RecordApps`, the callbacks, Escape closes a sheet first.
- UI: app/ui/components/audio-sheets.slint (NEW: `AudioSheet`, its rows, `SourceIcon`,
  `LetterTile`, the executable field; T054 reuses the frame); record-panel.slint: System's icon
  and apps button (Choose apps does nothing until T054), the source rows' icons, `AddButton` ×2,
  `RecordSheet`, the sheet drawn over the footer with the panel's right corners; tag.slint `faint`
  kind (Closed).
- crates/platform: `files::pick_executable` (Windows `IFileOpenDialog` on `*.exe`; Linux the
  portal's chooser, any file, `choose_folder` generalized), `files::executable_name`.
- app/tests/i18n.rs now reads `@tr("context" => "text")` and `msgctxt` (keyed context EOT text):
  "Open" was already the verb "Abrir"; the app states use the `app state` context (build.rs
  comment updated). pt-BR: the new texts; "In the list", "Own track" and "Apps" not kept ("Own
  track" comes back with T054).
- Tests: fmt, clippy `-D warnings`, the workspace's tests green on Windows (819, 7 ignored).
  Previews rendered with `slint-viewer --screenshot` (`target/t053/`). Checked by hand on Windows
  (maintainer, 2026-12-04): icons, both sheets, add and remove by click, the tags in pt-BR
  ("Aberto"), a typed `notepad`, **Browse…** with a picked .exe, the 8-source limit, round
  corners, Escape.

## Done before that (2026-12-04, T052)

- Spec first: the recorder's parts moved from `Plan.system_parts` to `Track.parts` (an app's
  source comes in parts too on Windows: one per captured tree, a new one when it restarts); one
  follower per part in one tap thread per capture (the parts' packets are not aligned), not one
  shared follower; `platform::audio::SYSTEM_IN_PARTS` (Windows true; Linux System is one stream
  from its sink). research R10, data-model "Audio routing", contracts record.md and platform.md,
  tasks T052 updated.
- app/src/recording.rs: `Recorded::{System, Source}`, `recorded_sources` (System when on, then
  the whole list in order), `tracks` (System titled "System" at `system_volume`; `parts` from
  `Recorded::parts`), `recorded_index` (index + 1 with System), `system_index`, `system_exclude`
  (`exclude` then the App sources' keys, each once).
- app/src/sound/tap.rs: `RecordTap::start_parts`; the thread runs lanes (`Lanes`, `Out`): a
  follower and a `Track` per part, the track starting at the part's first sample
  (`Track::starting`), filled with silence like a single tap; `TapSender::push_part` and
  `part_removed` (the queued packets are pushed first, later ones dropped). app/src/sound.rs:
  `record_apps(target, input, zero, parts)` opens a `Capture` of its own (not the hub's;
  `InputHub::reserve_tap` numbers it); `PartRemoved` goes straight to the tap from the part's
  thread; other events as `UserEvent::AppsCapture`; an error leaves the track silent; closes are
  waited for only at quit. app/src/app/recorder.rs attaches System, inputs and apps in track
  order; System's volume reaches the recorder while recording (record_audio.rs).
- Tests: tracks and index mapping, exclusions, a two-part tap; ignored
  `an_app_capture_records_its_parts` (Windows, real: `cargo test -p capturax an_app_capture --
  --ignored --nocapture`, an inaudible −80 dBFS `gst-launch-1.0` tone started outside the test's
  tree, since CapturaX's own tree is never captured). Run 2026-12-04: parts 1346–3218 ms and
  3798–5200 ms, the track and the mix continuous to 6.12 s, sound inside the parts, silence
  outside. fmt, clippy `-D warnings`, the workspace's tests green on Windows (814, 7 ignored).
- Not done here: the panel's apps button, the Apps group of **+ Add** and Choose apps (T053,
  T054); a check of the whole app recording System (T055).

## Done before that (2026-12-04, T051)

- Built in crates/record/src/pipeline.rs: `Plan.system_parts` (the first source is System summed
  from parts). System's input is then its own `audiomixer` (latency 200 ms, as the Mix) fed by a
  live `audiotestsrc wave=silence` (10 ms buffers), so the track runs with no part; its output
  goes into System's `volume ! tee` as before. `AudioInput::add_part(id)` links a new `appsrc` into
  a requested mixer pad and syncs its state; `push_part(id, samples, pts)` (new, added to the
  contract: the platform's `on_samples` names the part) pushes as `push`; `remove_part(id)` sends
  the part's EOS and keeps it until its mixer pad `is_eos()` (the aggregator takes the EOS only
  after every buffer before it), then sets it to Null, releases the pad and removes it; drained
  parts are reaped on each later add or remove (the last ones go with the pipeline). `push` on a
  parts input and the part calls on a single input are ignored; an id in use or a call after
  `stop()` is ignored; `stop()` ends every live part and the silence. The app's plan sets
  `system_parts: false` until T052.
- Test `system_parts_join_and_leave_while_recording` (6 s, 360p30): part 1 sounds 1–3 s, removed
  and part 2 added at 3 s (its reap tried while part 1 still drains), part 2 sounds 3.5–5 s. Mix
  and System are continuous (all samples, end at 6 s); per 100 ms window loud (0.21) inside a
  part, silent elsewhere, the edges sharp; part 1's last window (2.9 s) kept. A temporary print
  showed part 1's pad released at the next call. fmt, clippy `-D warnings`, the workspace's tests
  green on Windows (812, 6 ignored).

## Done before that (2026-12-04, T049)

- Built: crates/platform/src/windows/audio/loopback.rs (`Loopback`): `Capture::open` with
  `System { exclude }` or `App(key)` starts an `audio-apps` manager thread (the app watcher's
  `Sessions`, now `pub(crate)` with `with_wake`: `OnSessionCreated` wakes it at once; endpoints every
  2 s, session states every 500 ms, the process table when the sessions' processes change or a
  stream ended) and one `audio-app` thread per process `plan` picks (MMCSS, include-tree process
  loopback, 48 kHz stereo f32 asked with `AUTOCONVERTPCM`, falling back to plain float and i16;
  QPC capture times). `Opened` first, then `PartAdded(n)` once a stream delivers and
  `PartRemoved(n)` when its process exits (a `SYNCHRONIZE` handle checked each wake), its session
  expires or it leaves the plan; part ids never reused; `close()` removes none, `Closed` after every
  stream thread ended. A stream that fails is not retried while its process stays planned.
- `plan` (pure, the old app's `plan_captures`): each session's process through the highest of its
  same-executable ancestors whose tree holds nothing forbidden (CapturaX's tree; for System the
  excluded keys), nested picks dropped. So an app that started CapturaX (VS Code's terminal) is
  captured through its children only. `ProcessTable::ancestors` (new).
- `Capture` holds `Inner` (`Input`, `Apps`, `Refused`); Linux `Loopback` is an empty enum that
  refuses with `Unsupported` (T050). Contract updated (part order and close).
- Tests: 5 for `plan`, `ancestors`, and a Windows open/close of System and App; fmt, clippy `-D
  warnings`, the workspace's tests green on Windows (811, 6 ignored).
- Real run (`cargo run --release -p capturax-platform --example loopback`, new; `target/t049/run.sh`,
  a −80 dBFS `gst-launch-1.0` tone from 2 s, killed at 5 s; maintainer allowed): System opened 10
  parts in 35 ms; the tone's part added ≈ 115–130 ms after the launch (gst's own start
  included), its sound captured ≈ 95 ms after that, removed 115–140 ms after the kill; with
  `--exclude gst-launch-1.0` no part for it; `app gst-launch-1.0` alone the same. `Closed` 2–13 ms
  after close; capture times 3–12 ms old when delivered.
- Seen: the maintainer's own CapturaX (preview of the ezcap) was the only app sounding; in the app
  it is the own process, left out. Voicemeeter (`voicemeeter8x64`) has a Playing session but its
  loopback is silent here: no doubled mix with this setup (a router app that renders through
  WASAPI shared would double System; the user would exclude it).

## Done before that (2026-12-04, T048)

- Decision (maintainer, 2026-12-04): **no app is excluded by default**; the user switches apps
  off in Choose apps and the choice is remembered. Spec FR-016, FR-019, story 3, research R13,
  data-model, contracts/settings-file.md rule 5, quickstart check 9, T048, T053 and product.md
  F16 updated before the code. crates/settings `DEFAULT_EXCLUDE` removed: a missing `exclude` is
  empty. (It came up because R13's Linux extras, `vesktop` and Discord's Flatpak, would have
  needed a `cfg` in crates/settings, which `platform_boundary` forbids.) The System line has no
  text while System is on and nothing is excluded (FR-016; T053 shows it). A settings file
  written before keeps its `exclude = ["discord"]`.
- Built in app/src/record_panel.rs: `KnownState` (Playing, Open, Closed), `KnownApp`,
  `remember_playing` (apps playing now saved in `recording.apps`, a changed name updated, true
  when the settings must be saved; for T053's watcher hookup) and `known_apps` (running apps,
  then as Closed the saved apps, the App sources and the excluded keys that are not running,
  named by the saved or source name else the key with a capital; ordered state, name ignoring
  case, key; a Closed app's icon from a closure the caller passes, `platform::apps::app_icon`
  with a cache). Unwired: `expect(dead_code)` until T053/T054.
- Tests: 5 new, 2 changed for the empty default; fmt, clippy `-D warnings`, the workspace's tests
  green on Windows (805, 6 ignored).

## Done before that (2026-12-04, T046)

- Built (commit `0478ea3`): crates/platform/src/apps.rs (`App`, `AppState`, `AppWatcher::start`,
  `app_icon`), crates/platform/src/windows/apps.rs, and a Linux stub (crates/platform/src/linux/
  apps.rs: one empty report; T047 fills it). Windows: the audio sessions of every active render
  endpoint plus the processes of the listed windows (`capture::window_processes`, new), each
  mapped to the top-most ancestor with the same executable (`app_root` over `ProcessTable`,
  Toolhelp32), keyed by `app_key`; **Playing** when a session is active, **Open** otherwise;
  CapturaX's own tree, the system sounds, multi-process sessions and `applicationframehost` left
  out. Names from the executable's `FileDescription` ("Google Chrome"), else the key with a
  capital; icons from T041's 64 px executable cache (now `pub(crate)`); `app_icon` of a Closed
  app: a path seen this run, else `App Paths` (HKCU then HKLM, `registry::read_string_in`, new).
- Changed from the task text (research R13 and T046 updated before the code): 64 px icons through
  the window cards' cache instead of `SHGetFileInfoW` 32 px; sessions polled, not only notified:
  the first version listed every session each 500 ms and cost about 16 ms CPU per second (16
  endpoints with Voicemeeter: 7 ms per listing, plus a 13 ms Toolhelp snapshot every 2 s). Now
  the sessions are listed again only on `OnSessionCreated` or a new endpoint list, a tick asks
  only the kept sessions' `GetState`, and the process table is read when the processes in view
  change: about 0.5 ms CPU per second (release, 30 s).
- Tests: 6 new (the ancestor walk, cycles, merging and Playing winning, left-out processes, trees,
  names); fmt, clippy `-D warnings`, the workspace's tests green on Windows (800, 6 ignored). Real
  run with `cargo run -p capturax-platform --example apps [seconds]` (new): 16 apps with names and
  icons; a silent `gst-launch-1.0 audiotestsrc volume=0 ! wasapi2sink` appeared Playing 0.6 s after
  its start and left when killed.
- Seen in that run, for T048/T054 to weigh: helpers with their own executable are their own apps
  (`steamwebhelper`, `msedgewebview2`); packaged apps may have no icon and a raw name
  (`whatsapp.root`, "WhatsApp.Root"); some descriptions are long ("VB-AUDIO Virtual Audio Device
  Mixing Console Application"); an exe without a description or icon shows its key ("Capturax",
  the release build running at the time, no icon).

## Done before that (2026-12-04, T044)

- Checks 5, 6, 6a and 7 on Windows, SC-001 while recording a 1080p60 screen and SC-002's 30 min
  of a screen: all pass, in measurements/acceptance.md and latency.md. HDR not checked (no HDR
  screen). SC-007's ten tries waived by the maintainer (one full run plus T041's).
- Bug found and fixed (folded into `6da53d9` "record screens, windows and portal casts",
  validated by the maintainer): a screen switched back on is listed before it can be captured, the
  reopen failed and was never retried (app/src/app/screen_source.rs `screen_gone`, the missing
  monitor's arm: close the failed session, poll again in 1 s). Rechecked with the Samsung's
  button: back 1.1 s after the first failure. fmt, clippy, tests green (794, 6 ignored).
- Decisions (maintainer, 2026-12-04): long timed runs hold the PC, so they are short (SC-001 at
  5 min per run), scripted by the agent and batched: spec SC-001's method, quickstart's **long
  block**, T055 runs it (one 10-minute recording, the PS5 playing a gameplay video) and T061's
  check 13 (SC-005) reuses its file. Split every manual task into a short attended part (what
  needs the maintainer's hands or eyes) and an unattended scripted part. When a step needs the
  maintainer at a given moment, cue it with beeps from the script (1 beep: do it; 2: undo it).
- Tools in `target/t044/` (ignored): `ddc.ps1` (DDC/CI monitor power; Windows keeps a screen in
  standby, so it does not make a screen leave), `run_d.ps1` (timed block with the Record key).
  The Philips and the ARZOPA have no power button; the Samsung C24FG7x leaves Windows when
  switched off.

## Done before that (2026-12-04, T043a)

- Built: the Tabler `player_play`, `player_stop` (filled style, as the mockup), `eye`, `eye_off`
  icons (LICENSE note updated). `RecordButtons` (record-panel.slint): the 44 px icon buttons
  shared by the footer and the popover (Start on the accent, grayed with "Starting…" while
  starting; View/Back with `eye`/`eye_off`, toggled soft accent; Stop on red; Start and Stop name
  the Record key, "Start ({})", "Stop ({})", pt-BR added). The footer is 72 px high (was 64).
  The new app/ui/components/record-button.slint (`RecordButton`): the dock's button with its
  popover to the left, the volume popover's pattern (slider-button.slint): 300 ms rest, 400 ms
  close, gap kept, right press, touch hold 500 ms pinned with a tap outside closing, button
  tooltip hidden while open, `active` = chrome shown and no panel open, no focus; `open` keeps
  the chrome engaged. Its Start is `Record.start()`, which runs `start_recording` as the Record
  key does (no Rust change). `IconButton.fill` (the `filled` chip's color: raised in the popover).
  `ActionButton.danger` removed (the footer's Stop was its only user). Preview file updated
  (RecordButton, Starting and Viewing switches).
- Tests: fmt, clippy `-D warnings`, the workspace's tests green on Windows (794, 6 ignored);
  states rendered with `slint-viewer --screenshot` (`target/t043a/`; surfaces do not draw there).
- Checked by hand on Windows (maintainer, 2026-12-04): hover, sweep, gap, right press, start from
  the popover, Starting, view and back, only Stop for the preview's device, the panel closing
  the popover, the footer's buttons and Tab, the chrome kept over the popover. Touch not checked
  (no touch screen): code only.

## Done before that (2026-12-04, T043, and the record button popover in the spec)

- Spec change before T043 (maintainer, commit `0a91fb5`): the dock's Record button gets a hover
  popover with the footer's buttons (FR-001a), and the footer and the popover use 44 px icon
  buttons (`player_play`, `eye` / `eye_off`, `player_stop`; FR-003). That is the new **T043a**;
  T043's footer still has the text buttons. Mockup:
  https://claude.ai/artifact/SYUhrk6M26sXEBXhtp7NtM. The fade between a panel's content and its
  footer went to the roadmap's UI review (#17).
- Built: `Taps::add_through` (elements between a tap's queue and its appsink) and
  `ScreenSession::view(on_frame)` (crates/capture/src/screen.rs): a depth-1 tap through
  `d3d12download` on Windows, frames copied into pooled NV12 `capture::Frame`s, limited range,
  with the session's number. The hub's `set_viewed(device, on)` (app/src/sources.rs): a viewed
  session presents without the preview, also after a reopen. The new app/src/app/view.rs:
  `toggle_view`, `end_view`, `view_changed`, `Viewed` / `Shows`; the video thread takes the viewed
  session (`Inbox::set_session`), the preview's feed kept in `App::preview_feed`
  (`set_preview_feed`, used by the preview's open and close and the test video) and given back at
  the end. The view ends by **Back to preview**, at the recording's end (`show_recording`) and
  when the source is released. A minimized window shows "Window minimized" and a missing device
  or screen the disconnected title, both with "Recording continues" and no action
  (`ui::viewed_message`, state ids `window-minimized`, `viewed-disconnected`); a screen's reopen
  and a device's back give the new session. The toolbar shows the viewed name and mode
  (`viewed-source`, `viewed-mode`) with Device, Mode and Color range disabled (Audio stays: the
  sound is the preview's); the bubbles show the viewed source. The button hides when the held
  device is the one the toolbar shows (`Preview::shown_device`, now public, so also while the
  preview's device is disconnected). pt-BR: "Back to preview", "Window minimized".
- Tests: the view's frames in both memories beside the recording's tap, the hub's viewed mark,
  `Viewed`'s feed and mode; fmt, clippy, the workspace's tests green on Windows.
- Checked by hand on Windows (maintainer, 2026-12-04, log in `target/release/capturax.log`): a
  screen viewed and back twice; a window viewed, minimized and restored, Stop while viewing
  returned to the preview; the C920 recorded, unplugged and plugged again while viewed (session 5
  shown again); the ezcap recorded with the C920 in the preview, viewed and back. That run showed
  the button while the preview's own device (the C920) was disconnected; fixed with
  `shown_device` after the run.

## Done before that (2026-12-04, T042; its Linux GUI run deferred)

- Decided by the maintainer (spec Clarifications 2026-12-04, FR-010, research R9): with a saved
  token, the first time the tab shows in a run the app restores the source by it to show the
  card (a stale token shows the picker; cancel leaves the tab on **Choose**); the image is kept
  for the run.
- Built: the new app/src/app/record_portal.rs (`Portal`, `OpenCast`, `CastUi`): **Choose** /
  **Change** open the picker (`ScreenCast::start(None)`), `Started` saves the token and makes it
  the source; the card's image from a short `ScreenSession` on the cast at the box's pixels
  (`record_panel::cast_image_size`, 220 px × scale), closed after its first frame
  (`capture::screen::still_of`, new, tested; `UserEvent::CastImage`); the tab keeps the portal
  session while it shows, closes it (and an open picker) when it stops showing; a click on the
  card makes it the source again; the portal's `Closed` drops the card. Start takes the tab's
  session (`take_panel_cast`, screen_source.rs `stream_from`); a recording that ends hands it back
  while the tab shows (`HeldScreen::close` returns it unless the portal closed it,
  `give_back_cast`). Start with the portal source and no token shows the panel on the tab
  (`show_cast_tab`, FR-035) instead of refusing. Events are routed by serial/number
  (`panel_cast`, `cast_shot`). record-panel.slint: `RecordCast`, `CastCard`, `cast-tab`,
  `cast-available`, `casting`, `cast-choose`, `cast-picked`, `Cards.cast-image`, the tab's three
  states (Choose with the line "The system shows the screens and windows.", the card with
  **Change**, the unavailable state) and `wanted-tab` (Rust can set the tab after a click replaced
  the binding). pt-BR texts added; "Change" reuses the existing "Alterar" (no context in the
  catalog; the mockup said "Trocar").
- Tests: 3 new (`still_of`, `initial_cast_tab`, `cast_image_size`); fmt, clippy `-D warnings`,
  the workspace's tests green on Windows (790, 6 ignored) and CachyOS (784, 6 ignored).
- **The run on CachyOS is deferred to the end** (maintainer, 2026-12-04): the CachyOS PC has no
  display connected (its HDMI goes into the ezcap, which stays in the Windows PC; every DRM
  output `disconnected`, KWin "no outputs"), so the picker and the panel cannot be run now. Every
  Linux GUI check joins the final Linux block ("Next step" item 3); a fix it finds is folded into
  T042's commit if the branch is still unmerged. The release build there is T042's; its settings
  were backed up to `~/capx/capturax.toml.bak-t042` (no `[recording]` section: device source, no
  token).
- The deferred run (ydotool, `~/capx/t042/`): the tab on Choose;
  Choose → picker → a screen → card with image, chosen; Start/Stop (Start takes the tab's
  session: no second `portal session` in the log, the card stays); Change → cancel keeps the
  card; Change → a window → card "Window" with its size; a device then a click on the card; close
  the window shared (card back to Choose); restart → the tab restores by token; the Record
  hotkey with no token shows the tab; KDE's indicator stop.

## Done before that (2026-12-04, T041)

- T041: the Record panel's **Screens** and **Windows** tabs (Windows; `card-tabs` false on Linux).
  app/src/record_panel.rs: `SourceTab`, `initial_tab`, `ScreenCard`/`screen_cards`,
  `WindowCard`/`window_cards`, `keep_places` (cards keep their places as the lists refresh),
  `by_place`, `thumbnail_items` (minimized windows left out), `shown_tab`, and the image helpers
  `shrink_icon`, `image_radius`, `round_corners`; `device_rows` takes `window_picked`. The new
  app/src/app/record_cards.rs: lists read on a "source-list" thread while their tab shows
  (windows 2 s, screens 3 s), `Thumbnails` started lazily and given only the shown tab's items
  (empty otherwise), picks refused unless idle (a screen saved as `source = "screen"`; a window in
  `Recordings.window`, `source = "device"` saved), the **Title bar** switch
  (`recording.title_bar`). `Thumbnail`/`Thumbnails` exist in every build (Linux: a no-op).
- Asked by the maintainer at the check (spec, research R7 and contract updated): the size on its
  own line, the tags under it (the line overflowed; to revisit in the UI review); window icons
  taken from the executable at 64 px (`SHDefExtractIconW`, cached per path; not for
  `ApplicationFrameHost`), shrunk by averaging to the exact pixels shown (18 and 40 px × scale):
  32 px icons looked pixelated and blurred; preview images get round corners in their pixels
  (Slint's software renderer does not clip images to a rounded box), the radius from the card's
  image width (`Record.card-image-width`).
- Bug found at the check (Start on a minimized Explorer window hung in "starting", panel locked):
  the capture of a minimized window is its 146×28 caption and gives no frame, so the session was
  reopened at 146×28 and the encoder never gave a first frame. Fixed in T040's commit: no resize
  while the window is minimized, and with no frame at attach the recorder gets one black frame
  (`Recorder::push_blank`, `videotestsrc` in the input's caps, uploaded for D3D12) that the
  feeder repeats until the window is restored (FR-013, maintainer). In T041's commit, decided at
  the check: a start with no first frame within 5 s fails (`START_LIMIT`, `Tick` in `Starting`,
  "Recording not started", FR-028), and **Start** reads "Starting…", grayed and not clickable,
  while the source opens or the first frame is awaited (FR-003; `ActionButton.enabled`).
- Decided at the check, not built: a window's own sound (FR-018a, US3 #8, task **T053a** after
  T053): choosing a window turns System off and makes the window's app the only source, unsaved;
  another window resets it, a screen or device brings back the saved list.
- Checked by hand on Windows (maintainer, release build): the 5 screens' cards and images, window
  icons, a minimized window, cards keeping their places, picks moving the check, the panel
  reopening on Screens; window recordings with and without the title bar; minimized windows
  starting black and showing once restored; "Starting…". The log and the files matched.
- Tests: fmt, clippy `-D warnings`, the workspace's tests green on Windows (787, 6 ignored).
  CachyOS (the clone reset to the T041 docs commit, clean): fmt, clippy and tests green (781,
  6 ignored).
- Next: T042 (Linux **Screen or window** tab), then T043.

## Done before that (2026-12-03, T040)

- T040: the new app/src/app/screen_source.rs (`HeldScreen`), the source-attach hook for a
  screen, a window and the portal's cast. app/src/recording.rs `video_choice` (pure, tested): the
  window picked in this run (`Recordings.window`, an `HWND`, set by T041, never saved) first, gone
  → "No source to record"; else `source = "screen"`: on Linux with a portal the portal, on Windows
  the screen whose path is `recording.screen`, not listed → the device (FR-014); else the device.
  `window_fps`: a window records at the refresh of the screen holding it (new
  `platform::capture::Window.screen`, `MonitorFromWindow` nearest; contract and data-model
  updated). `Cast::raw_fd()` (every build, -1 on Windows: the app has no platform conditions).
  `sources::Hub::next_number` is public: screen sessions and casts take numbers from it.
- Start waits for the source (as for a device): the portal's answer (no limit: the picker may
  show), `Playing` (5 s, else refused "No source to record"), then the first frame (1 s, then
  starts without one: a static window). The session opens at the listed size; when `Playing`
  reports another size (a window with its title bar, a portal window) it opens again once at that
  size, so the plan has the source's own size. The tap (depth 2) exists from the open and pushes
  into the recorder's video once attached. Precise timers held while a screen is held (R7).
- While recording: a window polled every 250 ms (`window_state`; minimized is logged and kept
  for T043, the feeder repeats; gone → `WindowClosed`), a session `Lost`/`Error` → window:
  `WindowClosed`, portal: `SharingStopped`, screen: `SourceMissing`, the session closed, the
  screen list read every 1 s and the screen opened again with its new `HMONITOR`, its first frame
  → `SourceBack`. The portal's `Closed` → `SharingStopped`. Linux without a token: Start is
  refused "No source to record" (its **Choose source** opens the panel; the picker and FR-035's
  "shows the panel" are T042's). A cast token returned at `Started` is saved.
- The Audio list's inputs moved from `HeldDevice` to `Recordings.inputs`: they record whatever the
  video source. `[record]` `src` is `screen`, `window` or `portal`; `tapdrop` from either tap.
- Tests: 7 new (`video_choice`, `window_fps`, `Handed`, `Target::same`); fmt, clippy `-D
  warnings`, the workspace's tests green on Windows (774, 6 ignored) and CachyOS (768, 6 ignored).
- Run on CachyOS (the agent, ydotool; `source = "screen"`, T037's token, settings restored after):
  Start → token restored in 16 ms, `Playing` 34 ms, first frame 60 ms after Start; `[record]
  src=portal 1920x1080@60 tapdrop=0` (repeats: a static screen sends frames only on change);
  files at exactly 60 fps with the cursor. KDE's red sharing dot in the tray has **Finalizar**:
  it ended the recording with "Sharing stopped" (pipewiresrc's "target not found" came first),
  file finished and copied, notice "… · Compartilhamento encerrado" (research R9 said Plasma 6.8
  had no indicator: it shows while a stream runs). A second Start with the same token, then
  **Parar**: saved, no reason. Files and screenshots in `~/capx/t040/` there.
- Found on CachyOS, not T040: the log says "hotkeys: record has no key": KDE's GlobalShortcuts
  portal gave the Record shortcut (added after the screenshot's) no trigger. T031's Linux half:
  look at it with the Linux run (the user may need to set it in System Settings → Shortcuts).
- Run on Windows (maintainer allowed, their CapturaX closed): `recording.screen` set by hand to
  the 27G2G4's path (a TOML literal string), the Record hotkey by `target/t033/hotkey.ps1`:
  `Playing` 48 ms, first frame 218 ms after the press; `[record] src=screen 1920x1080@144
  pushed=729/735 repeated=0 tapdrop=0` with the ezcap's input as a track (the inputs record with
  a screen); stopped by the hotkey, saved and copied; the file 11.1 s, 1920×1080 at 144 fps, Mix
  and the input's track (gst-discoverer). Settings restored; the file in `target/t040/`.
- Not checked by hand yet: the screen leaving and coming back (T044), windows (no way to pick
  one until T041; check with T041).
- Next: T041 (Screens and Windows tabs, Windows), then T042 (Linux tab), T043.

## Done before that (2026-12-03, T039)

- T039: app/src/recording.rs `screen_video(width, height, fps, memory)` → `SourceVideo` (native
  size rounded down to even, at least 2; the refresh, `FALLBACK_FPS` 60 when the source gives 0;
  NV12, limited range: what the screen session hands over). `ShownName` (`Given`,
  `ScreenNumber(n)`, `Screen`, `Window`): the UI translates "Screen {}", "Screen", "Window" in
  Slint (T041, T042 add them to the catalog). `screen_names(&[Screen])` (model, or "Screen N" when
  empty or shared; N among all screens sorted by `(left, top)`, i.e. left to right, then top to
  bottom), `window_name` (title), `cast_name(kind, name)` (takes the kind and name, not a `Cast`,
  whose `fd` exists only on Linux). Not wired (T040, T041, T042: `expect(dead_code)`).
- Tests: 8 new; fmt, clippy `-D warnings`, the workspace's tests green on Windows (767, 6
  ignored). `crates/record/tests/pipeline.rs thirty_seconds_of_1080p30_with_two_sources` failed
  once with the whole workspace in parallel (900 pushed expected) and passes alone: load, not
  T039; watch it.
## Done before that (2026-12-03, T038)

- T038: crates/capture/src/screen.rs `ScreenSource::Portal { fd: i32, node }` (in every build:
  `crates/capture` has no platform conditions, constitution IV; the boundary test caught a first
  `cfg(target_os)`; contracts/record.md updated from `RawFd`): `pipewiresrc fd path
  always-copy=true provide-clock=false ! capsfilter pixel-aspect-ratio=1/1 ! videoconvert !
  videoscale add-borders=true ! NV12 limited` in system memory, no rate forced. `Playing`'s rate
  from `framerate`, else `max-framerate` (pure `source_fps`, tested). An error after frames is
  `Lost` for the portal as for a screen. A size change restarts the source element
  (`restart_source`, see below). Elsewhere `Error("the GStreamer element pipewiresrc is
  missing")`, tested.
- Found on CachyOS and handled (research R9 "The screen session"): `pipewiresrc` settled on a
  1:2147483647 pixel aspect, so windows were stretched without bars (pinned to 1:1); after a
  window resize `pipewiresrc` (PipeWire 1.6.10) dequeues frames seconds late (also in plain
  `gst-launch`, with any app; no property helps), so the source restarts on a new size (12–16 ms,
  2 frames repeated for two resizes).
- Tests: the screen tests run for both memories (system memory everywhere, D3D12 on Windows; the
  size change checks one restart in system memory, none in D3D12). fmt, clippy and the
  workspace's tests green on Windows (759, 6 ignored) and CachyOS (753, 6 ignored).
- Run on CachyOS over SSH with `crates/record/examples/screen_record.rs … portal [<token>]` (new
  mode; the example now builds on both systems): the screen by T037's token
  `nG5L4M_av4pUZqt0LwhQZA` (still valid, comes back unchanged) with NVENC and x264, 60 fps, no
  repeat, first frame ≈ 45 ms after open, limited range, cursor; `vkcube`/mpv windows by the
  picker ("allow next time" unchecked, so no new KDE permission) with bars, resized twice, closed
  (`Closed`). Scratch in `~/capx/t038/` there (runs, frames, files).
- For T040: keep the `Cast` (its fd) open for the whole session (each restart duplicates it
  again); open the session at the plan's size (a window's size comes only in `Playing`: the plan
  needs it before Start, T039/T042's card can take it from the stream).

## Done before that (2026-12-03, T037)

- T037: crates/platform/src/screencast.rs (`ScreenCast`, `Cast`, `CastKind`, `CastEvent` as
  contracts/platform.md; pure, tested: `selection` (types masked by what the portal offers,
  `cursor_mode` embedded from version 2, `persist_mode` 2 and the token from version 4, an empty
  token none), `kind_of`, `size_of`; Windows: `available()` false, `start` reports `Unavailable`
  at once, tested). crates/platform/src/linux/screencast.rs: per cast a bus connection of its own
  and a `screencast` thread (app id registered, `CreateSession`, `SelectSources`, `Start`,
  `OpenPipeWireRemote`, then the session's `Closed`); `close()` closes the session and the
  connection, which ends the thread; no event after close. A token the portal refuses
  (`InvalidArgument`) is dropped and the picker shown. crates/platform/src/linux/portal.rs: the
  portal names, `register`, `sender`, `request_path`, now shared with the hotkeys portal
  (refactor only). Not wired into the app (T040, T042).
- Checked on CachyOS over SSH with the new example `crates/platform/examples/screencast.rs`
  (`--token`, `--gst`, `--hold`, `--wait`): picker ("CapturaX"), screen picked → node,
  `Monitor`, 1920×1080, token; `--gst` read 60 frames from the fd with `pipewiresrc` (a static
  screen sends frames only when it changes); token restore skips the picker (12 ms, same token
  back); a Dolphin window → `Window` with no size (0×0: T038 must take the size from the caps);
  closing that window → `Closed`; Esc → `Cancelled`; close with the picker open removes it;
  malformed and unknown tokens show the picker; the worker thread gone after every close. Plasma
  6.8 has no sharing indicator to stop from (only Do Not Disturb), so "the system's stop" was
  checked by closing the shared window. Findings in research R9. KDE now remembers two CapturaX
  screen-share permissions (the screen and a Dolphin window; System Settings → Application
  Permissions can revoke them).
- fmt, clippy and the workspace's tests green on Windows (757, 6 ignored) and on CachyOS (751,
  6 ignored: the first Linux build of T034–T036, clean).

## Done before that (2026-12-03, T036)

- T036: crates/capture/src/screen.rs `ScreenSession` (`d3d12screencapturesrc` WGC, no border,
  cursor, `tonemap=reinhard`, `monitor-handle` or `window-handle` with `client`/`default`, then
  `d3d12convert add-borders=true` into `output_caps`: NV12, D3D12 memory, fixed size, square
  pixels, limited range). Events: `Playing` once (the source's size and rate), `Lost` (EOS, or an
  error of a screen that gave frames), `Error`; none after `close()`. `open` takes a `session`
  number (contract updated). The tap code moved from session.rs to the new tap.rs (`Taps`), shared
  by both sessions, unchanged. `colorimetry()` moved from record to `capture::frame`.
  crates/record: `Plan.input_memory` (`System`, `D3d12`); D3D12 goes straight into an encoder
  whose sink template has `memory:D3D12Memory` (NVENC, `d3d12h264enc`), else through
  `d3d12download ! videoconvert ! caps`; no balance for D3D12 (`set_input_range` does nothing);
  input caps say `interlace-mode=progressive` (`d3d12h264enc` refused them without). The app's
  `SourceVideo.memory` is `System` until T040.
- Tests: screen.rs (a test source uploaded to D3D12: bars and 16/235 levels, a size change keeps
  the size with new bars, EOS → `Lost`, nothing after close; they pass without D3D12 elements);
  crates/record/tests/pipeline.rs D3D12 frames from another pipeline through x264 (download), and
  ignored NVENC and `d3d12h264enc` (direct): all pass here. fmt, clippy, the workspace's tests
  (751, 6 ignored) green on Windows; Linux build not run (run it with T037).
- Run on Windows (maintainer allowed): `crates/record/examples/screen_record.rs` (new; screen by
  model or window by title or `hwnd:<n>`, timing histograms), driven by `target/t036/drive*.ps1`.
  27G2G4 at 144 Hz with NVENC and x264, Character Map client area (minimized, restored, closed →
  `Lost` and the recording stopped), Character Map with its title bar, CS2's window 1080p:
  files and frames right (`target/t036/frames/`), cursor shown, no border, no title bar in
  client mode. Findings in research R7 (Pacing, Static windows): without 1 ms timers a 144 Hz
  screen comes in pairs (the example now holds `platform::precise_timers()`, as the app does;
  then 1288 pushed, 3 repeated, 4 dropped); a static window gives frames only when it repaints
  (first frame 3.9 s, once 16 s).
- Not done by hand: a window resized while recording (the test window was not found twice;
  covered by the size-change test) and a screen leaving (T044's checks).
- For T040: open the screen session and wait for its first frame (with a short limit: a static
  window may give none for seconds) **before** `Recorder::start`, else the file starts with
  seconds of nothing (the example's files start ≈ 2 s before their first frame).

## Done before that (2026-12-03, T035)

- T035: crates/platform/src/capture.rs `Thumbnail`, `Thumbnails::start/set` (Windows only, as
  the task says; Linux has no type) and pure, tested `due_items` (new items at once, the rest
  every 2 s), `thumbnail_size` (at most 320 wide, aspect kept), `shrink_bgra` (box average to
  opaque RGBA). crates/platform/src/windows/thumbnails.rs: a scheduler thread and 4 capture
  threads, each with its own D3D11 device (created on its first job); one WGC frame per item
  (free-threaded one-buffer pool, `FrameArrived`, no border, no cursor, 500 ms timeout), copied
  to a staging texture and shrunk on the CPU. A screen is found by its path in `screens()` each
  round; minimized and closed windows are skipped before capturing (they give no frame and held
  a thread for the whole timeout). An empty list stops capturing; drop stops the scheduler
  (threads not joined). The audio module's `Com` guard is now `pub(crate)` and reused.
- Run on Windows (the maintainer allowed it): `cargo run --release -p capturax-platform
  --example thumbnails -- target/t035` (new example; 5 s of every screen and window, then an
  empty list). 10 of 19 items gave images (the 9 others minimized), first images at 216–270 ms
  (SC-008 < 1 s; before the minimized skip two screens came after 1 s), then every 2 s, nothing
  after the empty list. CS2 (DirectX) and covered windows show right, no cursor or border. A
  window's image is the whole window (title bar included). PNGs in `target/t035/` (ignored).
- fmt, clippy and the workspace's tests (746) green on Windows; Linux build not run (nothing
  of T035 compiles there, but run it with T037).

## Done before that (2026-12-03, T034)

- T034: crates/platform/src/capture.rs (`Screen`, `Window`, `Rgba`, `WindowState`, `screens()`,
  `windows()`, `window_state()`; pure and tested: `is_listed` (the window filter over
  `WindowTraits`), `app_key` (R13), `refresh_hz`, `unblend`), Windows in
  crates/platform/src/windows/capture.rs, Linux empty lists in crates/platform/src/linux/capture.rs.
  Icons are drawn with `DrawIconEx` over black and over white and unblended to straight RGBA
  (every icon kind, alpha kept). A window's size is its client area; a minimized one's the restored
  whole window (`rcNormalPosition`). Not wired into the app (T040, T041).
- Run on Windows: `cargo run -p capturax-platform --example capture_list -- icons.png` (a new
  example; prints both lists and saves an icon sheet). The 5 monitors with model, desktop
  position, 1080p, 144/60 Hz, `HMONITOR`; 14 windows (no Program Manager, no hidden or tool
  windows), minimized ones flagged, every icon right with its transparency; screens in 0.6 ms,
  windows in 12 ms. Store apps keep their executable's key (`whatsapp.root`).
- fmt, clippy and the workspace's tests green on Windows; the Linux build (the stub and the
  `dead_code` allowances) not run on CachyOS yet: do it with the next Linux task (T037).

## Done before that (2026-12-03, T032a)

- The cause, from `mp4mux`'s log: `avenc_aac` stamps its priming packet (1024 samples) with the
  first input's time; x264's `veryfast` preset turns on 3 B-frames (the property's default 0
  is overridden by the preset), the first frame comes with DTS −33.3 ms and `mp4mux` moves the
  video forward by it. The fragmented file has no edit list at all, so B-frames cannot be
  cancelled there with `mp4mux`.
- Fix (approved by the maintainer, 2026-12-03): crates/record/src/pipeline.rs
  `skip_aac_priming` (a probe on each `avenc_aac`'s output drops the first packet and moves the
  rest back by 1024 samples; the first 21 ms of sound fade in); crates/record/src/encoders.rs
  `configure` sets `bframes=0` and `b-frames=0` on every encoder that has them. Research R4
  updated (with the note that B-frames for T059 would need a muxer writing an edit list in the
  fMP4, e.g. `isofmp4mux`).
- Test: crates/record/tests/pipeline.rs `a_flash_and_a_beep_pushed_together_stay_together`
  (x264) and `…_with_nvenc` (ignored): a flash and a beep at each half second (not on 0: the
  fade-in), onsets as running times through `qtdemux` (edit lists applied), within ±2 ms in the
  fragmented file and its copy. Failed before the fix (+33.3 / +21.4 ms), now 0.0 / +0.04 ms.
  fmt, clippy and the workspace's tests green on Windows; not run on CachyOS.
- Real run (release, `--stats`, the CachyOS PC's HDMI with `mpv --fs` of the sync video into
  the ezcap, two 22 s recordings from the hotkey): +20.4 and +22.4 ms (before +46.3), below
  DirectShow's +31.6 ms on the same chain. measurements/latency.md "SC-003 after T032a".
  Scratch files in `target/t032a/` (hdmi-fix*.mp4, the experiments).
- The maintainer's CapturaX (release, open since 17:04) was closed for the build and left
  closed; the test recordings were deleted from Videos/CapturaX (copies in `target/t032a/`).

## Done before that (2026-12-03, T033 part 3, Windows, the CachyOS PC's HDMI)

Results in [measurements/latency.md](measurements/latency.md) (SC-003) and
[measurements/acceptance.md](measurements/acceptance.md) (check 4).

- Setup: the CachyOS PC's HDMI (RTX 3050, 1080p60, RGB full) into the ezcap, the ezcap still in
  the Windows PC. The agent ran everything: `mpv --fs` over SSH (files in `~/capx/t033/`, sound
  `--audio-device=pipewire/alsa_output.pci-0000_01_00.1.hdmi-stereo`), CapturaX restarted with
  `--stats` (allowed this time), the hotkeys by `target/t033/hotkey.ps1` (run it with
  `powershell -ExecutionPolicy Bypass -File`).
- Check 4 (SC-009): `target/t033/levels.py` image; preview screenshot and file match within 3
  levels, black 0, white 255, every near-black and near-white step distinct. Pass.
- SC-003, 60 min 10 s: **drift −0.4 ms** (the follower works), but a **fixed +46 ms** (sound
  late). Of it, **+21.4 ms is ours**: `avenc_aac`'s 1024 priming samples are played, the audio
  edit list starting at `media_time = 0` (scratch test `target/t033/scratch-flash-beep.patch`,
  flash and beep with identical times through `Recorder` + copy, `nvh264enc`: +21.4 ms;
  `SCRATCH_DIR`, `SCRATCH_NAME`, `SCRATCH_ENCODER` env vars). The rest (≈ +25 ms) is the
  source's own: ffmpeg DirectShow on the same chain gives +31.6 ms.
- Also found: with `x264enc` (software, SC-010) the same test gives −12.0 ms: the video's edit
  list gets an empty 33.3 ms edit (B-frames' composition offset), so the picture is late too.
- `tools/latency/make_sync_video.py`'s docstring corrected (the PS5 cannot play the video).
- Scratch kept in `target/t033/`: levels.py, firstpts.py (first pts and elst/ctts/stts), the
  patch, sync60.txt, dshow-ref.mkv, pipe-sync*.mp4.

## Done before that (2026-12-03, T033 part 2, Windows)

Results in [measurements/latency.md](measurements/latency.md) and
[measurements/acceptance.md](measurements/acceptance.md).

- SC-001 fullscreen (Samsung, F11, GTA V, 10 min without and 10 min with a recording): +0.1 ms
  median, +0.1 ms p95, `repl=0`. Pass. The windowed run was on the AOC; each comparison is within
  one monitor (the maintainer records with the CX on the Samsung, the passthrough on the AOC).
- Glass to glass, the PS5 browser's `flash.html`, 240 fps: 29.6 ms median / 32.3 p95 recording,
  29.0 / 32.1 not recording. Pass. Clips `clips/t033-w-g2g-{rec,norec}.mp4`; regions passed with
  `--regions` from a frame read by the agent (no marking window needed).
- Quickstart checks 1 and 2 with the C920, and FR-013a: the C920 unplugged 19.4 s mid-recording,
  the file whole (last frame held), the notice counting the time. Pass.
- Decision (maintainer, 2026-12-03): the recording bubble gains **REC only** (`overlay.recording
  = "rec"`, pt-BR "Só REC"), the tag alone; the time is still sent (the bubble shows while its
  text is not empty, and it is the accessible label), the Slint text hidden for display 3. Folded
  into T030's commit and the bubble's docs commit (spec FR-034, data-model, contract). Checked by
  hand (maintainer).
- The maintainer asked: the recording follows the preview's device while the choice is the
  preview's (`device = ""`); another device picked stays fixed. As specified.
- The release build cannot be launched by the agent in auto mode now (the classifier refused
  `capturax.exe` after a rebuild); the maintainer opened it. A `--stats` run started earlier in
  the session was allowed.
- Scratch scripts are kept in `target/t033/` (ignored): hotkey.ps1, loopstats.py, syncoffset.py,
  menusync.py, mp4frames.py, stsd.py, and the run's log `run-block1.log`.

## Done before that (2026-12-03, T033 part 1, Windows)

Results in [measurements/latency.md](measurements/latency.md) and
[measurements/acceptance.md](measurements/acceptance.md).

- SC-001 windowed (maximized, GTA V, 10 min without and 10 min with a recording): +0.1 ms
  median, +0.2 ms p95, `repl=0`. Pass.
- SC-002: 60 min 33 s of the ezcap, 99.94 % of the frames (the PS5 sends 59.94 fps), `tapdrop=0`,
  77 repeats. Pass.
- SC-004: 10 of 10 kills lose ≤ 1.02 s and decode to the end; two play to the end in VLC, the
  Media Player app, Edge and Chrome; they seek only in the browsers (fragmented, no index; SC-004
  asks seeking of stopped files only). Stop: the 60-min file copied in 7.0 s.
- Found and fixed (folded into `feat: add the recording pipeline…` and `test: record test
  sources…`): the plain MP4 had a sample description per `qtdemux` frame rate switch (7215 in an
  hour), refused by ffmpeg, Edge and Chrome, black flashes on seeking in VLC. The copy now sets
  `framerate=0/1` on the video caps (`one_frame_rate`); test
  `a_jittered_59_94_capture_copies_with_one_sample_description`. Checked by the maintainer in the
  four players. Every recording made before the fix (GTA's included) still has the defect.
- SC-003 inconclusive: the PS5 cannot play the flash-and-beep video (no USB in its media gallery,
  no sound in its browser; tools/latency/make_sync_video.py's docstring says otherwise and is
  wrong). PS5 menu clicks: +91 ms at the start, +113 ms at the end (+22 ms); needs the PC's HDMI
  into the card with the sync video (`clips/sync-test-62min.mp4` is made, 62 min).
- Scratch scripts used (not in the repository; session scratchpad, may be gone): a hotkey
  presser (`keybd_event` Ctrl+Shift+F10), an MP4 sample counter (stsd/trun), the menu-click and
  flash-beep offset analysers (ffmpeg from `imageio-ffmpeg` via `uv`), a 10-kill script.
- The release log rotates at 1 MiB (`capturax.log.1`); a long `--stats` run needs both files.
- The release `capturax.toml` now has the card's input as a recording source.

## Done before that (2026-12-03, T032)

- T032: the `[record]` line with `--stats`. app/src/stats.rs (pure, tested): `RecordPlan`
  (from the plan at `BuildPipeline`), `RecordSample`, `RecordClock` (every 5 s from the first
  wake after `Started`, a late wake keeps the period; `pushed` counts repeats too, `repeated`,
  `tapdrop` are the period's). recorder.rs `print_record_stats` (from `about_to_wait`), the hooks
  `recording_kind` (`device` until T040) and `recording_sample`; device_source.rs keeps each input
  tap with its plan index (`device_record_sample`); `Sound::tap_ratio`. contracts/stats.md
  updated: titles in quotes (`audio=mix,"HDMI (ezcap Live GAMER ULTRA)":1.000010`), `-` for a
  source without a tap, `audio=-` without tracks, size in MB of 10^6 bytes.
- Run on Windows by the agent (ezcap, 13 s from the hotkey): two lines, `pushed=303` then `300`,
  `repeated=0 tapdrop=0 queue=0`, ratio 1.000010/1.000017. `size=0MB` was right: a still
  picture, the file 420 KB.
- Found: gst-discoverer reads that file as H.264 **Constrained Baseline Profile** (nvh264enc):
  the encoder's profile is not set; likely part of the poor quality the maintainer saw. Look at it
  in T059 (Quality) or before.

## Done before that (2026-12-03, T031b)

- Decision (maintainer, 2026-12-03), written into spec.md (new **FR-035b**, FR-035, US5 #4,
  edge cases), data-model.md, quickstart check 2 and the new task **T031b**: a refused or failed
  Start, from **Start** or the hotkey, never opens the Record panel and leaves the window as it is;
  its notice has a button to where it is fixed: **Settings** (folder, free space, not writable,
  disk full) opens Settings on Folders, **Choose source** (no source) the Record panel on Source,
  **Try again** (encoder failed) starts again; none for no encoder and other errors. The notice
  goes where every event notice goes (focus: the balloon; else a system notification with the same
  text and button), kept as it was (maintainer). The target lights with the hover tint, no accent
  bar, 450 ms after the panel shows with a 400 ms fade, until the pointer passes over it or the
  panel closes (mockup option D without the bar,
  https://claude.ai/artifact/4BuWhSzZsstVRqXxG3uni7); the screenshot's **Settings** lights the
  Screenshots row the same way.
- T031b: app/src/recording.rs: `StartFrom` and `open_panel` removed (where a start came from no
  longer changes anything); `OpenPanel` stays for the tray's Stop when idle; tested
  (`a_start_that_does_not_record_never_opens_the_panel`). app/src/notices.rs:
  `NoticeAction::RecordingFolder` (`settings:recording`), `RecordSource` (`record:source`),
  `RetryRecording` (`record:retry`) and each refusal's or failure's action, tested.
  app/src/app.rs runs them (`Prefs.folder-flag` 0/1, `Record.devices-flag`, the source category
  saved). panel-rows.slint `Row.flagged` (a second gradient, lit by a 450 ms `Timer`);
  `FolderRow.flag-index`; `DeviceRow` clears the flag on hover; main.slint clears both when the
  panels close. Text "Choose source" (pt-BR "Escolher fonte"); **Try again** reuses "Tentar
  novamente".
- Checked by hand on Windows (maintainer, 2026-12-03): the folder refusal from **Start**, the
  hotkey focused and from the tray (system notification, its button brings the window on
  Folders); no source (`recording.device = "usb:missing"`) with **Choose source**; the screenshot
  folder (`Z:\Shots`) with **Settings**; the lights and their delay; no sound for a refused start.
  **Try again** is covered by the tests only (an encoder failure cannot be forced).
- Found: `feeder::tests::the_feeder_pushes_and_repeats_into_an_appsrc` (crates/record) failed
  once with the whole workspace's tests running and passed 5 of 5 alone: it sleeps 100 ms and
  wants 5 repeats, too tight under load. Fixed on 2026-12-03 (waits for the repeats, 5 s at
  most).

## Done before that (2026-12-03, T031a)

- T031a: the start and stop sounds. The maintainer's `record-on.wav` and `record-off.wav`
  (44.1 kHz stereo, ≈ 1.9 s and 1.75 s) are in app/sounds/. crates/audio `Sound::RecordStart`,
  `RecordStop` and `Voice::plays` (a voice knows its prepared samples), tested.
  app/src/sounds.rs holds every sound (`FILES`, `Loaded`); the play the router holds remembers
  its sound (`pending`), a voice of another sound is replaced (a sound still playing is cut, never
  layered); the idle close counts from the longest sound; a test reads every embedded file.
  app/src/recording.rs `Command::PlaySound(Sound)`: `Started` plays the start sound, every move
  out of `Recording` the stop sound (stop, window closed, sharing stopped, quit, and a failure or
  `Finished` straight from `Recording`, as FR-035a says "for any reason"); none for a refused,
  failed or cancelled start nor while finishing; tested. recorder.rs plays it.
- Checked by hand on Windows (maintainer, 2026-12-03): start and stop from the hotkey with the
  window shown and from the tray (the player's own output session opened in 11 ms and closed by
  itself), a screenshot while recording; no warning in the log.

## Done before that (2026-12-03, T031)

- T031: the Record hotkey. crates/settings `hotkeys.record` (`DEFAULT_RECORD_KEY`
  `Ctrl+Shift+F10`), tested. app/src/hotkeys.rs `RECORD` second in `ACTIONS` (the "Taken" rule
  until T062: a key the screenshot has leaves Record without one), tested; the Hotkeys category
  shows the **Record** row by itself (pt-BR "Gravar"). The dock's Record tooltip names the key
  ("Record ({})", `record-key` in main.slint).
- Decision (maintainer, 2026-12-03), written into spec.md (US1, US5 #4, FR-001, FR-035, new
  FR-035a, assumptions), data-model.md, quickstart check 2 and tasks T031, new **T031a**: the
  hotkey **starts** a recording with the saved choices when idle, the window left as it is
  (tray, minimized, behind); a refused or failed start from the hotkey shows the window with the
  Record panel and the notice; while starting it cancels, while recording it stops. The tray's
  Record still only opens the panel. recording.rs `StartFrom` (`Event::Start(plan, from)`,
  `Starting { plan, from }`, `open_panel`), tested; recorder.rs `record_key_pressed` (a start
  waiting for its device is cancelled by releasing it) and `Recordings::start_from`, kept across
  the device wait (device_source.rs).
- Found and fixed: from the tray every hotkey start was refused "No source to record": the tray
  closes the preview's device and `record_device` only knew the user's hide. New
  `Preview::resting_device()` (the device showing would open, the user's hide or the tray's),
  tested; `hidden_device()` stays the toolbar's.
- Checked by hand on Windows (maintainer, 2026-12-03): the row, the tooltip, start and stop from
  minimized and from the tray (the device opened for the recording, 0.44 s), quitting while
  recording finishes the file, a refused start (`recording.folder = 'Z:\Rec'`) from the tray,
  minimized and shown opens the window with the panel and the notice (a Windows notification when
  the window had no focus). Cancelling by a double press cannot be tried with the device
  playing: the start takes ≈ 50 ms, the second press stops a 0.1 s file (as specified).
- Noted: from the tray a refused start first opens the device and waits for it (≈ 0.4 s), as the
  folder and space checks come after the source; harmless.

## Done before that (2026-12-02, T030)

- T030: the recording bubble. crates/settings: `BubbleKind::Recording` (`recording`, fifth in
  `ALL`), the default arrangement pins it (last at the bottom right), and a file without it in
  any corner list gets it there pinned (rule 8; listed and unpinned stays unpinned);
  `overlay.recording` (`RecordingDisplay`: `time`, `size`, `time+size`, unknown → default),
  tested. app/src/recording.rs `bubble_text` (`00:12:34`, `1.4 GB`, `00:12:34 · 1.4 GB`),
  `bubble_display`/`bubble_index` (menu rows), tested; bubbles.rs tests for five kinds.
  recorder.rs `show_recording` sets `info-recording` (empty when not recording, so it slides
  out; shown while finishing with the time frozen, and also with the preview hidden).
  `SettingChange::RecordingDisplay`. info-bubbles.slint: `recording-bubble` (kind 4: `Tag`
  "REC" kind `accent`, then the text; held text and `recording-live` as fps/latency; menu
  **Recording**: Time, Size, Time and size), main.slint arrays of five. pt-BR: Gravação, Tempo,
  Tamanho, Tempo e tamanho, "Gravação: {}" (accessible label). The bubbles preview has it
  (`slint-viewer --screenshot` checked). The bubble only widens (the digits' widths differ, a
  width per second jittered): `recording-widest` from a hidden measuring text, back to the text's
  own width with a new recording or another display (maintainer, 2026-12-02). Checked by hand on
  Windows (maintainer, 2026-12-02), an old file without the kind included.
- The maintainer noticed System is not recorded yet: expected, it is T052 (US3).

## Done before that (2026-12-02, T029)

- T029: the Audio category. app/src/record_panel.rs (pure, tested): `audio_rows` (System's
  switch, volume and excluded names, a known app's name else its key capitalized; the sources;
  the inputs not in the list; `full` at 7 sources + System), `add_input`, `remove_source`.
  app/src/recording.rs `recorded_index` (list index → the plan's source number, for
  `Recorder::set_volume`). `AudioController::inputs()`. The new app/src/app/record_audio.rs:
  `show_record_audio` (from `show_menus`, reset by `reset_menus`), `AudioUi` (System, volumes,
  remove, add; all but the volumes refused unless idle; a recorded source's volume sent at once,
  System's only saved until T052). record-panel.slint: column heads, `SystemRow` (line "Except
  …" or "Off", slider disabled while off, held switch), `SourceRow` (name, "Input"/"App", volume,
  trash button), `VolumeControl` (the toolbar's `Slider`, now exported with `enabled`, plus focus
  and keys ±5, Home, End, and the %), `AddRow` (menu: header **Inputs** then the inputs;
  disabled while recording, at 8 with the tooltip "Up to 8 sources", with nothing to add with
  the tooltip "No inputs").
  `plus.svg`, `trash.svg` (Tabler). pt-BR texts. The panel preview opens on Audio with samples.
  Checked by hand on Windows (maintainer, 2026-12-02): add, remove, volumes, System off, kept
  across a restart, the lock while recording, two inputs recorded with each volume lowered
  mid-recording, pt-BR. The hand-added ezcap entry in target/debug/capturax.toml was removed
  before the test and added again with **+ Add**.
- Decisions (maintainer, 2026-12-02): with nothing to add, **+ Add** is disabled with the
  tooltip "No inputs" (spec.md FR-017 and edge cases); "Off" reads "Desligado" in pt-BR
  everywhere (the ambient light and shadow options too).

## Done before that (2026-12-02)

- T028: the Devices tab. app/src/record_panel.rs (pure, tested) builds the rows from
  `preview::device_item` (split out of `device_items`, the toolbar's menu uses it too): name,
  the mode it will record in (the preview's device its stored mode, another its default until
  T057) with its tags, the **Preview** tag, the check on the chosen device (the recorded one
  while recording, else `recording.device`, the preview's when empty). A pick saves
  `source = "device"` and `device = ""` for the preview's device, else its id (data-model.md);
  refused unless idle. app.rs `show_record_devices` (from `show_menus`, `reset_menus` and
  `show_recording`) and `pick_record_device`; `RecordUi::Device(index)`. record-panel.slint:
  the **Devices** tab, `DeviceRow` (click, Enter/Space, dimmed and disabled while recording),
  "No devices" with the preview's texts. `Rows`, `Row` and `Tabs` moved from settings-panel.slint
  to the new components/panel-rows.slint. `check.svg` (Tabler). pt-BR "Dispositivos". The panel
  preview file has sample rows; `slint-viewer --check` and `--screenshot` work without a window
  (the panel's surface does not show in its screenshots, already so at HEAD). Checked by hand on
  Windows (maintainer, 2026-12-02): the rows, the mode following the toolbar, a device plugged in
  while the panel shows, the choice kept across a restart, the lock while recording, pt-BR.
- Decision (maintainer, 2026-12-02): every event notice should show above an open panel, not only
  the recording's over the Record panel; noted in docs/roadmap.md #17 (UI review), not done here.

## Done before that (2026-12-02)

- T027: `Preview::set_recorded(Option<id>)` / `locked()` (app/src/preview.rs, tested): while the
  toolbar's device (open, or while hidden the one showing would open) is the recorded one,
  `ChooseMode` and `ChooseRange` are refused; the device choice stays free. Set by
  device_source.rs from `prepare_device` (the Start wait included) to `release_device`;
  `App::show_locks` (from `show_menus`) sets `choices-locked`. select.slint gains `locked-tip`:
  a lock in place of the chevron, no menu, no hover tint, the reason as tooltip in both looks
  (in the icon look it replaces "Mode: value"); toolbar.slint passes "In use by the recording"
  (pt-BR "Em uso pela gravação"). data-model.md notes the lock's timing (from Start, not from
  `PipelineStarted`). Checked by hand on Windows (maintainer, 2026-12-02).

## Done before that (2026-12-02)

- T026a: `Command::ClosePanel` from `Starting` → `Started` only (app/src/recording.rs, tested;
  the refusal and failure tests keep their exact command lists); app/src/app/recorder.rs runs
  `set_record_open(false)`. Checked by hand on Windows (maintainer, 2026-12-02).

- Decision (maintainer, 2026-12-02), written into spec.md (US1 #1, US3 #7, FR-016–FR-018),
  data-model.md, contracts/settings-file.md, research R12, plan.md, quickstart check 1 and
  tasks T026, T029, T053: **the Audio list does not follow the video source**. Nothing is added
  by itself (no "Device" kind, no paired audio, no automatic entry); the user adds the card's
  audio as an input with **+ Add**, and the list stays across source changes and restarts. So
  US1 needs **+ Add** with its **Inputs** group: moved into T029; T053 adds only the Apps group.
  `AudioSourceKind::Device` removed from crates/settings (a `device` kind in a file is dropped
  as unknown).
- T026: app/src/app/device_source.rs, the device source behind T020's source-attach hook. The
  device (the preview's, or `recording.device`) is held in the hub as `Recording` from Start to
  the end of stream: the preview's open mode and range, or while closed its stored ones, or the
  default mode for another device (T057 later). A device not playing at Start is opened for the
  recording and Start waits for its `Playing` and range (`Hub::playing`, at most 5 s, else
  "No source to record"). Tap of depth 2 into the feeder; each `Input` of the list recorded
  through `Sound::record_input`; taps dropped and the device released before `Recorder::stop`
  and when a start is refused. Session `Error` → `SourceMissing`; the reopened session's first
  frame → `SourceBack`. "Preview hidden" gains "Recording continues" (pt-BR "A gravação
  continua"). recording.rs `recorded_sources`/`tracks`: only inputs until T052 (System and apps
  have no capture yet; an unfed track would stall the mux).
- Checked by hand on Windows (ezcap + PS5, 2026-12-02): a recording of the preview's device
  (34.6 s, tracks Mix and "HDMI (ezcap Live GAMER ULTRA)"); Start with the preview hidden (the
  session opened for the recording, pipeline 74 ms after Start), preview shown and hidden while
  recording (joins the session, its audio tap moves Preview ↔ Capture); the ezcap unplugged
  19 s mid-recording: `missing: Gone`, reopened as session 3 with its tap, `back`, the file
  60 fps throughout (1877 frames in 31.3 s, held frames meanwhile, two single-slot gaps after the
  return).
- Found and fixed after the first run: the files came out dark (Y 0–255 flagged limited).
  `videoconvert` does not convert the range between YUV formats of one matrix (GStreamer 1.28
  copies the planes; research R6 corrected). crates/record now declares a YUV input limited and
  maps full range with a `videobalance` (exact 16–235 / 16–240), and `Recorder::set_input_range`
  changes it in place; device_source.rs follows the recorded session's `Range` events (Auto's
  inferred Full comes ≈ 0.5 s after `Playing`, so a Start with the preview hidden began
  Limited). Tests in crates/record/tests/pipeline.rs (full → limited with x264 and, ignored,
  NVENC; limited kept; the range changed while recording). Checked again on Windows: both
  recordings (preview shown, preview hidden) at Y 12–237, colors as the preview (maintainer).
- Decision (maintainer, 2026-12-02): the Record panel closes by itself when a recording begins
  (`Started`); a refused or failed Start leaves it open. In spec.md (US1 #2, FR-003),
  quickstart check 2 and the new task **T026a**, not built yet.
- The maintainer finds the automatic bitrate's quality poor (12 Mbps at 1080p60 H.264); the
  Quality category (T059) gives a choice. Revisit research R5's table there.
- Found: the files' caps read `framerate=60000/1001` though the plan's caps say 60/1 and the pts
  step 1/60 s (the mux or the plain copy?). Look at it in T033 with the players.

## Done before that

- T025: app/src/inputs.rs (the input hub, pure, tested) run by app/src/sound.rs; recording taps
  (app/src/sound/tap.rs: `RecordTap`, the `Follower`, `Track` continuous from zero). The
  read-back audio starts ≈ 21 ms late (AAC priming?): T033's sync run must measure it.

## Done earlier

- T024: `platform::audio::Capture` (crates/platform/src/audio.rs) with `CaptureTarget`,
  `CaptureEvent`, `CaptureSamples` as contracts/platform.md. Probed on Windows (ezcap HDMI
  input, opened in 17 ms, `Closed` 11 ms after close) and CachyOS (C920 mic, opened in 196 ms,
  USB unbind → `Error(Gone)` in ≈ 70 ms; capture times drift ≈ +10 ms in the first 2 s, then
  hold: watch the start of a recording's sync in T033).
- T023: app/src/sources.rs, the source hub (data-model.md "Source hub", updated): a pure core
  generic over `Backend` (tested with a fake), and `Sessions`, the app's backend on
  `capture::Session`. The hub numbers the sessions; app.rs keeps `Previewed { device, session,
  asked }` (the preview's own number) and hands the preview only its session's events under that
  number; on `Acquired::Joined` it replays `Seen` (Playing, range, first frame). `release`
  drops the consumer's tap; a session `Error` marks it lost and the monitor's `Added` reopens it
  (new number, same mode, range, taps) before the preview sees the event; `close_all` at quit.
  `tap`, `tap_dropped`, `holds` and `Consumer::Recording` wait for T026 (`expect(dead_code)`).
  The app depends on `gst` now (the tap callback's type). Checked by hand on Windows with the
  ezcap: first frame 478–493 ms after the choice, mode change, color range, hide and show,
  unplug and replug all as before.

## Done before that

- T022: crates/capture/src/session.rs has the `tee` before the preview's appsink, after the
  conversion; `Session::tap(depth, on_buffer) -> Tap` (leaky queue of buffers, `Tap::dropped()`
  from the queue's `overrun`), taps attached when the pipeline is built, removed in an idle
  probe; `set_presenting(false)` stops copies and `on_frame`. Tests in
  crates/capture/tests/pipeline.rs.
- T021: the Folders category has **Recordings** under **Screenshots** (`FolderRow`,
  `UserEvent::FolderUi(Folder, FolderUi)`, pt-BR "Gravações").
- T020: `app/src/app/recorder.rs`, `Recordings`. `recording_source()`, `attach_sources()` /
  `release_sources()` are the **source-attach hook**, empty until T026 (devices) and T040
  (screens, windows): every Start is refused with "No source to record" for now.

## Decisions

In the code, the data-model and the notes above.

## Open questions

- Event notices went to Windows notifications once on 2026-12-02 (the window not focused); the
  next run gave them in the app. `window focus true/false` is logged if it comes back.

## Next step

The Windows part is done. Next, [measurements/test-plan.md](measurements/test-plan.md)'s Linux
block: before the maintainer moves the ezcap to the CachyOS PC, nothing else on Windows needs it.
Each finding is folded into its task's commit (fixup), the spec first if a decision changes. The
Linux block (the card moved to the CachyOS PC; the agent runs it over SSH), then
T069 and the pull request. Still open: a `wasapi2sink` app is captured silent (acceptance.md,
T055).

Decisions (maintainer, 2026-12-03): a killed recording is **not** repaired at the next start
(the user deals with the interrupted file; it plays, seeking in the browsers only). Offsets that
come from outside the app (the source, the card, the player) are **not** compensated: SC-003 is
judged on what CapturaX adds (the flash-and-beep test), not on the source's own offset.
