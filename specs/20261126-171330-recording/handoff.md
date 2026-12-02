# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phases 1 and 2 are done (T001–T021, one commit each), with fmt, clippy and tests green on
Windows (T009–T017 on CachyOS too). Phase 3: T022–T025 are done, green on Windows and CachyOS.
The CachyOS clone is at `0f47c13` with T025's diff applied uncommitted (`/tmp/t025.patch`);
to clean it, fetch a new bundle, show with `git diff FETCH_HEAD --stat` that its changes are in
the new head (the auto-mode classifier refuses the reset until it sees nothing would be lost),
then `git checkout -- . && git clean -fdq app/src && git reset --hard FETCH_HEAD`. `cargo deny`
still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through `i-slint-core`, no fix
upstream; the maintainer decides whether to ignore it in `deny.toml`).

## Done in the last session

- T025: app/src/inputs.rs, the input hub (data-model.md "Audio routing", rewritten with the
  rules): pure, tested; recording taps on endpoints, the preview session's input (asked, live
  at its input's `Opened`, lost, closed and released at its `Closed` or after 1 s), capture
  events, the monitor's lists and a timer in; `Open`, `Close`, `Route { tap, None | Preview |
  Capture(n) }` out. An exclusive preview asked on a recorded input closes its capture stream
  first and waits for its `Closed` like an older session (`ClosingKind::{Preview, Sound,
  Capture}` replaces `own: bool`); a shared one lets the stream feed until the preview's input
  is live. `Gone` reopens when the endpoint is listed again; other errors retry after 2 s.
- app/src/sound.rs runs it: `Feed` and each capture stream's `CaptureFeed` hand packets to their
  routed `Taps`; `record_input(endpoint, AudioInput, zero) -> TapId` and
  `drop_record_input(tap)` wait for T026 (`expect(dead_code)`, as `RecordTap::ratio` for T032).
  New `UserEvent::Capture { number, event }`; app.rs ticks `tick_inputs` / `next_inputs`.
- app/src/sound/tap.rs: `RecordTap` (thread, bounded `std::sync::mpsc` channel plus a buffer
  pool: the audio thread copies only, no new dependency), the `Follower`, and `Track`: the track
  is continuous from the recording's zero (cut before zero or overlap, silence for gaps, and
  silence up to 200 ms behind real time when no samples come, so the mux never waits).
  T026 must drop the tap before `Recorder::stop`.
- Tests: the hub's rules (17), `Track` (4), a tap thread, and an end-to-end one: a 44.1 kHz mono
  input 50 ppm fast with a 1 s gap through a tap into a real `Recorder` (x264, 3 s): the track and
  the mix end at 3.03 s, silence 1.03–2.01 s. app gains `gst-app` as a dev-dependency (workspace).
- Checked: the app on CachyOS opens the C920's preview audio as before (the hub idle).
- Found: the read-back audio starts ≈ 21 ms late (1024 samples: AAC priming, `avenc_aac`'s
  delay not removed by an edit list?). T033's sync run (SC-003 ±20 ms) must measure it; if it is
  real in players, the fix belongs in crates/record (shift the audio pts or write the delay).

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

Phase 3 (US1): T026 (device source: video through the source hub, the paired input through
`Sound::record_input`) or T027 (preview locks); T026 is the first with something to see.
