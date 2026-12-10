# Implementation Plan: Recording

**Branch**: `feat/20261126-171330-recording` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/20261126-171330-recording/spec.md`

## Summary

A recording is one GStreamer pipeline per file, in a new crate `crates/record`: raw video and
audio come in through `appsrc`s, stamped on the one monotonic clock the preview already uses; a
hardware encoder (or x264) and AAC per track go into `mp4mux` writing a fragmented MP4 that is
copied into a plain MP4 after stop, without re-encoding (research R3, probed). Track 1 is the mix, then System, then each
source, each titled.

Sources never open twice (constitution III). A device stays one capture session; the recording
adds a **tap** (a `tee` branch with a leaky queue) after the decoder, so the preview branch never
waits (R1, the spike's T013 shape). A new **source hub** in the app holds sessions while any
consumer (preview, recording, later the live) needs them. Screens and windows are their own
capture sessions: Windows Graphics Capture through `d3d12screencapturesrc` (borderless, cursor,
client area, HDR tonemap) listed by the platform layer with WGC preview images (R7, R21); on Linux
the ScreenCast portal with a kept restore token and `pipewiresrc` (R9). A **feeder** repeats the
last frame when the source gives none, which covers minimized windows, unplugged devices and
screens that leave (R8).

Audio inputs share the preview's open input through a tap with capture times; each source goes
through a rate follower and the existing resampler onto the video's clock (R2, R12). System on
Windows is one process-loopback include stream per app summed in an `audiomixer`, which is how it
leaves out several apps (R10, the handoff's first research item); on Linux it is an app-owned
virtual sink linked to the apps in System (R11).

The Record panel is a second panel on the settings panel's skeleton, as the mockup shows, with a
pure recording state machine, hotkeys that may share a key, tray and taskbar status and a
recording bubble.

## Technical Context

**Language/Version**: Rust 1.99, edition 2024

**Primary Dependencies**: as before (GStreamer 1.28.8 through `gstreamer` 0.25, wgpu 30, Slint
1.18.1, winit 0.30, `windows` 0.62, `pipewire` 0.10, `zbus` 5). New: `gstreamer-audio` 0.25 and
`libc` (Linux, `crates/platform`); new `windows` features (research R20).

**Storage**: `capturax.toml`: new `[recording]` table, `devices.<id>.record_mode` and
`record_range`, two hotkeys, the recording bubble (contracts/settings-file.md). Recordings: MP4
files in the Recordings folder.

**Testing**: `cargo test` for pure logic (recording state machine, source hub, follower, bitrate
table and estimate, file names, encoder order, settings rules, hotkey dispatch) and pipeline tests
in `crates/record/tests` (test sources → software H.264 → temp file: tracks, titles, duration,
killed file, EOS within 2 s). Probes P1–P6 and the manual checks in quickstart.md.

**Target Platform**: Windows 11; Linux (CachyOS, KDE Plasma 6.8 Wayland). X11: everything but
screens and windows, which show the "not available" state where the desktop has no picker
(FR-010, research R9).

**Project Type**: desktop app (Cargo workspace)

**Performance Goals**: SC-001 (median ready → presented +0.5 ms at most, p95 +1 ms, no extra
drops, glass-to-glass unchanged), SC-002 (≥ 99.5% frames over 30 min), SC-003 (±20 ms A/V after
60 min), SC-004 (ends within 2 s, plain MP4 after one copy, killed file plays to within 2 s), SC-008 (cards < 0.5 s,
images < 1 s).

**Constraints**: nothing added to the preview's present path; the tap's queue is leaky; no OS
call outside `crates/platform`; every text in both catalogs; down to 640 × 360; at most 8 audio
sources.

**Scale/Scope**: one panel with three categories and one dialog (Choose apps), one new crate, two
new capture kinds, three new audio capture kinds, the source and input hubs, 2 hotkeys, tray,
taskbar, bubble, a settings row.

No NEEDS CLARIFICATION remains. Items marked **to probe** in research.md are checked by the first
tasks before the code that depends on them.

## Constitution Check

*Constitution 1.2.0. Checked before research and again after design: passes, with the
justifications in Complexity Tracking.*

| Principle | How the plan complies |
|---|---|
| I. Preview latency | The recording taps the device after the decoder through a leaky 2-buffer queue (R1); encoding, muxing and file writes run on their own threads and pipelines; the present path is untouched. Budget and method: SC-001, measured on both systems (quickstart). |
| II. Simple by default | One source per recording. Defaults record the preview's device and System at a good bitrate with no setting touched. The GPU is chosen by a rule, not by the user (R4). Empty and error states with their next action: "No devices" with "Connect a video device", the X11 "not available" state with "Record a device instead", refused Start with the reason. |
| III. One native pipeline | Devices open once, shared by the hub (R1); audio inputs open once (R12). Capture, encoding and muxing are GStreamer. One monotonic clock for audio and video (R2). Hardware encoders first, x264 as fallback (R4). |
| IV. Platform layer | Listing, thumbnails, the portal, per-app audio, taskbar, free space: `crates/platform` (contracts/platform.md). `crates/record` and `crates/capture` take handles as integers. The boundary test (`app/tests/platform_boundary.rs`) gains `crates/record`. |
| V. Private and safe | No network. Files only in the chosen folder. |
| VI. Portable | Settings in the existing file; the portal token and known apps too. The plugins used are listed for the bundling spec (R20). |
| VII. Spec-driven, tested | Spec approved 2026-11-26/12-01. Pure logic unit tested; pipeline tests with test sources; manual checks listed. New dependencies justified (R20). |
| Technology constraints | Rust; GStreamer; fragmented MP4 while recording (R3); up to 8 sources, track 1 the mix; texts in both catalogs; H.264/HEVC/AV1. |
| Workflow | English; Conventional Commits without AI trailers; commits only after validation. |

## Design

### Video paths

```text
device:  source ! caps [! jpegparse ! dec] [! convert] ! tee ─┬─ appsink (preview, unchanged)
                                                              └─ queue(leaky,2) ! appsink ─▶ tap ─┐
