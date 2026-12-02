# Handoff: Recording

**Updated**: 2026-12-01 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's pure tasks T009–T017 are committed (one commit each), with fmt, clippy
and tests green on Windows and CachyOS (the CachyOS clone is on `0fe93dc` with T017's
`app/src/recording.rs` copied over; `git checkout -- . && git pull` from a new bundle cleans
it). `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in `deny.toml`).
Next: T018 (panel shell, visible: needs the maintainer's check on Windows).

## Done in the last session

- T016 (`0fe93dc`): `platform::videos_folder()` (`dirs::video_dir`, else home + `Videos`) and
  `platform::free_space(folder)` (`GetDiskFreeSpaceExW` / `statvfs`; a folder not made yet is
  measured at its nearest existing parent; None on failure). `recording::folder(setting)` and
  `default_folder()` in the app (Videos + `CapturaX`).
- T017 (`1213c8a`): `app/src/recording.rs`, pure, 27 tests, under a module-wide
  `cfg_attr(not(test), expect(dead_code))` until T020/T021 wire it (remove it then).
  - `plan(&StartFacts, exists)`: checks in order folder ready, free ≥ `MIN_FREE` (10^9 bytes;
    unknown free space does not refuse), a source (`SourceVideo`: size, fps, format, range in
    use), an encoder; then the `record::Plan`. The codec falls back to H.264's entry when the
    table has none for it (the Codec select then shows H.264, T059). Tracks: System (title
    `System`) when on, then the sources by name; volume / 100. T029's "System left out until
    T052" is not applied here yet.
  - `Recording::handle(event, now) -> Vec<Command>`. Commands: `Refuse`, `BuildPipeline(plan)`
    then `OpenSources` (data-model updated to this order), `ShowStatus` (read `status(now)` /
    `is_recording()`), `SendEos`, `Discard { path }` (a start that did not record: drop, release,
    delete the file), `Release`, `StartFailed(err)`, `EncoderFailed(element)` (→ `mark_failed`),
    `Copy { path, saved }`, `ShowSaved`, `OpenPanel`, `Quit`.
  - `WriteFailed` is `Event::Failed(DiskFull | NotWritable)`; a failure while recording or
    finishing ends it at once (Release + Copy, no EOS). `Finished` while recording without a stop
    counts as `Reason::Error`. A failure while finishing a user stop takes the error's reason.
  - Quit: idle → `Quit`; starting → Discard + `Quit`; recording → EOS, `quit_by` = now + 5 s;
    finishing → waits too. At `Finished` (or a failure) → Release + `Quit`, no copy; a `Tick`
    past `quit_by` → Release + `Quit`.
  - Texts: `elapsed_text` (`HH:MM:SS`), `size_text` (`812 MB`, `1.4 GB`, decimal units),
    `missing_text` (`2 min 10 s`, only the duration: T020 wraps it in
    `@tr("Source missing for {}")`).

## Decisions

In the code, the data-model and the notes above.

## Open questions

None.

## Next step

T018 (factor the settings panel's skeleton into `panel-shell.slint`, check by hand on
Windows), then T019 (Record panel and dock button).
