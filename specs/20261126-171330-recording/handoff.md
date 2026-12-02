# Handoff: Recording

**Updated**: 2026-12-02 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's T009–T018 are committed (one commit each), with fmt, clippy and tests
green on Windows (T009–T017 on CachyOS too; the CachyOS clone is on `0fe93dc` with T017's
`app/src/recording.rs` copied over; `git checkout -- . && git pull` from a new bundle cleans
it). `cargo deny` still fails on RUSTSEC-2026-0543 (`chrono` unmaintained, through
`i-slint-core`, no fix upstream; the maintainer decides whether to ignore it in `deny.toml`).
Next: T019 (Record panel and dock button, visible: needs the maintainer's check on Windows).

## Done in the last session

- T018 (`d9b15aa`): `app/ui/components/panel-shell.slint`, checked by hand on Windows (the
  settings panel looks and behaves as before).
  - `PanelLayer` (backdrop, click outside → `close`, the child centered at most 760 × 520 with
    24 px margins, 8 px compact). main.slint wraps `SettingsPanel` in it.
  - `PanelShell inherits Raised`: `icon`, `title`, `compact`, `category-count` and the pure
    callbacks `category-icon(i)`, `category-name(i)`, `category-selected(i)`,
    `category-chosen(i)` (no list holds the translated names, so a language switch does not
    rebuild the items); `close`. Its children go in the content area right of the column; out
    properties `nav-width`, `content-width`, `content-y` (52 px, under the close control). The
    focus order stays categories, content, close.
  - `SettingsPanel inherits PanelShell` and maps its `Category` list through those callbacks;
    the rows, the Audio head and the scroll indicator stay in it (the indicator and the row
    components can move to the shell when the Record panel needs them).
  - Esc is still Rust's `frame::escape(menu, settings_open, fullscreen)`: T019 extends it to the
    Record panel. The `@tr` texts have no context, so the move needed no catalog change.
- UI review note (`cc34dfa`, roadmap #17): Esc while the close control's tooltip shows leaves it
  floating.

## Decisions

In the code, the data-model and the notes above.

## Open questions

None.

## Next step

T019 (Record panel and dock button on the panel shell), then T020 (recorder wiring) and T021
(Recordings folder row).
