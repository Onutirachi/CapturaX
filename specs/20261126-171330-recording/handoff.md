# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phases 1 and 2 are done (T001–T021, one commit each), with fmt, clippy and tests green on
Windows (T009–T017 on CachyOS too; the CachyOS clone is on `0fe93dc` with T017's
`app/src/recording.rs` copied over; `git checkout -- . && git pull` from a new bundle cleans
it). T020 and T021 were checked by the maintainer on Windows. `cargo deny` still fails on
RUSTSEC-2026-0543 (`chrono` unmaintained, through `i-slint-core`, no fix upstream; the
maintainer decides whether to ignore it in `deny.toml`).

## Done in the last session

- T021: the Folders category has **Recordings** under **Screenshots**. `FolderRow`
  (settings-panel.slint) takes its name, folder, path, default and `is-default` as properties;
  `Prefs` gains the `recording-folder*` properties and callbacks, and `folder-picker-row`
  (0, 1) puts "No folder picker on this desktop" under the row whose Change it was. In app.rs
  `UserEvent::FolderUi(Folder, FolderUi)`, `Folder { Screenshots, Recordings }`, one
  `folder_ui` for both (one folder dialog at a time) and `show_folders`. Open on Recordings
  makes the folder with `create_dir_all`, as Start does. pt-BR "Gravações".

## Done in the session before

- NVENC probe failure: GStreamer's `mediafoundation` plugin, as it loads, activates NVIDIA's
  encoder MFTs, and once NVENC has run in the process every later NVENC session is refused.
  Fix: `load_media_foundation()` at the start of `validate_all` (encoders.rs); research R4
  "Media Foundation first"; ignored hardware test `nvenc_survives_media_foundation`.
- T020: `app/src/app/recorder.rs`, `Recordings` (state machine, encoder table, running
  `Recorder`, copies, quit). `recording_source()`, `attach_sources()` / `release_sources()` are
  the **source-attach hook**, empty until T026 (devices) and T040 (screens, windows): every
  Start is refused with "No source to record" for now. Notices `RecordingSaved`,
  `RecordingRefused`, `RecordingNotStarted`; recording notices show above the Record panel
  while it is open.

## Decisions

In the code, the data-model and the notes above.

## Open questions

- Event notices went to Windows notifications once on 2026-12-02 (the window not focused); the
  next run gave them in the app. `window focus true/false` is logged if it comes back.

## Next step

Phase 3 (US1): T022 (session tap) and T024 (capture-only input stream) can go in parallel;
T023 after T022.