screen:  d3d12screencapturesrc(wgc) | pipewiresrc ! convert/scale+borders ! tee ─▶ tap ─┤
                                                         └─ view tap (R17) ─▶ preview │
recording: feeder (R8: pts, repeat, drop) ─▶ appsrc ! [videoconvert→limited] ! enc ! parse ─▶ mp4mux
```

- `crates/capture/src/session.rs`: the `tee`, `tap()`, `set_presenting()` (contracts/record.md).
- `crates/capture/src/screen.rs` (NEW): `ScreenSession` for WGC monitors and windows and portal
  streams.
- `app/src/sources.rs` (NEW): the hub (data-model.md "Source hub"); the preview's
  `Command::Open/Close` go through it.
- Devices: the range in use and the mode come from the session; FR-024's locks keep the preview
  and the recording in one mode.

### Recording pipeline (`crates/record`, NEW)

- `encoders.rs`: the table, validation and order (R4); `CAPTURAX_ENCODER=software` forces the
  software entry (SC-010; documented in the README's troubleshooting, not in the UI).
- `bitrate.rs`: table and estimate (R5). `name.rs`: file names.
- `pipeline.rs`: builds R3's pipeline from a `Plan`; volumes; the still tap (R18); EOS; maps
  `filesink` errors to `DiskFull` / `NotWritable`; 1 s size ticks.
- `feeder.rs`: R8.
- Tests: `crates/record/tests/pipeline.rs`.

### Audio

- `crates/audio/src/follower.rs` (NEW): R2.
- `crates/platform`: `Samples::on_input` gains `captured`; `audio::Capture` with `Input`,
  `System`, `App` targets (contracts/platform.md); Windows `windows/audio/loopback.rs` (process
  loopback, sessions, process trees, R10); Linux `pipewire.rs` gains app nodes, the virtual sink
  and links (R11).
- `app/src/inputs.rs` (NEW): the input hub (R12, data-model "Audio routing"); `app/src/sound.rs`
  runs it and the recording taps; Windows System parts become mixer inputs.

### Screens, windows and apps in the platform layer

- Windows `windows/capture.rs` (listing, `window_state`), `windows/thumbnails.rs` (R21),
  `windows/apps.rs` (sessions + windows, icons), `windows/taskbar.rs`.
- Linux `linux/screencast.rs` (portal, R9), `linux/apps.rs` (PipeWire nodes, icon theme lookup).
- `files.rs`: `videos_folder`, `free_space`.

### App

- `app/src/recording.rs` (NEW, pure): the state machine (data-model.md "Recording") and the
  settings ↔ plan rules.
- `app/src/record_panel.rs` (NEW): the panel's models for Slint (device rows, screen and window
  cards with images, audio rows, apps list, quality rows, locks).
- `app/src/app.rs`: wiring (panel ↔ settings panel exclusion FR-005, dock button, hub, recorder,
  notices FR-032, View in preview FR-015, bubble FR-034, tray FR-037, taskbar FR-038).
- `app/src/hotkeys.rs`: shared keys, `record`, `recording_screenshot` (R14).
- `app/src/screenshot.rs`: the recording screenshot from `Recorder::still` (R18).
- `app/src/stats.rs`: the `[record]` line (contracts/stats.md).
- `crates/settings`: the new table and keys.

### UI (Slint)

- `components/record-panel.slint` (NEW): on `settings-panel.slint`'s skeleton (its column,
  surface, compact layout, which may be factored into a shared `panel-shell` component first);
  Source (tabs, device rows, card grid with the Windows tab's **Title bar** switch at the right of
  the tab row, Linux Choose card and the unavailable state), Audio (rows,
  System row, **Add device** and **Add app** buttons), Quality (setting rows reusing the toolbar's Mode select and menu,
  FR-023), footer.
- `components/audio-sheets.slint` (NEW): the sheets over the panel, one frame and row look for
  **Add device**, **Add app** (FR-017) and **Choose apps** (FR-020); the letter tile of an app
  without an icon (FR-016).
- `main.slint`: the dock's Record button, the recording bubble kind, toolbar locks.
- `components/settings-panel.slint`: Folders → **Recordings**; Hotkeys → **Record**,
  **Recording screenshot**.
- Icons (Tabler, MIT): `record` is a filled dot drawn as an SVG circle (the dock's), `apps`
  (Choose apps), `squares` (System's icon), `stack-2` (Mix), `grip-vertical` (a source's grip), `microphone` (an input's icon), `plus`, `trash`, `check`; any already present are
  reused.
- `app/lang/pt-BR/LC_MESSAGES/capturax.po`: every new text.

## Project Structure

### Documentation (this feature)

```text
specs/20261126-171330-recording/
├── spec.md
├── plan.md              # this file
├── research.md          # R1–R21, probes
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── settings-file.md
│   ├── platform.md
│   ├── record.md        # crates/record, capture and audio additions
│   └── stats.md
├── checklists/requirements.md
├── handoff.md
├── measurements/        # probes.md, latency.md, acceptance.md (during implementation)
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/record/                   # NEW: capturax-record (encoders, bitrate, names, pipeline, feeder)
├── src/{lib, encoders, bitrate, name, pipeline, feeder}.rs
└── tests/pipeline.rs
crates/capture/src/{session.rs, screen.rs (NEW)}
crates/audio/src/follower.rs     # NEW
crates/platform/src/
├── {capture, apps, taskbar}.rs  # NEW interfaces; audio.rs, files.rs, tray.rs additions
├── windows/{capture, thumbnails, apps, taskbar}.rs, windows/audio/loopback.rs   # NEW
└── linux/{screencast, apps}.rs  # NEW; pipewire.rs, tray.rs additions
crates/settings/src/model.rs     # [recording], record_mode/range, hotkeys, bubble kind
app/src/{recording, record_panel, sources, inputs}.rs   # NEW
app/src/{app, audio, sound, hotkeys, screenshot, stats, preview, ui, bubbles}.rs
app/ui/components/{record-panel, choose-apps}.slint   # NEW
app/ui/{main.slint, texts.slint, components/{settings-panel, dock, toolbar, info-bubbles}.slint}
app/ui/assets/icons/             # new Tabler icons
app/lang/pt-BR/LC_MESSAGES/capturax.po
app/tests/platform_boundary.rs   # covers crates/record
```

**Structure Decision**: one new crate, `crates/record`, for encoding and muxing: the live (spec
#10) reuses its encoder table, bitrate rules and feeder, and keeping GStreamer encoding out of the
app keeps the app's code to wiring and UI. Capture kinds stay in `crates/capture`, OS listing in
`crates/platform`, hubs and the state machine in the app.

## Decisions taken during planning

Maintainer, 2026-12-01, written into the spec's Clarifications first:

- **X11**: no own list of screens and windows; where the desktop has no picker (KDE on X11) the
  tab shows "Screen capture is not available on this desktop"; X11 leaves the acceptance; an own
  X11 list may come later if a need shows (research R9).
- **Title bar**: a window is recorded without its title bar and frame by default, as OBS; a
  **Title bar** switch on the Windows tab records the whole window (FR-011a, research R7).
- **Windows system sounds**: in no track, as in the old app (research R10).

## Complexity Tracking

| Item | Why needed | Simpler alternative rejected because |
|---|---|---|
| Custom rate follower before the AAC encoders (custom media code, constitution III) | SC-003: ±20 ms after 60 min; AAC counts samples, so device clock drift accumulates | `audiomixer`'s resync and `audiorate` click and do not cover the separate tracks (R2); it reuses the preview's tested resampler |
| Video feeder repeating frames (custom media code) | FR-013, FR-013a: keep the last frame while the source gives none | `videorate` cannot repeat without input; gaps break some players (R8) |
| Windows System as N process-loopback streams summed | FR-019: leave out several apps | Windows' exclude mode leaves out one process tree (R10) |
