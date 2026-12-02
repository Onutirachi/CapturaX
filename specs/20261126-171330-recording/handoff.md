# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phases 1 and 2 are done (T001–T021, one commit each), with fmt, clippy and tests green on
Windows (T009–T017 on CachyOS too). Phase 3: T022, T023 and T024 are done, green on Windows and
CachyOS. The CachyOS clone is at `89e7388` (reset from a bundle) with T024's diff applied
uncommitted; `git checkout -- . && git clean -fdq crates/platform/examples && git fetch
/tmp/capturax.bundle <branch> && git reset --hard FETCH_HEAD` from a new bundle cleans it (check
`git status` first: the auto-mode classifier refuses the reset until it sees nothing would be
lost). `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in `deny.toml`).

## Done in the last session

- T024: `platform::audio::Capture` (crates/platform/src/audio.rs) with `CaptureTarget`,
  `CaptureEvent`, `CaptureSamples` as contracts/platform.md (annotated: `Opened`'s format is
  the device's, `Error` is final). An `Input` is an input-only session on the existing
  machinery: Windows `Session::open_input` runs only the `audio-in` thread, shared; Linux
  `Sides::InputOnly` on the `pipewire` thread, a stream named "Recording input" with
  `media.role=Production`, `node.latency=1024/48000` and no `node.group`. `System` and `App`
  report `Error(AudioError::Unsupported)` (new variant; the app maps it as `Failed`) then
  `Closed`. Tests: event mapping, unsupported targets, a missing input is `Gone` (opens WASAPI /
  PipeWire for real). New example `audio_capture` (events, rate, capture-time stray, close time).
- Probed: Windows on the ezcap's HDMI input, opened in 17 ms, 48 kHz steady, capture times
  stray ≈ 25 ppm (the follower's job), `Closed` 11 ms after close. CachyOS on the C920's mic:
  opened in 196 ms, quantum 1024, USB unbind → `Error(Gone)` in ≈ 70 ms. There the capture
  times drift ≈ +10 ms against the frames in the first 2 s, then hold (the stream's delay
  settling): watch the start of a recording's sync in T025 and T033.

## Done earlier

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

Phase 3 (US1): T025 (input hub, on T024's `Capture`); T027 (preview locks) can go now (after
T023); T026 (device source) after T025.
