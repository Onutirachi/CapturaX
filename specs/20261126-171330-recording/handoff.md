# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's T009–T020 are committed (one commit each), with fmt, clippy and tests
green on Windows (T009–T017 on CachyOS too; the CachyOS clone is on `0fe93dc` with T017's
`app/src/recording.rs` copied over; `git checkout -- . && git pull` from a new bundle cleans
it). T020 is committed, checked by the maintainer on Windows. `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained,
through `i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in
`deny.toml`).

## Done in the last session

- NVENC probe failure (open question of the session before): GStreamer's `mediafoundation`
  plugin, as it loads, activates NVIDIA's encoder MFTs, and once NVENC has run in the process
  every later NVENC session is refused (`NV_ENC_ERR_INVALID_VERSION`, CUDA and D3D11 modes, H.264
  too). The probe ran `nvh264enc` before the preview loaded the plugin, so HEVC and AV1 failed
  after it. Fix: `load_media_foundation()` at the start of `validate_all` (encoders.rs); research
  R4 "Media Foundation first"; T011 amended; ignored hardware test
  `nvenc_survives_media_foundation`. Checked with `--include-ignored` on Windows.

## Done in the session before

- T020: `app/src/app/recorder.rs` (NEW, a child module of app.rs with its own
  `impl App`): `Recordings` (the state machine, the encoder table, the running `Recorder` with a
  serial its events carry, the copies' handles, the `quit` and `show_window` flags the main loop
  acts on in `about_to_wait`).
  - Encoders probed once when the video thread starts, with the presenting adapter's PCI vendor
    (`Gpu::vendor`, `VideoThread::vendor`); while the probe runs the table is `x264enc` alone.
  - Start: folder made, free space, `recording_source()` and `attach_sources()` /
    `release_sources()` are the **source-attach hook**, empty until T026 (devices) and T040
    (screens, windows): so for now every Start is refused with "No source to record".
  - Commands run in order; a `Recorder::start` error is fed back as `Failed` after them.
    `Discard` removes the file; `Copy` runs `copy_to_plain` with the folder's free space, its
    error or end gives `Copied`, and the notice follows.
  - Ticks (1 s, the main tick) update `Record.elapsed`/`size`; `Record.recording` is set on every
    `ShowStatus`. Start and Stop bound in `bind_record`; View is not (US2).
  - Quit: tray Quit and the window closed without a tray go through `Event::Quit`; the loop
    exits on `Command::Quit` or at `quit_by` (woken for it). `exiting` drops the recorder (F22)
    and the copies (cancelled, part files deleted).
  - Notices (`notices.rs`): `RecordingSaved` (kinds `recording-saved`, or `recording-ended` with
    a reason or a missing time; **Show**), `RecordingRefused`, `RecordingNotStarted` (kind
    `recording-failed`); the balloon uses `video.svg` for them. Texts in texts.slint and pt-BR;
    the extra texts are recorded in tasks.md T020 ("No source to record", "Recording not
    started: <reason>", "Recording error").
  - Recording notices show above the Record panel while it is open (main.slint
    `event-notice-above`, maintainer, 2026-12-02); the others stay under the panels.
  - `window focus true/false` logged on each focus change.
- Before: T019 (record panel and dock button), the recording bubble's spec change (REC tag,
  `overlay.recording`).

## Decisions

In the code, the data-model and the notes above.

## Open questions

- Event notices went to Windows notifications once on 2026-12-02 (the window not focused); the
  next run gave them in the app. `window focus true/false` is logged if it comes back.

## Next step

T021 (Recordings folder row).
