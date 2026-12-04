---
description: "Tasks for the recording"
---

# Tasks: Recording

**Input**: Design documents from `specs/20261126-171330-recording/`

**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: unit tests for every pure part (in the module's own `#[cfg(test)] mod tests`): the
settings rules, the encoder order rule, the bitrate table and estimate, file names, the feeder's
pacing, the follower (synthetic drift and jitter), the recording state machine and its
settings → plan rules, the source hub, the preview's locks, the app grouping and ordering, the
shared-key dispatch and the `[record]` line. Pipeline tests in `crates/record/tests/pipeline.rs`
record test sources with the software encoder to a temp file. Capture, the panel's look, sound,
the latency runs and the files in players and editors are manual acceptance (quickstart.md).

**Probes first**: T003–T008 check research's **to probe** items before the code that depends on
them. A probe that fails changes the plan or research first (constitution: "If a decision changes
during implementation, update the spec before the code"); P4 failing stops the audio work and the
question goes back to the maintainer (research R10). Results in `measurements/probes.md`. Probe
code is throwaway (scratchpad or `gst-launch-1.0`), never committed.

**Texts**: every user-facing text is written with `@tr("...")` in a `.slint` file (texts Rust
needs go in `app/ui/texts.slint`) exactly as the spec gives it, and its Portuguese (Brazil)
translation is added to `app/lang/pt-BR/LC_MESSAGES/capturax.po` in the same task, with the
catalog's existing terms; `app/tests/i18n.rs` must keep passing.

**Icons**: new icons are Tabler (MIT, 24 px stroke, as the existing ones), added to
`app/ui/assets/icons/` in the task that first uses them; icons already present are reused. The
`record` icon is a filled circle in the theme's text color (FR-001), not a Tabler stroke icon.

**Platform boundary**: no OS call outside `crates/platform` (constitution IV);
`crates/record` and `crates/capture` take handles as integers. `app/tests/platform_boundary.rs`
covers `crates/record` from T001.

**Tasks marked (maintainer)** need the maintainer's hands, eyes, ears or machines; the agent
prepares them, gives the exact steps, warns before anything that captures the screen, plays sound
or takes focus, groups them so the maintainer is interrupted once, and records the results in
`measurements/`. On the CachyOS PC the agent builds, runs, closes, records and checks files over
SSH itself; the maintainer only looks or listens. Hardware batching: before the ezcap or the C920
moves between PCs, every pending (maintainer) task that needs it on the PC where it is now is done
first.

**Commits**: at each checkpoint the agent shows what changed and commits only after the
maintainer validates it (Conventional Commits, no AI trailers). Pure or unwired tasks may be
committed after `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace` pass (on Windows, and on CachyOS over SSH when the task touches Linux
code), without waiting for a manual test. Nothing is pushed unless asked. At the end of every
working session the agent updates handoff.md.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on unfinished tasks)
- **[Story]**: US1–US5 from spec.md

---

## Phase 1: Setup and probes

**Purpose**: the new crate, the new dependencies, and the probes that gate the design.

- [x] T001 New crate (plan "Structure Decision"): crates/record (`capturax-record`) with Cargo.toml (`gst`, `gst-app`, `gst-video`, `log`, `capturax-capture`, and the new workspace dependency `gst-audio = { package = "gstreamer-audio", version = "0.25" }`, research R20), src/lib.rs with empty modules `encoders`, `bitrate`, `name`, `pipeline`, `feeder`; add it to the workspace members in Cargo.toml and as a dependency of app/Cargo.toml; extend app/tests/platform_boundary.rs to scan crates/record; builds on Windows and CachyOS
- [x] T002 [P] Platform dependencies (research R20): crates/platform/Cargo.toml gains the `windows` features `Graphics_Capture`, `Graphics_DirectX_Direct3D11`, `Win32_Graphics_Direct3D11`, `Win32_Graphics_Dxgi`, `Win32_System_WinRT_Graphics_Capture`, `Win32_Devices_Display`, `Win32_System_ProcessStatus`, `Win32_System_Diagnostics_ToolHelp` (`Win32_UI_Shell` is already on) and, for Linux only, `libc` (workspace dependency, already in Cargo.lock); builds on both systems
- [x] T003 (maintainer) Probe P1 (research R7), Windows, together with T004 and T005 in one session: `gst-launch-1.0` (an unpackaged exe) recording a monitor and a window with `d3d12screencapturesrc capture-api=wgc show-border=false show-cursor=true` for 10 s each, `window-capture-mode=client` and `default`; the maintainer looks for a yellow border on the screen and checks the files show the cursor and no title bar in client mode. Also the screen number: the agent lists `\\.\DISPLAYn` and `QueryDisplayConfig`'s path order with their monitor names, the maintainer compares with Settings → Display's numbers on the 5 monitors; if they differ, research R7 switches to the path order before T034. If a border shows, research R7 adds the one-time `GraphicsCaptureAccess` request before T036
- [x] T004 (maintainer) Probe P2 (research R7), with T003: `d3d12screencapturesrc ! d3d12convert ! <enc>` at 1080p60 for `nvh264enc`, `nvh265enc`, `nvav1enc`, `amfh264enc`, `amfh265enc`, `d3d12h264enc`, each with and without `d3d12download` before the encoder; record which link without the download, and whether each keeps real time (frames in vs. out over 30 s); the result decides T036's per-encoder chain
- [x] T005 (maintainer) Probe P3 (research R7), with T003: capture a window with `d3d12screencapturesrc` and minimize, restore and close it; record whether the element stalls, posts an error, or keeps sending the last frame in each case, and what the bus says on close; the result decides how T036 reports `Lost` and how T040 detects the closed window
- [x] T006 (maintainer) Probe P4 (research R10), Windows: a throwaway Rust program (scratchpad, `windows` crate) opening `ActivateAudioInterfaceAsync` on `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` with `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`: (a) one app playing on a non-default output is captured; (b) 30 include streams at once cost under 2% CPU; (c) a session created while streams run starts captured within 100 ms of `OnSessionCreated`; (d) Chrome's audio is captured whole by including its main process's tree; the maintainer plays the sound and listens to the dumped WAVs. **If it fails, stop the US3 Windows audio work (T049, T052) and ask the maintainer** (research R10)
- [x] T007 Probe P5 (research R11), CachyOS, by the agent over SSH: create a `support.null-audio-sink` node (`node.passive=true`, `media.class=Audio/Sink`), link an app's output ports to it with `pw-link`, record its monitor with `pw-record`; check the links survive the app's pause and resume, a new app node joins in under 100 ms, WirePlumber does not move streams to the sink, and it is not offered as a default output; record in measurements/probes.md; a failure changes research R11 before T052
- [x] T008 (maintainer) Probe P6 (research R3): the agent makes, with `gst-launch-1.0` and `mp4mux fragment-duration=1000 fragment-mode=first-moov-then-finalise`, (a) a finished file with video and three audio tracks titled `Mix`, `System`, `Microphone` and (b) an NVENC 720p60 recording killed after 20 s; the maintainer opens (a) in DaVinci Resolve or Shotcut (track names shown?) and plays (b) to its end in VLC, the Windows Media Player app and Firefox; if the editors read only the `hdlr` name, add the `hdlr` rewrite at finish to research R3 and plan "Complexity Tracking" before T014

**Checkpoint**: the crate builds on both systems; every probe recorded; research updated where a
probe changed a decision.

---

## Phase 2: Foundational

**Purpose**: what every story needs: the settings, the recording crate (encoders, bitrate, names,
feeder, pipeline), the follower and capture times, the state machine, the folder, the panel
shell with its footer, and the recorder's wiring. No source kind is wired yet; stories add them.

**⚠️ CRITICAL**: no user story starts before this phase is done.

- [x] T009 [P] Settings (contracts/settings-file.md, data-model.md "Settings"): in crates/settings/src/model.rs a `Recording` struct as the `[recording]` table with every field of data-model.md's table (`folder`, `category`, `source`, `device`, `screen`, `portal_token`, `title_bar`, `resolution`, `fps`, `codec`, `bitrate`, `system`, `system_volume`, `exclude`, `sources`, `apps`) and its defaults; `AudioSource { kind: Device | Input | App, id, name, volume: u8 }` and `KnownApp { key, name }`; `record_mode` (default `""`) and `record_range` (default `auto`) in the per-device table; read rules quoted from the contract: 1 "`folder` reads as the screenshot folder does (a missing, empty, relative or non-text value is `"default"`)"; 2 "An unknown `category`, `source`, `codec` reads as its default. `resolution`, `fps`: an unknown value reads as `native`. `bitrate`: a number outside 1–150 or not a number reads as `auto`"; 3 "Volumes outside 0–100 are clamped; a non-number reads as 100"; 4 "`sources`: entries with an unknown `kind` or an empty `id` are dropped (logged); duplicates (same kind and id) keep the first; more than 7 keep the first 7"; 5 "`exclude` and `apps`: keys are lowercased; empty keys and duplicates dropped. A missing `exclude` is `["discord"]`; an empty list is kept" (changed by T048: a missing `exclude` is empty); 6 "`screen` and `portal_token` are kept as text, never checked at read"; tests for each rule and a round trip (unknown keys still kept)
- [x] T010 [P] Bitrate and names (research R5, contracts/record.md): crates/record/src/bitrate.rs `auto_bitrate_kbps(codec, height, fps)` from R5's table (height rows ≤ 480, ≤ 720, ≤ 1080, ≤ 1440, > 1440; columns ≤ 30, ≤ 60, > 60 fps), HEVC × 0.7, AV1 × 0.6, rounded to 0.5 Mbps; `gb_per_hour(video_kbps, audio_tracks)` = `(video + 0.16 × audio tracks) Mbps × 3600 / 8 / 1000`, one decimal; tests: 1080p60 H.264 = 12 000 kbps, with three audio tracks ≈ 5.6 GB/h, 8 Mbps with three ≈ 3.8; crates/record/src/name.rs `file_name(now, exists)` → `CapturaX 2026-12-01 15-33-08.mp4`, then ` (2)`, ` (3)` while `exists` (FR-028); tests
- [x] T011 [P] Encoder table (research R4, data-model.md "Encoder table"): crates/record/src/encoders.rs `Codec`, `Vendor`, `Encoder`; the candidate lists per OS from R4's table; the vendor of each element (`nv*` NVIDIA, `amf*` AMD, `qsv*` Intel, `va*` and `d3d12*` the adapter's vendor, `x264enc`/`openh264enc` Software); a pure `order(validated, preferred) -> Vec<Encoder>` keeping one per format: the preferred (presenting GPU's) vendor first, then NVIDIA, AMD, Intel, and Software only for H.264; tests for the maintainer's PC (NVIDIA preferred, AMD present → all NVIDIA), CachyOS (no AV1), AMD preferred, and none (H.264 Software only); `probe_encoders(preferred, on_ready)` on a worker thread validates each registered candidate with 10 frames of 1280 × 720 `videotestsrc` and keeps it only if a key frame comes out within 1 s; `CAPTURAX_ENCODER=software` keeps only the Software entry (SC-010); `mark_failed(element)` removes an entry for the rest of the run; a `configure(element, bitrate_kbps, fps)` helper sets variable bitrate with a 1.5× maximum, GOP = fps, the presets `p5` (NVENC) and `quality` (AMF), and `x264enc speed-preset=veryfast` (R4 "Common settings"); on Windows the probe loads the `mediafoundation` plugin before any candidate (R4 "Media Foundation first", 2026-12-02), with an ignored hardware test that NVENC still opens after an `mf*` element
- [x] T012 [P] Feeder (research R8): crates/record/src/feeder.rs a pure `Pacer { fps }` deciding per incoming frame (by its `pts`) push or drop (a later frame in the same output slot is dropped), and on a timer tick whether to repeat the last frame (nothing for 1.5 frame intervals → repeat with the next slot's `pts`, at the recording's rate, until frames return); counters `pushed`, `repeated`, `dropped`; tests: 60 → 60, 120 → 60 (half dropped), a 3 s gap filled with 180 repeats, resume without a jump; then `Feeder` around it (a thread with the timer, holding the last `gst::Buffer`, pushing into an `appsrc`)
- [x] T013 [P] Follower and capture times (research R2, contracts/record.md "crates/audio additions", contracts/platform.md "Audio capture"): crates/audio/src/follower.rs (NEW, pure) `Follower::new(input)`, `push(samples, captured_ns, out) -> Option<u64>` (output 48 kHz stereo f32 through the existing resampler in crates/audio/src/resample.rs, ±1000 ppm, a slow PI loop over the error between samples counted and time elapsed; continuous pts from the first packet; a gap restarts the stamping), `ratio()`; tests: 48 000 Hz input really 20 ppm fast for a simulated hour stays within ±1 ms, jittered capture times (±2 ms) do not move the ratio more than 5 ppm, a gap restarts; in crates/platform `Samples::on_input` gains `captured: Instant` (Windows: the QPC position from `IAudioCaptureClient::GetBuffer`; Linux: `pw_stream_get_time` `now` minus its delay), callers in app/src/audio.rs updated, behavior unchanged
- [x] T014 Recording pipeline (research R3, R6, contracts/record.md; after T010–T012, T008): crates/record/src/pipeline.rs `Plan`, `Track`, `RecordEvent`, `RecordError` (`EncoderFailed`, `DiskFull`, `NotWritable`, `Other(String)`), `Recorder::start/video/audio/set_volume/stop/stats`; video `appsrc` (raw caps with the input range) → `videoconvert` to NV12 **limited range**, BT.709 for heights ≥ 720 and BT.601 below, colorimetry carried to the encoder (R6) → encoder (T011's `configure`) → parser; each audio source `appsrc` (F32LE 48 kHz stereo) → `volume` → `tee` → `audioconvert ! avenc_aac bitrate=160000` and → the mix `audiomixer` → `avenc_aac`; `mp4mux fragment-duration=1000` (default fragment mode, research R3) with pads requested in order video, Mix, then sources (System first when on), each audio branch with a `title` tag ("Mix", then the source's name) (FR-021); `filesink` errors mapped to `DiskFull` (no space) and `NotWritable`; `Size` every second; `stop()` sends EOS into every `appsrc` and `Finished` follows the bus EOS; `copy_to_plain(path, on_done)` (contracts/record.md): `filesrc ! qtdemux`, each pad through its parser into a plain `mp4mux ! filesink` on `.<name>.part`, renamed over the recording at EOS, refused when free space is below the file's size, cancelled (part deleted) when its handle drops; `set_volume` applies to the next buffer (FR-022); `stats()` for contracts/stats.md
- [x] T015 Pipeline tests (after T014): crates/record/tests/pipeline.rs with `videotestsrc`/`audiotestsrc` pushed through `Recorder` using the Software encoder into a temp dir: the file has 1 video and N + 1 audio tracks in the right order with their titles (read back through a `qtdemux` pipeline's pads and tags), its duration matches within 100 ms, colorimetry is limited range; `stop()` gives `Finished` within 2 s for 30 s of 1080p30; `copy_to_plain` gives a file with no `moof` box, the same tracks, titles and duration within 100 ms, and no part file left; a dropped copy handle leaves the recording and no part file; a pipeline dropped without EOS after 5 s leaves a file that demuxes at least 4 s of video and audio (F22); a volume of 0 gives a silent track and a quieter mix
- [x] T016 [P] Folder and free space (research R16, contracts/platform.md "Files"): crates/platform/src/files.rs `videos_folder()` (`FOLDERID_Videos`; `dirs::video_dir`) and `free_space(folder)` (`GetDiskFreeSpaceExW`; `statvfs` through `libc`), with a test that `free_space` of the temp dir is some; app resolves `recording.folder = "default"` to `videos_folder()/CapturaX` as the screenshot folder does
- [x] T017 Recording state machine (data-model.md "Recording", "Recording settings in effect"; after T009, T010): app/src/recording.rs (NEW, pure, `mod recording` in app/src/main.rs) with the states `Idle`, `Starting { plan }`, `Recording { started, path, size, missing_since, missing_total }`, `Finishing { reason }`, every event and effect of data-model.md's table (`Start` with its checks "folder creatable, ≥ 1 GB free, a source available, an encoder" and the refusal reasons; `PipelineStarted`, `PipelineFailed`, `Stop` from button/hotkey/tray, `WindowClosed`, `SharingStopped`, `WriteFailed`, `SourceMissing`/`SourceBack`, `Tick`, `Finished`, `Quit` with its 5 s limit) as commands for app.rs to run; the plan rules (width × height, fps, range "always limited in the file", encoder, `bitrate_kbps`, tracks, path) as a pure function from the settings, the chosen source and the encoder table; the elapsed format `HH:MM:SS`, the size format (`812 MB`, `1.4 GB`) and the missing text ("Source missing for 2 min 10 s"); tests for each table row and rule
- [x] T018 Panel shell (plan "UI"; FR-002, FR-005): factor the settings panel's skeleton (surface, backdrop, column with heading, categories, close control, Esc and click-outside, compact layout at 640 × 360) out of app/ui/components/settings-panel.slint into app/ui/components/panel-shell.slint, the settings panel built on it and looking and behaving exactly as today (check by hand on Windows)
- [x] T019 Record panel and dock button (FR-001–FR-005; after T018): app/ui/components/record-panel.slint (NEW) on the panel shell: the `record` icon (filled circle, theme text color, `record.svg` NEW) and "Record" at the top of the column, categories **Source** (`video`), **Audio** (`volume`), **Quality** (`adjustments_horizontal`) with empty content areas the stories fill; the footer: **Start** (primary) when idle, and while recording a red dot, `HH:MM:SS` and the size on the left, **View in preview** (hidden until US2) and **Stop** (red) on the right (FR-003); a `recording` property that locks every control (lock icon beside selects and segmented controls, tooltip "Locked while recording"; switches, cards, rows and buttons disabled) except volumes (FR-004); in app/ui/main.slint the right dock's Record button (icon `record`, tooltip "Record", toggled red while recording, its click opens or closes the panel, also while recording) (FR-001); opening one panel closes the other (FR-005); the last category saved to `recording.category`; opening it opens no device or capture (FR-002); a preview file app/ui/previews/record-panel-preview.slint; texts in the pt-BR catalog
- [x] T020 Recorder wiring (FR-028, FR-032, edge cases; after T011, T014, T016, T017, T019): app/src/app.rs runs `probe_encoders` at start with the presenting wgpu adapter's vendor; maps the panel's Start/Stop to T017's events and its commands to `Recorder` (built from the plan, with a source-attach hook that each story's source kind fills); 1 s ticks update the footer; `Finished` runs the `Copy` command (`copy_to_plain`, its handle kept until done and dropped at quit) and `Copied` shows the notice "Recording saved" with the file name, the reason ("Window closed", "Disk full", "Folder not writable", "Sharing stopped"), the missing text when any, and **Show** (`files::show_in_folder`), as spec #3's balloon or a system notification when the app is not focused (app/src/notices.rs); refusals at Start as notices ("Less than 1 GB free in <folder>", "Cannot create the folder <folder>", "No source to record", "No encoder", "The encoder failed to start", other start failures "Recording not started: <reason>"); a recording ended by a pipeline error names the reason "Recording error"; the encoder table is H.264 Software while the probe runs; while the Record panel is open the recording notices show above it, the other event notices staying under the panels (maintainer, 2026-12-02); tray **Quit** and window close while recording finish the file first (at most 5 s); closing to the tray keeps recording; texts in app/ui/texts.slint and the pt-BR catalog
- [x] T021 Recordings folder row (FR-033; after T016): in app/ui/components/settings-panel.slint the Folders category gains **Recordings** beside **Screenshots**, the same row (Change, Open, Reset), bound to `recording.folder` through app/src/app.rs; texts in the pt-BR catalog

**Checkpoint**: `cargo test --workspace` passes on both systems (pipeline tests included); the
panel opens and closes from the dock with its three empty categories and Start; nothing records a
real source yet.

---

## Phase 3: User Story 1 - Record the capture card (Priority: P1) 🎯 MVP

**Goal**: the preview's device (or another device) records with the inputs the user added (the card's audio), sharing the open
session, with no cost to the preview; Ctrl+Shift+F10 stops it; the file survives a crash.

