# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's T009–T019 are committed (one commit each), with fmt, clippy and tests
green on Windows (T009–T017 on CachyOS too; the CachyOS clone is on `0fe93dc` with T017's
`app/src/recording.rs` copied over; `git checkout -- . && git pull` from a new bundle cleans
it). `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in `deny.toml`).
Next: T020 (recorder wiring).

## Done in the last session

- T019: `app/ui/components/record-panel.slint` on the panel shell, checked by the maintainer on
  Windows (app and `app/ui/previews/record-panel-preview.slint` in `slint-viewer`).
  - Global `Record`: `category` (`RecordCategory` source/audio/quality, set by Rust from
    `recording.category`, `category-changed` saves it through `SettingChange::RecordCategory`,
    `bind_record` in app.rs), `recording`, `elapsed`, `size`, `can-view` (in-out only so the
    preview file can set them; Rust sets them from T020), callbacks `start`, `stop`, `view`
    (not bound yet: T020).
  - Three empty content areas (`source-area`, `audio-area`, `quality-area`) between
    `content-y` and the 64 px footer; footer: Start (primary) idle; recording a blinking red dot,
    `@tr("{} · {}", elapsed, size)`, View in preview (when `can-view`) and Stop (`danger`).
  - `LockMark` (lock icon, tooltip "Locked while recording") exported for the stories' selects
    and segmented controls (FR-004); nothing uses it yet.
  - main.slint: `record-open`, the right dock's `record-button` (icon `record.svg`, active while
    open or recording, `danger` red while recording); opening either panel closes the other;
    `panel-open` replaces `settings-open` for the chrome's focusable/active; closed from the
    keyboard the focus goes back to the panel's button.
  - `IconButton.danger` and `ActionButton.danger`, theme token `bad-ink` (white on red).
  - Esc: `frame::escape(menu, panel_open, fullscreen)`, `Escape::ClosePanel` closes both panels.
- Spec change (maintainer, 2026-12-02): the recording bubble (FR-034, T030) shows an orange
  **REC** tag and, from its menu, Time, Size or Time and size (default), saved as
  `overlay.recording` (data-model, contracts/settings-file.md rule 8, quickstart check 2).

## Decisions

In the code, the data-model and the notes above.

## Open questions

None.

## Next step

T020 (recorder wiring: Start/Stop, ticks into `Record.elapsed`/`size`, notices), then T021
(Recordings folder row).
