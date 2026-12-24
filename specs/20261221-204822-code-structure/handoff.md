# Handoff: Code Structure

**Updated**: 2026-12-24 (T045 done: SC-005 audit) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-3 (T001-T042) are built: plan steps 1 to 11 are done; T043, the coverage pass, T044, the scratch check, and T045, the SC-005 audit, too (phase 4 done). Twenty-one features live in
`app/src/features/` (`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`,
`screenshot`, `window`, `preview`, `bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`,
`sounds`, `device_source`, `screen_source`, `source_tabs`, `recording`, `live`, `access`), each
with its logic, executor and interface where it has one; the shared services are in
`app/src/services/` (audio, apps, pipelines, cast, sources, screens), the panels' shared code in
`app/src/panels/`. The quit is one router step (T041). `App` (`app/src/app.rs`, 585 lines, no
`app/src/app/` folder) is the router: the queue and the facts, the features with their executors,
the window, its video thread, the shared services, the single-instance handle, the start sequence
and the router's own work (`Msg::Shell`: show the window, let it go, write the settings). `UserEvent`
and `Msg::Legacy` are gone; `app/src/ui.rs` keeps the Slint bridge and generic helpers. The
boundary test's `APP_FIELDS` is the final list, each field with its reason (SC-003). Earlier
sessions and the decisions of T010-T041: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |
| 4 hotkeys, screenshot (T016-T017) | 1254 | 11 |
| 5 window (T018) | 1279 | 11 |
| 6 preview (T019) | 1297 | 11 |
| 6 bubbles (T020) | 1307 | 11 |
| 6 backdrop (T021) | 1311 | 11 |
| 6 view (T022) | 1320 | 11 |
| 6 router tests (T023) | 1323 | 11 |
| 7 audio service (T025) | 1324 | 11 |
| 7 preview audio (T026) | 1344 | 11 |
| 7 inputs (T027) | 1356 | 11 |
| 7 event sounds (T028) | 1365 | 11 |
| 8 hubs to services (T029) | 1365 | 11 |
| 8 device source (T030) | 1378 | 11 |
| 8 screen source (T031) | 1395 | 11 |
| 8 source tabs (T032) | 1411 | 11 |
| 8 router tests (T033) | 1414 | 11 |
| 9 shared panel code (T035) | 1414 | 11 |
| 9 recording, first commit (T036) | 1424 | 11 |
| 9 recording, Record panel (T036) | 1431 | 11 |
| 10 one pipeline shape (T037) | 1433 | 11 |
| 10 live, first commit (T038) | 1448 | 11 |
| 10 live, Stream panel (T038) | 1454 | 11 |
| 10 live, pipelines and taps (T038 3a) | 1460 | 11 |
| 10 live, the view reads its sources (T038 3b-1) | 1462 | 11 |
| 10 live, the release on the features (T038 3b-2) | 1463 | 11 |
| 10 live, the holds on the features (T038 3b-3, part 1) | 1466 | 11 |
| 10 live, the choice in the consumers (T038 3b-3, part 2) | 1475 | 11 |
| 10 live, View in preview in the view (T038 4a) | 1476 | 11 |
| 10 live, Starting… and the pending changes (T038 4b) | 1481 | 11 |
| 10 live, the stats lines by their wakes (T038 4c) | 1484 | 11 |
| 10 live, the empty token's tab (T038 4d) | 1485 | 11 |
| 10 access (T039) | 1495 | 11 |
| 11 quit as a router step (T041) | 1496 | 11 |
| 11 the inputs straight to their features (T042, 1) | 1497 | 11 |
| 11 power and screenshot read the facts (T042, 2) | 1500 | 11 |
| 11 what follows the preview, recording, live routed (T042, 3) | 1501 | 11 |
| 11 panels' view, app watcher, notice buttons (T042, 4) | 1509 | 11 |
| 11 test video to the view, `App` the router (T042, 5) | 1510 | 11 |
| 12 coverage pass (T043) | 1512 | 11 |
| 12 scratch check (T044, no code committed) | 1512 | 11 |
| 12 SC-005 audit (T045) | 1512 | 11 |

