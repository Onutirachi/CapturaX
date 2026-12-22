# Handoff: Code Structure

**Updated**: 2026-12-22 (T020) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2, plan steps 3-5, T019 and T020 are done: ten features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`),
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
| 6 preview (T019) | 1297 | 11 |
| 6 bubbles (T020) | 1307 | 11 |

Linux after step 3 (T015, `44f718b`): 1215 passed, 10 ignored, with a short run with the card
(handoff history). Linux after step 4: handoff history. Linux not checked after steps 5 and 6 (next check T024).

## Done in the last session (2026-12-22)

- T020 `bubbles` (`939dc97`): `bubbles.rs` and `latency.rs` became
  `features/bubbles/logic/arrangement.rs` and `logic/latency.rs` (`latency::Platform` gone: the
  estimate and calibration take `core::Os`; `arrangement::reset` gone: Reset saves
  `Arrangement::default()`). The logic holds the fade-in time, ready and the last second's
  summary, decides when the bubbles appear and builds their texts (`Info`, the mode tag as
  `Tag::Named`/`Custom`; the Custom text is read by `ui.rs`); displays and arrangement are
  `Edit`s. `ui.rs` binds the display menus, drag, Pin and the settings panel's Reset;
  `SettingChange` lost its six bubble rows (recording and live displays stay in `App`).
- What the video area shows still comes from `App::show_info` as `Event::Show(Option<Shown>)`
  (the viewed source or the preview fact) until the view moves (T022); the bubbles ask for it
  with `Note::InfoDue` (→ `UserEvent::ShowInfo`) after a second, the fade-in's end (their
  `Tick`) and a latency or fps display pick. `Note::PreviewState` reaches the bubbles (their wait)
  before `App`'s state message; `UserEvent::PreviewState` has no field now.
- `UserEvent::Second` stays in `App`: the window's `MonitorCheck` first, then the bubbles'
  `Second`, so the window's `Refresh` answer is queued before the show (as before).
- Tests: 10 logic tests (every event; the wait for the fade-in and the first second; a new
  source; Custom; the estimate per system and monitor; displays; pin, move, reset keeping the
  displays), the `InfoDue` route.
- Accepted differences (same end state, FR-001): the fade-in's end and a display pick show the
  bubbles through a queued note in the same drain instead of at once.
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).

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

Plan step 6: T021 `backdrop`, T022 `view` (with the preview state message from
`App::show_preview_state`; the view publishes what the video area shows, the bubbles read it on
`InfoDue` themselves, and `App::show_info` and `UserEvent::ShowInfo` go), T023 router tests (R8 cases 2, 3 and the tick part of 7), then the Linux check
T024 (card still on the Linux PC; include a run that hides the window in the tray and shows
it again under Wayland, the T018 destroy and reopen path). Ask the maintainer
for a go before any foreground run.
