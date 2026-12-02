# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phases 1 and 2 are done (T001–T021, one commit each), with fmt, clippy and tests green on
Windows (T009–T017 on CachyOS too). Phase 3 started: T022 is done, green on Windows and
CachyOS. The CachyOS clone is at `66fae7d` (reset from a bundle) with T022's diff applied
uncommitted; `git checkout -- . && git fetch /tmp/capturax.bundle <branch> && git reset --hard
FETCH_HEAD` from a new bundle cleans it. T020 and T021 were checked by the maintainer on
Windows. `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in `deny.toml`).

## Done in the last session

- T022: crates/capture/src/session.rs has a `tee` (`allow-not-linked`) right before the
  preview's appsink, **after** the conversion (`[! videoconvert] ! tee`), not right after the
  decoder: a tap then gets the format `Playing` reports, which is the plan's `input_format`
  (research R1, plan and T022's text updated). `Session::tap(depth, on_buffer) -> Tap`: `queue
  leaky=downstream` (buffers only, no byte or time limit) `! appsink sync=false drop=true
  async=false`; taps asked for before the pipeline exists are attached when it is built; the
  tee pad drops the tap's `reconfigure` events (no renegotiation of the device); `Tap::dropped()`
  counts the queue's `overrun` signals (one per drop, checked by the blocked-tap test); dropping
  the `Tap` unlinks it in an idle probe, then sets its elements to Null and removes them (it
  waits for a running callback). `set_presenting(false)`: no copy and no `on_frame`, the range
  detector still samples the mapped buffer. Tests in crates/capture/tests/pipeline.rs.
- The preview's path now goes through the tee (no queue, same thread). Nothing visible; the
  preview's opening time and behavior with the ezcap are checked by hand with T023.

## Done in the session before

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

Phase 3 (US1): T023 (source hub, after T022) and T024 (capture-only input stream) can go in
parallel; T023 ends with a hand check of the preview with the ezcap (opening time, behavior).