Linux after steps 3, 4, 6, 7, 8 and 10: handoff history (T024: 1304 passed, 10 ignored, and a run with
the card: tray hide and show, a recording with View in preview and Back to preview; step 7: 1346
passed, 10 ignored, and a run with the card: the event sounds, the output-only session, a
recording with the card's input, System and an app track, a preview input switch while it
records; step 8: 1395 passed, 10 ignored, and runs with the card: the card shared and on its own
for a recording and a live, missing and back; the portal's picker, cancel, saved token, the system
stopping each sharing; the Screen or window tab's restore, Change, take and hand back, close;
steps 9 and 10 (T040): 1476 passed, 10 ignored, and runs with the card: a live and a recording of
the card, Apply to another size and to the portal's screen, View in preview across an Apply, the
stats lines, Access with the real router and the fake IGD, the settings' Streaming rows and the
port's lock, the empty token's tab, "Starting…" while the picker is open, a recording of a window).
Linux not checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026
to T042 (as T018: build, clippy and tests per step; the Linux runs covered them up to T040, the
regression pass, T046-T053, covers T041 and T042).

## Done in the last session (2026-12-24)

- T045, the SC-005 audit. Zero left of each kind after one commit:
  - R2 duplicates, each searched by name: `START_WAIT` once (device source), `START_LIMIT` once
    (the live re-exports the recording's), `QUIT_LIMIT` two values on purpose (decision), one
    `typed_mbps`, `chosen_device`, `QualitySource`/`QualityRows` (`panels/`), one `Running` and
    its `print_stats` (`panels/running.rs`; `render::print_stats` is the stats writer it calls),
    no `*_screen_gone`/`*_audio_ui`/`show_*_quality` pairs, `platform::keep_displays_on` gone
    (`DisplayHold` only, in the power), the glow values checked by `app/tests/glow_values.rs`.
    Found and fixed: `who()` twice in `source_tabs` (logic and executor; the executor now uses the
    logic's). Kept, not duplicates: `record_device`/`live_device` and the live's `live_alone`
    (the recording joins the preview's session, the live picks a mode); five one-line callback
    bindings on both the `Record` and `Stream` globals (two Slint types, each to its own
    feature's event; the shared ones are bound once in `panels/ui.rs`).
  - Lint exceptions: 35 `allow`/`expect` attributes in `app/` and `crates/`, every one with a
    `reason` (the library crates warn on one without, `allow_attributes_without_reason`). None
    stale: every `allow(dead_code)` and the `allow(clippy::too_many_arguments)` turned into
    `expect` in a scratch copy, `cargo clippy --workspace -- -D warnings` (the app's code, no
    tests) passed on Windows and on Linux (branch sent by bundle, the scratch patch applied and
    taken back there), so each still suppresses a warning on the system it names; the `expect`s
    check themselves. The `\x27` escapes in `core/router.rs`'s reasons were folded back into
    T042's commit as plain apostrophes.
  - Slint values (Perl scripts in the session's scratch folder, not committed): 1742
    declarations; every global member read as `Global.member` or through Rust's `get_`/`invoke_`,
    every callback invoked and handled, every component property read inside its component or
    through a named instance, every struct field and enum value read. Found and removed:
    `Toggle.has-focus` (an `out` property nothing read, since the app shell). Kept:
    `Palette.ground-black`, read only by `app/tests/contrast.rs` as the ground the state message
    tones are checked on (the renderer paints the black itself), like the glow values' test.
  - Windows: fmt, clippy (`--all-targets -D warnings`), 1512 passed, 11 ignored.
- T044 (scratch check): [handoff-history.md](handoff-history.md), "step 12, scratch check".

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions).
- The maintainer (2026-12-22): spec and plan approved; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001); one screen-on
  request on Windows instead of two is accepted (research R9). The card is on the Linux PC now:
  Linux half first, then the card moves once to Windows.
- The maintainer (2026-12-22): the uncommitted `docs/roadmap.md` changes (UI review decisions,
  #19) are not part of this spec: never stage them here; they are committed with the UI review.
- The agent: order #10b → #10c → #10d → #10e; `QUIT_LIMIT` stays two values; device and screen
  hubs stay executor-side services (R1); behavior, faults included, stays as on `main` (FR-001).
- The agent (T042): the router's own work is `Msg::Shell` (`ShowWindow`, `WindowGone`,
  `FlushSettings`), done by `App::drain`, never by a feature. Raw inputs that need a hub to read
  them come as `Msg::Session { number, event }` (a device session) and `Msg::Cast { serial, event }`
  (a portal session) and become the feature's event in `features::Bound::handle` (the cast's
  `Handed` wrapper is gone). The tray's menu tells notes (`WindowAsked`, `QuitAsked`,
  `TrayRecordPicked`, `TrayLivePicked`); the platform's `tray::TrayEvent` and `apps::App` are in
  the boundary test's data list. Presentation is the settings panel's (`Command::Present`).
- The agent (T042): the power has its own 1 s wake (`power::logic::CHECK`) and reads what shows
  from the facts, the window's state read in `Bound::handle`; the screenshot reads the facts, knows
  `--test-video` from its construction, and asks a running pipeline's still through its executor
  (`Event::OutputAsked`). The window picked in this run is read by the source tabs from the
  recording's and the live's facts (the `*WindowPicked` notes are gone); a picked window's app name
  is filled in `Bound::handle`; the preview audio's `VideoChosen` gets the hidden device in its
  `Input`. The panels' view is read by the source tabs' executor and told (`Note::PanelsViewed`);
  the recording runs the app watcher (both panels' lists, `Note::AppsChanged`); Escape over a sheet
  is the window's (`Note::SheetEscaped`); a notice's button is the notices' `Event::Action`, its
  `Show` done by their executor, the rest told as `Note::NoticeActed` and routed to its feature;
  the Record panel's tabs lock while recording in the source tabs' logic. The test video is the
  view's (`Event::TestVideo`, closed at its `Exiting`, where `App` closed it). Every message from
  the proxy moves Slint's clock to now before its drain, as the old handling did. The router's
  `drain` and `Features::next_wake`/`quit_ready` are used only by its tests (`App` drains itself for
  `Shell`): marked so, with the reason, instead of the module-wide `dead_code` allowance.
- The agent (T042), accepted differences (FR-001 behavior kept): the inputs, the sheets' Escape and
  the notices' buttons reach their features as queued messages in the same drain (before: at once,
  nested); the power's tick comes last among the ticks; on a hide the power checks before the
  preview hears `WindowHidden` (before: after); "window hidden in the tray" is logged by the
  window's logic; the second's monitor check and the bubbles' second are two proxy messages; the
  extra redraw after `LiveShown` is gone (the footer redraws); the watcher's remembered apps are
  saved through the router's `Save` (saved only when changed, as before).

## Open questions

- None.

## Next step

T046, the regression pass, Linux half (the card is in the Linux PC): build `main` at `8a2fa9d` and
the branch side by side over SSH with the same settings file (quickstart §3), then T047 (§3.2
unattended, 10 min twice per build, results in `measurements.md`) and T048 (§4, the agent's part
over SSH). T049 is the maintainer's sitting on Linux, announced before it starts. Then the card
moves once to Windows (T050) for T051-T053. The Linux clone is at `e42de3a`, from before this session's
autosquash (T042's commit was rewritten): send a new bundle and fetch it with a forced refspec
(`git fetch /tmp/capturax.bundle +feat/20261221-204822-code-structure:feat/20261221-204822-code-structure`
from another branch, or `git pull --rebase`); the clone has no local changes.
