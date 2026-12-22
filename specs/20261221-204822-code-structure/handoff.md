# Handoff: Code Structure

**Updated**: 2026-12-22 (T016-T017) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-4 are done (T001-T017): seven features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`), each with
its logic, executor and interface. Everything else still runs in `App` through `Msg::Legacy`.
Earlier sessions: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |
| 4 hotkeys, screenshot (T016-T017) | 1254 | 11 |

Linux after step 3 (T015, `44f718b`): 1215 passed, 10 ignored, with a short run with the card
(handoff history). Linux after step 4 (`7850cc0`, build and tests only, no run): clippy clean,
1235 passed, 10 ignored.

## Done in the last session (2026-12-22)

- T016 `hotkeys` (`02b1cc5`): actions are `hotkeys::Action` (an enum; its `name()` is the
  platform's and Slint's string); bindings, recorder, modifiers held and the desktop's reported
  keys in the logic; `platform::Hotkeys` in `io.rs`; the Hotkeys category, the tooltips and the
  winit key conversion in `ui.rs`. A press tells `Note::HotkeyPressed(action)`, routed to
  `Msg::Legacy(UserEvent::HotkeyPressed)` (App runs the action). The window's key handling reads
  `Facts::window_keys` (`WindowKeys::takes`) to keep a recorded key, or a window-only bound key,
  from Slint, then dispatches `hotkeys::Event::WindowKey`; `ModifiersChanged` dispatches
  `Event::Modifiers` at once so the next key sees them.
- Platform: `HotkeyEvent::DesktopOwned` (sent by the Linux portal when its session exists)
  replaces `Hotkeys::changed_by_desktop()`, which the logic could not read; a later `WindowOnly`
  ends it. Built and tested on Linux, not run under Wayland yet (step 13 regression pass).
- T017 `screenshot` (`7850cc0`): `screenshot.rs` became `features/screenshot/io.rs` (worker, PNG,
  folder, `LocalTime`); requests under way, the output rule (not running → "Not recording"/"Not
  live", no pipeline → nothing), the notices and `--screenshot-every` (a `Tick` with
  `next_wake`, the router's first) in the logic; `picked_folder` and `short_folder` in the logic.
  `Shared` gained the video thread's `inbox`. The sound is `Note::PlaySound(Sound)` (to App until
  #7 sounds moves); `--screenshot-every` tells `Note::ScreenshotDue` (App answers with the
  preview's state). Quit: `screenshot::Event::Exiting` stops the worker where the old code did.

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
- The agent (T010): executors get `features::Shared` (the `Ui`, the window, the video inbox, the
  proxy, `--stats`), lent by `App` for each message through `features::All::bind`.
- The agent (T010-T017): until a reader's feature moves, cross-feature inputs come as event
  payloads or as `Msg::Legacy` in the routing table. `power::Event::Seen` is built by
  `App::update_power`; `tray::Event::Activity` by `App::show_activity`; `screenshot::Event::Take
  { shows_image }` and `TakeOutput { runs, pipeline }` by `App::request_screenshot` and
  `request_output_screenshot`. They become facts when those features move (steps 6, 9, 10).
- The agent (T017): a shared key runs the screenshots before Record or Live (recording FR-036).
  With App building the screenshot's payload, a queued request would land behind Record's stop,
  so App hands it over at once (`App::handle_now`, the drain's own handling) and asks a running
  recording or live pipeline for its frame itself before the logic decides; the logic pairs each
  output frame with its oldest request and drops one whose request was refused (busy). Both go
  when the preview, recording and live move.
- The agent (T017): the event sound is a note, so it plays in the same drain just after the frame
  is handed to the worker (before: just before); the dock button stays bound in `App` until the
  preview moves (it needs `shows_image`).
- The agent (T014): `SettingChange` keeps the rows of features not moved yet (backdrop, bubbles,
  presentation, volume, ambient, categories, streaming); each leaves with its feature.

## Open questions

- None.

## Next step

Plan step 5: T018 `window` (placement, fullscreen and its leave deadline, snap, resize edge,
cursor, refresh, monitor, focus, gone/reopen, UI pacing; publishes visible, minimized, focused).
Then step 6 (T019-T023) and the Linux check T024 (card still on the Linux PC). Ask the maintainer
for a go before any foreground run.