**Independent Test**: quickstart checks 1–4, the latency and sync runs, on both systems.

- [x] T022 [P] [US1] Session tap (research R1, contracts/record.md "crates/capture additions"): crates/capture/src/session.rs gains a `tee` after the decoder and its conversion (`source ! caps [! jpegparse ! decoder] [! videoconvert] ! tee`), the first branch today's preview appsink unchanged; `tap(depth, on_buffer) -> Tap` adds `queue leaky=downstream max-size-buffers=<depth> ! appsink sync=false drop=true` through a pad probe while playing, the callback gets the same `gst::Buffer` and its capture time (`frame::captured_at`), the queue's drops counted for `tapdrop`; dropping the `Tap` unlinks and removes the branch; `set_presenting(bool)` stops or restarts the preview's frame callbacks with the pipeline running; tests with the test source (crates/capture/src/test_source.rs): a tap receives buffers, removing it while playing keeps the preview branch flowing, a blocked tap callback does not slow the preview branch
- [x] T023 [US1] Source hub (data-model.md "Source hub"; after T022): app/src/sources.rs (NEW) with a pure core (`acquire(device, mode, range, consumer)`, `release`, consumers `Preview | Recording`, close on the last release, `Added(id)` reopening a session that lost its device with the same mode and range and its taps) tested on its own; the preview's `Command::Open`/`Close` in app/src/app.rs become `acquire(…, Preview)`/`release(…, Preview)`; when the preview releases a device still recorded, the session stays and `set_presenting(false)`; the preview state machine (app/src/preview.rs) unchanged except T027's locks; the preview's opening time and behavior are unchanged (check by hand)
- [x] T024 [P] [US1] Capture-only input stream (research R12, contracts/platform.md "Audio capture"): crates/platform `audio::Capture::open(CaptureTarget::Input(endpoint), samples, on_event)` with `CaptureEvent::Opened/Error/Closed` and `CaptureSamples::on_samples(0, samples, format, captured)`: Windows WASAPI shared-mode capture on its own thread (crates/platform/src/windows/audio/), Linux a PipeWire input stream on the existing thread (crates/platform/src/linux/pipewire.rs); `System` and `App` targets report `Error(Unsupported)` until US3
- [x] T025 [US1] Input hub and recording taps (research R12, data-model.md "Audio routing"; after T013, T024): app/src/inputs.rs (NEW, pure, tested) `InputHub`, run by app/src/sound.rs: one open input per endpoint with consumers (the preview's bridge, recording taps); the preview's open input feeds a recording tap through a lock-free ring (the audio thread only copies); any other input, or the preview's input once the preview closes it, opens a T024 capture stream kept while a consumer remains; each recording tap runs a `Follower` and pushes into `Recorder::audio(i)` with its pts; a disconnected input gives silence (the follower's gap) and is reopened when its endpoint is listed again
- [x] T026 [US1] Device source (FR-007, FR-013a, FR-024, edge cases; after T020, T023, T025): the source-attach hook for devices: `acquire(…, Recording)`, a tap of depth 2 feeding the feeder with the capture times, `input_range` = the session's range in use, then followed while recording (`Recorder::set_input_range`: Auto's inferred range comes after `Playing`, FR-027; the full-to-limited mapping is a `videobalance`, research R6), the plan's size and rate from the session's mode (the preview's mode and range when it is the preview's device; else the preview's default mode, spec #3 FR-008, until US4's T057); a device not open at Start (the preview hidden, or not the preview's) is acquired for the recording and Start waits for its `Playing` and range (at most 5 s, else refused "No source to record"); each `Input` entry of `recording.sources` recorded through T025 (`record_input`), and `AudioSourceKind::Device` removed from crates/settings (FR-018: nothing follows the video source; a `device` kind in a file is dropped as unknown, rule 4); System and `App` tracks left out of the plan until T052; on stop the tap is dropped and the session released; device unplugged: `SourceMissing`, the feeder holds the last frame, the hub's reopen restores the tap and sends `SourceBack` (FR-013a); the preview hidden while recording its device keeps the session and its "Preview hidden" state adds "Recording continues" (spec #6 FR-008); the preview switching device keeps the recorded one open
- [x] T026a [US1] Panel closes at start (FR-003, US1 #2; after T020): app/src/recording.rs's `Starting` → `Started` also gives `Command::ClosePanel` (not on a refusal or a failure), tested; app/src/app/recorder.rs closes the Record panel (`set_record_open(false)`)
- [x] T027 [US1] Preview locks (FR-024, US1 #7; after T023): app/src/preview.rs refuses `ChooseMode` and `ChooseRange` while the toolbar's device is the one recorded (`set_recorded(Option<id>)`, set by the device source from Start to the device's release; also while hidden), tested; app/ui/components/toolbar.slint shows Mode and Color range locked (a lock in place of the chevron, no menu) with the tooltip "In use by the recording"; texts in the pt-BR catalog
- [x] T028 [US1] Devices tab (FR-006, FR-007, FR-014; after T019, T026): app/src/record_panel.rs (NEW) builds the device rows for Slint (name; under it the mode it will record in and its tags, as the toolbar's device menu; the **Preview** tag on the preview's device; the chosen one with the orange check); in app/ui/components/record-panel.slint **Source** has the tab row in the settings panel's tab style (no icons) with **Devices** (the other tabs come in US2) and the rows, "No devices" with the line "Connect a video device" (the existing texts `preview-no-devices` and `preview-no-devices-detail` in app/ui/texts.slint) when there are none; the choice saved as `recording.device` (`""` = follow the preview's device) and `recording.source = "device"`; default the preview's device; texts in the pt-BR catalog
- [x] T029 [US1] Audio category, first part (FR-016, FR-022; after T019, T026): `record_panel.rs` audio rows; in record-panel.slint **Audio** with the column heads **Source** and **Volume**, the **System** row (switch, volume slider with %, the "Except <apps>" or "Off" line; its apps button and capture come in US3, and the plan leaves System out until T052), then the added sources (name, kind "Input" under it, volume with %, remove button (`trash.svg`)); **+ Add** (`plus.svg`) under the last source with the **Inputs** group only (every audio input not in the list, by name, no automatic entry; the Apps group comes in T053), the chosen one joining above **+ Add**, disabled at 8 sources counting System with the tooltip "Up to 8 sources" (FR-017, FR-018); volumes saved (`system_volume`, `sources[i].volume`) and, while recording, sent with `Recorder::set_volume` at once; everything else locked while recording; texts in the pt-BR catalog
- [x] T030 [US1] Recording bubble (FR-034; after T020): crates/settings `BubbleKind::Recording` (file name `recording`) with rule 8 "a file without the kind `recording` places it last at the bottom right, pinned", and `overlay.recording` (`RecordingDisplay`: `time`, `size`, `time+size`, `rec`, default `time+size`, unknown reads as the default), tested; app/src/bubbles.rs and app/ui/components/info-bubbles.slint lay out the new kind (the orange **REC** tag, the accent fill with its ink in the mode tags' shape, then the time, the size or both, `00:12:34 · 1.4 GB`), shown only while recording, with the bubbles' pin, corner, drag and order (spec #6) and a display menu like the others' (**Time**, **Size**, **Time and size**, **REC only** with the tag alone, saved through `SettingChange` as the other displays); texts in the pt-BR catalog
- [x] T031 [US1] Record hotkey (FR-035, FR-001; after T020): crates/settings `hotkeys.record` (default `Ctrl+Shift+F10`, the screenshot spec's rules; until T062 the existing "Taken" rule applies); app/src/hotkeys.rs registers it; when not recording it starts as **Start** does (`Start { from: Hotkey }`, data-model.md "Recording"), the window left as it is; a refused or failed start shows the main window (from the tray or minimized) with the Record panel open and the notice; while starting it cancels, while recording it stops; tests in recording.rs; the Hotkeys category in settings-panel.slint gains the **Record** row; the dock's Record tooltip names the key ("Record (Ctrl+Shift+F10)") as the screenshot button's; texts in the pt-BR catalog
- [x] T031a [US1] Start and stop sounds (FR-035a; after T031): the maintainer's `record-on.wav` and `record-off.wav` into app/sounds/; `audio::sound::Sound::RecordStart` and `RecordStop` in the sound player; the machine's `Started` plays the start sound and every move from `Recording` to `Finishing` the stop sound (a `PlaySound` command), tested
- [x] T031b [US1] A refused or failed Start's notice button (FR-035b; after T031a): app/src/recording.rs stops sending `OpenPanel` for a refusal or a failed start (from the button and the hotkey; `OpenPanel` stays for the tray's Stop when idle), tested; app/src/notices.rs `RecordingRefused` and `RecordingNotStarted` get their action (`RecordingFolder` for the folder, free space, not writable and disk full; `RecordSource` for no source; `RetryRecording` for the encoder failed; none for no encoder and other errors) with tags, tested (labels, tags round trip); app.rs runs them (the settings panel on Folders, the Record panel on its source category, a `Start { from: Hotkey }`), the window shown for the first two; the target lit until the pointer passes over it or the panel closes (`Row` `flagged`, the hover tint: the folder row, the screenshot's **Settings** too, and the Devices list); texts "Choose source" and "Try again" with pt-BR
- [x] T032 [US1] `[record]` stats line (contracts/stats.md, research R19; after T026): app/src/stats.rs prints every 5 s while recording `[record] t=… src=… enc=… WxH@fps kbps=… pushed=… repeated=… tapdrop=… queue=… size=… audio=…` from `Recorder::stats()`, the tap's drops and each follower's ratio; tests for the line's format
- [x] T032a [US1] A/V alignment at the file's start (SC-003; found in T033, measurements/latency.md "SC-003: A/V sync with the sync video"; after T026): a flash and a beep pushed with identical times read back with the beep +21.4 ms late (`avenc_aac`'s 1024 priming samples played: the audio track's edit list starts at `media_time = 0`) and, with `x264enc`, the picture 33.3 ms late as well (an empty edit for the B-frames' composition offset); crates/record/src/pipeline.rs makes every track start at the recording's zero in the plain MP4 (and in the fragmented file as far as its format allows) for any encoder, B-frames or not (the mechanism chosen in the code: the encoder's priming trimmed by the edit list or clipping, the video's composition offset cancelled, or B-frames off where that is the only way; research R4 updated with the choice); tests in crates/record/tests/pipeline.rs: a flash-and-beep source (from `target/t033/scratch-flash-beep.patch`) read back within ±2 ms with `x264enc` and, ignored, `nvh264enc`; then the 15 s CachyOS-HDMI run again (expect ≈ +25 ms, the source's own)
- [ ] T033 [US1] (maintainer) Windows with the ezcap and the PS5: quickstart checks 1, 2 (without the tray icon and taskbar badge, which wait for US5), 3 (10 kills) and 4; a stopped recording plays in VLC, the Windows Media Player app and Firefox (SC-004); preliminary latency runs (SC-001) windowed and fullscreen with and without recording, with the card's audio only (System records from T052; the full SC-001 run is in T055 and T056), glass-to-glass once with a recording running, SC-002's 30 min of the ezcap, SC-003's 60 min sync run; unplug and replug the card mid-recording (FR-013a); record in measurements/latency.md and measurements/acceptance.md; then the same on CachyOS by the agent over SSH (the maintainer only looks at the preview and the files), before the ezcap moves

**Checkpoint**: the MVP: the card records on both systems with its audio, within the latency
budget, and a killed recording still plays.

---

## Phase 4: User Story 2 - Record a screen or a window (Priority: P1)

**Goal**: screens and windows as Record panel sources (listed with images on Windows, the
system's picker on Linux), borderless with the cursor, and **View in preview**.

**Independent Test**: quickstart checks 5, 6, 6a, 7 (Windows) and 8 (CachyOS).

- [x] T034 [P] [US2] Listing (research R7, contracts/platform.md "Screens and windows"; after T003): crates/platform/src/capture.rs (NEW) with `Screen`, `Window`, `Rgba`, `WindowState`, `screens()`, `windows()`, `window_state(handle)`; Windows in crates/platform/src/windows/capture.rs: `QueryDisplayConfig` for each active target's `monitorFriendlyDeviceName`, `monitorDevicePath`, resolution and refresh, the desktop position (for "Screen N", decided after T003), the current `HMONITOR`; `EnumWindows` kept when visible, titled, not cloaked (`DWMWA_CLOAKED`), not `WS_EX_TOOLWINDOW`, without an owner or with `WS_EX_APPWINDOW`, not CapturaX's process; icon from `WM_GETICON`, else the class icon, else the executable's (`SHGetFileInfoW`) at 32 × 32 RGBA; `IsIconic`; the app key per research R13; Linux returns empty lists and `None`; the window filter as a pure function over the read attributes, tested
- [x] T035 [P] [US2] Thumbnails (research R21, contracts/platform.md; after T003): crates/platform/src/windows/thumbnails.rs (NEW) `Thumbnails::start(on_image)` / `set(items)`: a worker capturing one WGC frame per item every 2 s while items are set (`IsBorderRequired = false`, `IsCursorCaptureEnabled = false`), at most 4 at a time, copied to a staging texture and scaled on the CPU to at most 320 px wide RGBA; an empty list stops capturing (FR-009); Linux: absent (the portal card uses the stream's first frame)
- [x] T036 [US2] Windows screen session (research R7, contracts/record.md `ScreenSession`; after T004, T005, T022): crates/capture/src/screen.rs (NEW) `ScreenSource::Monitor { handle }` and `Window { handle, title_bar }` → `d3d12screencapturesrc capture-api=wgc show-border=false show-cursor=true` with `monitor-handle` or `window-handle` and `window-capture-mode=client` (or `default` when `title_bar`, FR-011a), `tonemap=reinhard`, `d3d12convert add-borders=true` into the fixed `width × height` as NV12 limited range (FR-012), then `d3d12download` before the encoders T004 found needing it (the recording's encoder chain is chosen with the plan); `ScreenEvent::Playing/Lost/Error` as T005 found; `tap()` as T022's; and in crates/record/src/pipeline.rs the D3D12 video input (contracts/record.md `VideoInput`: an `appsrc` with `memory:D3D12Memory` NV12 caps, already scaled and limited range, so no `videoconvert`), with `d3d12download` only before the encoders T004 found needing it; checked by hand on Windows (pipeline tests cover the raw path only)
- [x] T037 [P] [US2] Portal (research R9, contracts/platform.md "Screen sharing portal"; after T002): crates/platform/src/linux/screencast.rs (NEW) through `zbus`: `ScreenCast::available()` (the portal exists and has ScreenCast), `start(token, on_event)` with `CreateSession`, `SelectSources` (`types = MONITOR | WINDOW`, `multiple = false`, `cursor_mode = EMBEDDED`, `persist_mode = 2`, the saved `restore_token`), `Start`, `OpenPipeWireRemote`; events `Started { cast, token }`, `Cancelled`, `Closed` (the session's `Closed` signal), `Unavailable`, `Failed`; `close()`; Windows: `available()` false and `start` reports `Unavailable`
- [x] T038 [US2] Portal screen session (research R9; after T036, T037): crates/capture/src/screen.rs `ScreenSource::Portal { fd, node }` → `pipewiresrc fd=<fd> path=<node> always-copy=true ! videoconvert ! videoscale add-borders=true` into the fixed size, NV12 limited range; check on CachyOS over SSH with a test cast that the session plays and taps
- [x] T039 [US2] Plan rules for screens and windows (data-model.md "Recording settings in effect"; after T017): app/src/recording.rs: a screen or window records at its native size and refresh until US4's choices (T058 adds them), the size fixed at Start, rounded to even; the shown names (a screen's model; "Screen N" by desktop position, left to right then top to bottom, for screens without a model or sharing one; a window's title, a portal source's name else "Screen" or "Window") as a pure function; tests
- [x] T040 [US2] Screen and window sources (FR-011–FR-013a, FR-014; after T020, T034, T036, T038, T039): the source-attach hook for screens, windows and portal casts in app/src/app.rs: opens the `ScreenSession` at the plan's size, taps it into the feeder; a recorded window polled with `window_state` every 250 ms: minimized → the feeder holds (and the viewed state, T043), gone → `WindowClosed` ("Window closed"); a screen's `Lost` → `SourceMissing`, rebuilt with the new `HMONITOR` when `screens()` lists the same `monitorDevicePath` again → `SourceBack`; the portal's `Closed` → `SharingStopped`; FR-014: a screen saved as `recording.screen` (its path) with `recording.source = "screen"`; a window never saved; with no matching screen or after a window choice the tab and choice fall back to the device
- [x] T041 [US2] Screens and Windows tabs (FR-006, FR-008, FR-009, FR-011a; after T028, T034, T035): `record_panel.rs` card models (image, name, resolution, refresh rate and aspect tags for screens; app icon, title and size for windows, a minimized window's app icon in place of the image); in record-panel.slint the **Screens** and **Windows** tabs (Windows only) with the three-column card grid, the chosen card with the soft orange fill and an orange check badge, and the **Title bar** switch at the right of the tab row on the Windows tab (saved as `recording.title_bar`); lists refreshed while the tab shows (windows every 2 s, screens every 3 s) keeping the cards' places; `Thumbnails::set` with the shown tab's items and empty when the tab, category or panel is not shown; texts in the pt-BR catalog
- [x] T042 [US2] Screen or window tab, Linux (FR-006, FR-010; after T028, T037, T040): in record-panel.slint the Linux tabs **Devices** and **Screen or window**; **Choose** opens the picker at once; after a choice a card with the stream's first frame, its name or kind and **Change**; cancelling keeps the previous source; the stream stays open while the panel shows the card and is reused by Start, closed when the panel closes and nothing records; the token saved to `recording.portal_token` at every `Started`; where `ScreenCast::available()` is false, "Screen capture is not available on this desktop" with the line "Record a device instead" and no button (FR-010); texts in the pt-BR catalog
- [x] T043 [US2] View in preview (FR-015, research R17; after T040): `ScreenSession::view(on_frame)` (a depth-1 tap downloaded and converted to NV12 `capture::Frame`s with the recording's session number) and the same for a recorded device that is not the preview's (through its session); app/src/app.rs feeds the preview's video thread from the viewed source while **View in preview** is on, the preview's own session untouched; the footer's button reads **View in preview** / **Back to preview**, hidden when the source is the preview's device; recording's end returns to the preview; a minimized viewed window shows the "Window minimized" state (app/ui/components/state-message.slint) and a missing device or screen its disconnected state (FR-013a); the toolbar names the viewed source with its selects disabled; texts in the pt-BR catalog
- [X] T043a [US2] Record button popover and icon footer (FR-001a, FR-003; after T043): the footer's
  buttons become 44 px icon buttons with tooltips and accessible labels (`player_play` on the
  accent, disabled while starting with the tooltip "Starting…"; `eye` / `eye_off` toggled for View
  in preview / Back to preview; `player_stop` on red; the Record key in Start's and Stop's
  tooltips), the Tabler `player_play`, `player_stop`, `eye`, `eye_off` SVGs added to
  app/ui/assets/icons; one component for the button group shared by the footer and the popover;
  in app/ui/main.slint the Record button's popover to its left (300 ms rest, kept over the button,
  the gap and the popover, closed 400 ms after; right press; touch hold 500 ms, tap outside
  closes; the button's tooltip hidden while open; not while a panel is open, closed when one opens
  or the chrome hides; no keyboard focus), its start through the Record key's path (FR-035,
  FR-035b); preview file updated; texts in the pt-BR catalog
- [x] T044 [US2] (maintainer) Windows: quickstart checks 5, 6, 6a and 7 (SC-007 once, with T041's runs: the maintainer waived the ten tries on 2026-12-04; SC-008 with the 5 monitors and the windows open; SC-002's 30 min screen run with the monitor off and on, by the agent with DDC/CI), an HDR screen's colors by eye (no HDR screen here: not checked), and the latency run while recording a 1080p60 screen (SC-001, 5 min each, scripted); record in measurements/acceptance.md and measurements/latency.md
- [ ] T045 [US2] (maintainer) CachyOS: quickstart check 8; the agent runs the app over SSH and checks the files, the maintainer picks in the system's picker and stops the sharing from KDE's indicator; record in measurements/acceptance.md

**Checkpoint**: screens and windows record on Windows, the portal on CachyOS, View in preview
works.

---

## Phase 5: User Story 3 - Record the computer's sound per app (Priority: P2)

**Goal**: System leaves out the apps the user switched off (Discord), apps with their own source and CapturaX; inputs and apps
join as their own named tracks; volumes apply live.

**Independent Test**: quickstart checks 9–11 on both systems.

- [x] T046 [P] [US3] App watcher, Windows (research R10, R13, contracts/platform.md "Apps"; after T034): crates/platform/src/windows/apps.rs (NEW) `AppWatcher::start(on_apps)`: the audio sessions of every active render endpoint (`IAudioSessionManager2`, read every 500 ms: a session's state changes are not notified per app; `OnSessionCreated` is T049's), their process ids mapped to the top-most ancestor with the same executable (the process tree from `Toolhelp32`), keyed per R13 (executable lowercase without `.exe`), **Playing** when a session is active, **Open** for other sessions and for apps with a T034 window; names from the executable's `FileDescription`; icons from the executable (64 px, T041's cached icons, R13); CapturaX never listed; reports at most every 500 ms; `app_icon(key)`; the ancestor mapping as a pure function over a process table, tested
- [ ] T047 [P] [US3] App watcher, Linux (research R11, R13; after T002): crates/platform/src/linux/apps.rs (NEW) from the PipeWire thread's `Stream/Output/Audio` nodes grouped by `application.process.binary` (else `application.name`), each key read from the node, else from its client (`client.id`; research R11, probe P5), name from `application.name`, **Playing** for a node in state `running`, **Open** otherwise; icon from `application.icon-name` looked up in the icon theme (`XDG_DATA_DIRS`, PNG, SVG through `resvg`), else none; CapturaX's nodes never listed; the grouping and the theme lookup order as pure functions, tested
- [x] T048 [US3] Known apps (data-model.md "Known app", FR-020; after T009): a pure module in app/src/record_panel.rs merging the watcher's apps with `recording.apps` (apps seen playing are added and saved; saved ones not running are **Closed**), `own_track` from the `App` entries of `recording.sources`, ordered Playing, Open, Closed, then by name; the excluded keys and own-source keys that are neither running nor saved listed too, as **Closed**, named by the key with a capital; a Closed app's icon from a lookup the caller passes (`platform::apps::app_icon`, cached); no default exclusion (maintainer, 2026-12-04: crates/settings `DEFAULT_EXCLUDE` removed, a missing `exclude` is empty, contracts/settings-file.md rule 5); tests
- [x] T049 [US3] Windows process loopback (research R10, contracts/platform.md "Audio capture"; after T006, T046): crates/platform/src/windows/audio/loopback.rs (NEW) `CaptureTarget::System { exclude }`: one `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE` stream per app with an audio session except the excluded keys and CapturaX, with the old app's `plan_captures` rule (a tree holding an excluded process is captured through its children's trees instead; reused from `old/capturax-react/src-tauri/src/audio/apps.rs`) as a pure function with tests; `PartAdded`/`PartRemoved` as sessions come and processes exit; `CaptureTarget::App(key)`: one include stream (or one per tree after the rule); samples with their QPC capture times; Windows system sounds are in no stream (R10's known limit)
- [ ] T050 [US3] PipeWire System and app capture (research R11; after T007, T047): crates/platform/src/linux/pipewire.rs: `CaptureTarget::System { exclude }` creates the app's own sink (`support.null-audio-sink`, `node.name=capturax.system.<n>`, `media.class=Audio/Sink`, `node.passive=true`, `node.virtual=true`, no `priority.session`) and links the output ports of every app node in System to it (`link-factory`), re-linking as nodes come and go, never CapturaX's; one input stream on its monitor; `CaptureTarget::App(key)`: one input stream per app node with `target.object` = the node's serial, summed as parts; the sink and links removed on `close()`; the link rule as a pure function, tested
- [x] T051 [US3] System parts in the recorder (research R10, contracts/record.md; after T014): crates/record/src/pipeline.rs `Plan.system_parts`: System's `appsrc`s go into a System `audiomixer` whose output is the System source (its volume and tee); `AudioInput::add_part(id)` / `remove_part(id)` add and remove mixer inputs while playing; a pipeline test adds and removes parts while recording and the track stays continuous
- [x] T052 [US3] Audio routing for System and apps (FR-019, FR-021, FR-022; after T025, T049, T050, T051): app/src/audio.rs opens `Capture` for System (when `recording.system` is on, exclusions = `recording.exclude` + the keys of `App` sources) and for each `App` source; each capture's parts go through one tap thread, a follower per part (their packets are not aligned; research R10), and `PartAdded/Removed` map to `add_part/remove_part` (the recorder's parts move from `Plan.system_parts` to `Track.parts`: Windows System and apps, Linux apps); the plan (app/src/recording.rs) now includes System as the second track when on, then the sources in list order (T029's restriction removed); tests for the track order and exclusions
- [ ] T053 [US3] System row, + Add and source rows (FR-016–FR-018; after T029, T048, T052): in record-panel.slint the System row gains the apps icon button (`apps.svg`, Tabler, tooltip "Choose apps") and its line "Except Discord" (the excluded apps' names, joined), "Off", or none while on with no app excluded; T029's **+ Add** menu gains the **Apps** group (playing or open apps, then the ones seen before); an app joins with its kind "App" and its icon; an app added leaves System; texts in the pt-BR catalog
- [ ] T053a [US3] A window's own sound (FR-018a, US3 #8; after T041, T053): app/src/record_panel.rs a pure `window_audio(saved: &Recording, app_key)` giving the list a window starts with (System off, one `App` source for the key at 100 %), tested; app/src/app/record_cards.rs `pick_record_window` sets that list as an override in `Recordings` (not saved), every Audio change while a window is chosen edits the override and never `recording.system`/`recording.sources`, another window replaces it, a device or screen pick drops it (the Audio rows show the saved list again); the recorder's plan reads the override when present; tests for the reset and the restore
- [ ] T054 [US3] Choose apps (FR-020; after T048, T053): app/ui/components/choose-apps.slint (NEW) over the panel: the heading "Apps in system audio", the line "Apps switched off stay out of the recording", the list (icon, name, tags on the right: **Own track**, then **Playing**, **Open** or **Closed**; a switch, on = in System; an app with its own source has its switch off and disabled), a field that adds an app by its executable name, **Done**; switches update `recording.exclude` and save; locked while recording; a preview file in app/ui/previews; texts in the pt-BR catalog
- [ ] T055 [US3] (maintainer) Windows: quickstart checks 9, 10 and 11 (SC-006 ten times each; the agent reads tracks and titles with `gst-discoverer-1.0` and measures the volume step's delay in the file); the maintainer plays Spotify and Discord, speaks, listens and opens the file in the editor; then the full SC-001 run as the spec's method gives it (the ezcap at 1080p60, H.264 automatic, System and the card's audio, windowed and fullscreen, with and without recording) as the quickstart's scripted **long block** (5 min per run, one 10-minute recording, the PS5 playing a gameplay video; the agent runs it alone, the maintainer only sets it up), whose recording is also T061's check 13; record in measurements/acceptance.md and measurements/latency.md
- [ ] T056 [US3] (maintainer) CachyOS: quickstart checks 9–11 by the agent over SSH (apps started and files checked over SSH), the maintainer only listens; then the full SC-001 run as in T055's long block, by the agent over SSH; record in measurements/acceptance.md and measurements/latency.md

**Checkpoint**: per-app sound and named tracks on both systems.

---

## Phase 6: User Story 4 - Choose the quality (Priority: P2)

**Goal**: Mode and Color range (or Resolution and FPS), Codec with its encoder tag, and Bitrate
automatic or manual with the size estimate.

**Independent Test**: quickstart checks 12–14.

- [ ] T057 [US4] Device mode for recording (FR-024; after T026): a device the preview does not use opens for the recording in `devices.<id>.record_mode` (`""` = the preview's default mode, spec #3 FR-008) and `record_range`; app/src/recording.rs's plan uses them; tests
- [ ] T058 [US4] Screen resolution and FPS (FR-023, data-model.md "Recording settings in effect"; after T039): app/src/recording.rs: the offered heights (Native (Np), then 1440p, 1080p, 720p below native) and rates (Native (N), then 120, 60, 30 below native); the chosen height with the width keeping the source's aspect, rounded to even, never above native; the chosen FPS when lower than native; tests
- [ ] T059 [US4] Quality category (FR-023–FR-026; after T019, T057, T058, T011): in record-panel.slint **Quality** as setting rows: **Source** (its name; the **Preview** tag on the preview's device); for a device **Mode** with the toolbar's Mode select and menu (the same component and look: Automatic and Modes groups with their tags) and **Color range** (Auto, Full, Limited, segmented), both showing the preview's values with a lock icon and the tooltip "In use by the preview" when the preview uses the device; for a screen or window **Resolution** and **FPS** (T058); **Codec**: one item per format the table holds, each and the select with its tag **NVIDIA**, **AMD**, **Intel** or **Software**, H.264 by default, H.264 Software while the table is probing; **Bitrate**: an **Automatic** switch (on by default) and a Mbps field (1–150), the line "≈ X GB per hour" (T010, with the plan's audio track count) updated at once; choices saved to `recording.*` and `devices.<id>.record_*`; everything locked while recording (FR-004); texts in the pt-BR catalog
- [ ] T060 [US4] Encoder failure (FR-025 edge case; after T020, T059): when the encoder fails at Start the notice "The encoder failed to start" shows, `mark_failed` removes it, the Codec list shows the next entry for that format (or drops the format), and nothing records; a test in app/src/recording.rs
- [ ] T061 [US4] (maintainer) Windows: quickstart checks 12, 13 (SC-005: 10 min of game footage, size within ±15 % of the estimate; the file of T055's long block, not a new run) and 14 (SC-010, `CAPTURAX_ENCODER=software` 1080p30); CachyOS checks 12–14 by the agent over SSH; record in measurements/acceptance.md

**Checkpoint**: every quality choice works and the estimate holds.

---

## Phase 7: User Story 5 - Status outside the window and the keys (Priority: P3)

**Goal**: tray and taskbar show the recording, the tray's Record item, shared hotkeys and the
recording screenshot.

**Independent Test**: quickstart checks 15 and 16.

- [ ] T062 [US5] Shared keys (FR-036, research R14, data-model.md "Hotkey binding"; after T031): crates/settings hotkey rule 7 "two actions may now share a key" (the "Taken" refusal removed), tested; app/src/hotkeys.rs registers each distinct key once and a press runs every action bound to it in table order `screenshot`, `recording_screenshot`, `record`; tests for the dispatch; `hotkeys.recording_screenshot` (default `""`) and its **Recording screenshot** row in the Hotkeys category; texts in the pt-BR catalog
- [ ] T063 [US5] Recording screenshot (FR-036, research R18; after T014, T062): crates/record `Recorder::still(on_still)`: a one-shot tap before the encoder gives the next frame at the recording's resolution, downloaded if in GPU memory, as a `capture::Still`; app/src/screenshot.rs saves it as spec #5 does (PNG in the screenshots folder, clipboard, notice, flash, sound, file name pattern); refused with a notice when not recording ("Not recording"); one key on both screenshots gives two PNGs, one notice each, the clipboard holding the last; texts in the pt-BR catalog
- [ ] T064 [P] [US5] Tray (FR-037, FR-038, research R15, contracts/platform.md "Status"): crates/platform tray on both systems: `Tray::set_recording(bool)` switches the icon (the app icon with a red dot, a new variant from app/src/icon.rs) and the menu item **Record** / **Stop recording**; `TrayEvent::Record`; app/src/app.rs: not recording → show the main window with the Record panel open; recording → stop; texts in the pt-BR catalog
- [ ] T065 [P] [US5] Taskbar badge (FR-038, research R15): crates/platform/src/taskbar.rs (NEW) `set_taskbar_recording(window, recording, description)`: Windows `ITaskbarList3::SetOverlayIcon` with a red dot icon and "Recording" (crates/platform/src/windows/taskbar.rs NEW); Linux no-op; app/src/app.rs sets it with the recording state; the description in the pt-BR catalog
- [ ] T066 [US5] (maintainer) Windows: quickstart checks 15 and 16, the tray icon and taskbar badge parts of check 2 (US5 #1, #2); CachyOS: the tray icon and menu by the agent over SSH, the maintainer looks; record in measurements/acceptance.md

**Checkpoint**: every story done.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T067 [P] Docs: README (recording, the Record panel, the recordings folder, `CAPTURAX_ENCODER=software` in troubleshooting, the GStreamer plugins used per research R20), AGENTS.md "Status", docs/product.md Spec column for F5, F15–F17, F20–F27, F48, F50, F51, docs/roadmap.md #9 done (with #7 and #8 merged into it) and its links
- [ ] T068 (maintainer) Edge cases and look: quickstart checks 17 (below 1 GB free, disk filled mid-recording) and 18 (640 × 360, both themes, both languages); tray **Quit** and closing to the tray while recording; the CachyOS screenshots of the same by the agent for the maintainer to look at; record in measurements/acceptance.md
- [ ] T069 Handoff and acceptance summary in measurements/acceptance.md (SC-001–SC-011); the maintainer accepts against User Stories 1 to 5 on both systems (SC-011); the branch is ready for the pull request

---

## Dependencies & Execution Order

- **Setup (Phase 1)**: T001 and T002 first (T002 in parallel). The probes run early, grouped by
  machine: T003–T006 in one Windows session with the maintainer (they capture the screen and play
  sound), T007 by the agent on CachyOS, T008 with the maintainer. Each probe gates only the tasks
  it names: T003 → T034, T035, T036; T004, T005 → T036, T040; T006 → T046, T049; T007 → T050;
  T008 → T014.
- **Foundational (Phase 2)**: T009, T010, T011, T012, T013, T016 in parallel; T014 after
  T010–T012 (and T008); T015 after T014; T017 after T009 and T010; T018 then T019; T020 after
  T011, T014, T016, T017, T019; T021 after T016. Blocks every story.
- **US1**: T022 and T024 in parallel; T023 after T022; T025 after T013 and T024; T026 after
  T020, T023, T025; T027 after T023; T028, T029 after T019 and T026; T030, T031 after T020; T031a after T031; T031b after T031a; T032
  after T026; T032a after T026; manual T033 last.
- **US2** (after Foundational; T036 and T043 reuse US1's tap T022, T041 extends US1's tab row
  T028): T034, T035, T037 in parallel; T036 after T004, T005, T022; T038 after T036, T037; T039
  after T017; T040 after T020, T034, T036, T038, T039; T041 after T028, T034, T035; T042 after
  T028, T037, T040; T043 after T040; T043a after T043; manual T044, T045 last.
- **US3** (after Foundational; T052 and T053 extend US1's T025 and T029): T046, T047 in
  parallel; T048 after T009; T049 after T006, T046; T050 after T007, T047; T051 after T014; T052
  after T025, T049, T050, T051; T053 after T029, T048, T052; T053a after T041, T053; T054 after T048, T053; manual T055,
  T056 last.
- **US4**: T057 after T026; T058 after T039 (US2); T059 after T019, T011, T057, T058; T060
  after T020, T059; manual T061 last.
- **US5**: T062 after T031; T063 after T014, T062; T064 and T065 in parallel at any point after
  T020; manual T066 last.
- **Polish** after the stories.
- Shared files: crates/settings/src/model.rs, app/src/app.rs, app/src/record_panel.rs,
  app/ui/components/record-panel.slint and the pt-BR catalog are edited by many tasks; in one
  working copy those tasks run one after another.

### Parallel example (Foundational)

```text
T009 settings    T010 bitrate + names    T011 encoder table    T012 feeder    T013 follower    T016 folders
```

### Parallel example (US2)

```text
T034 listing    T035 thumbnails    T037 portal
```

### Parallel example (US3)

```text
T046 app watcher (Windows)    T047 app watcher (Linux)
```

## Implementation Strategy

1. Setup and the probes; update research and the plan wherever a probe changes a decision, and
   stop for the maintainer if P4 fails.
2. Foundational: the pure parts with their tests first (settings, bitrate, names, encoders,
   feeder, follower, state machine), then the pipeline and its tests, then the panel shell and
   the recorder's wiring. Commit the pure and unwired parts after the checks pass.
3. US1 as the MVP: the tap, the hub and the input hub, then the device source, tab, audio rows,
   locks, bubble and hotkey; measure SC-001–SC-004 on both systems before going on (batch the
   ezcap's checks on each PC).
4. US2: listing, thumbnails and the Windows session, then the portal; the tabs and View in
   preview; checks on both systems.
5. US3: app watchers, per-app capture on both systems, System parts; the rows, + Add and Choose
   apps.
6. US4: the quality rules and the Quality category; encoder failure.
7. US5: shared keys, recording screenshot, tray and taskbar.
8. Polish: docs, edge cases, look, languages, handoff and acceptance.
