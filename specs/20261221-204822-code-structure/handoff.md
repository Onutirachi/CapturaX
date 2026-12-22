# Handoff: Code Structure

**Updated**: 2026-12-22 (T018) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-5 are done (T001-T018): eight features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`),
each with its logic, executor and interface. Everything else still runs in `App` through `Msg::Legacy`.
Earlier sessions: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |
| 4 hotkeys, screenshot (T016-T017) | 1254 | 11 |
| 5 window (T018) | 1279 | 11 |

Linux after step 3 (T015, `44f718b`): 1215 passed, 10 ignored, with a short run with the card
(handoff history). Linux after step 4: handoff history. Linux not checked after step 5 (next check T024, after
step 6).

## Done in the last session (2026-12-22)

- T018 `window`: `placement.rs` and `frame.rs` became `features/window/logic/` (frame's types are
  the logic's own: `Edge`, `Pointer`, `Rect`; saving the placement is `placement::save`, applied
  as `Edit::Placement`), `cursor.rs` became `features/window/io/cursor.rs`. The logic holds the
  open/gone/reopen flags, the backdrop, placement changed, awaiting size, the fullscreen leave
  deadline, the resize edge, the UI pacing (last image, refresh, `ui_waits`) and publishes
  `window_gone`, `window_edge`, `monitor_refresh`. The executor holds the snap flyout, the grab
  hands, the monitor handle and its refresh, the snapped rect, the last cursor, snap button and
  scene (caches of what the system or the video thread was last given), draws the UI
  (`Command::Draw`) and makes the window (`io::create_window`). `ui.rs` binds the title bar and
  converts winit (own keys, edges, cursors, monitors, `on_screen`).
- `App` keeps making and dropping the window and its video thread (`open_window`, and
  `UserEvent::WindowGone` stops the thread and drops the window); `Shared` gained `video` and
  `event_loop` (custom cursors need it; `App::handle_with` passes it from the drain). `App` sets
  `self.window` inside `open_window`, before the video thread starts, so the executor attaches
  first as before.
- Every window event is dispatched (drained at once), as the hotkeys' keys already were;
  `about_to_wait` hands `window::Event::Idle { animating }` (placement save, draw when due) and
  the window's fullscreen leave and UI refresh are its `next_wake` (the `Tick` comes before the
  screenshot's). A feature wake already past is moved 1 ms on, as the UI's was.
- New notes: `WindowFocus` (notices, and on a loss the hotkeys), `WindowShown` (App's
  `update_power`), `WindowHidden` (App: power, preview hidden), `WindowGone` (notices, then App),
  `QuitAsked` (App's `quit`). `UserEvent::Window` and `Snap` are gone; `ShowInfo` is queued
  after `window::Event::MonitorCheck` so the bubbles read a refresh just read (Wayland).
- Built, clippy and tests only: the app was not run on screen after T018 (no foreground run asked
  yet). The window's paths (fullscreen and its leave, snap, resize edges, grab hands, tray hide and
  show) are checked by the regression pass (steps 13, 14), and on Linux at T024.

## Decisions

- The agent (T018): `App::update_power` still reads `on_screen` from the window live; the window
  publishes no shown/focused fact yet (no reader). When the power reads facts (steps 6, 9, 10),
  the window must report shown on every change, or a minimize with no window event (X11) is seen
  late, where today the 1 s tick reads it.
- The agent (T018): the `Backdrop` and its watermark and shadow values stay in app.rs; `App`
  sends `window::Event::Backdrop` when it changes. They move to the backdrop feature (T021),
  which publishes it as a fact for the window's draw.
- The agent (T018): what the system reports (fullscreen, sizes, the monitor) comes as payloads
  or executor answers, never as a copy kept in the logic: the compositor may change fullscreen
  itself. The title bar's fullscreen toggle reads it first (`Command::ReadFullscreen`).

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

Plan step 6: T019 `preview` (the `Preview` machine, the preview methods of app.rs, the menus
cache, monitor access, relist queue and wake times out of `tick`), then T020-T023 and the Linux
check T024 (card still on the Linux PC; include a run that hides the window in the tray and shows
it again under Wayland, the T018 destroy and reopen path). Ask the maintainer
for a go before any foreground run.
