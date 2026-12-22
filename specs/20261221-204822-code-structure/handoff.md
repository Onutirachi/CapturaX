# Handoff: Code Structure

**Updated**: 2026-12-22 (T019) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2, plan steps 3-5 and T019 are done: nine features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`),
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

Linux after step 3 (T015, `44f718b`): 1215 passed, 10 ignored, with a short run with the card
(handoff history). Linux after step 4: handoff history. Linux not checked after steps 5 and 6 (next check T024).

## Done in the last session (2026-12-22)

- T019 `preview` (`7025013`): `preview.rs` became `features/preview/logic/machine.rs` (`Machine`;
  camera access is a value set by the logic, no reader closure; `Open` keeps the device name and
  the playing format). The logic (`logic.rs`) holds the machine, the menus cache, the held session
  (device, session, fps, number), monitor and its access, the relist queue, the 1 s tick and the
  wake gap; it publishes `Facts::preview` (`Published`: state, device, hidden, menus' range,
  previewed session, stats source). `io.rs` holds the `capture::Monitor`, the camera access read
  and the hub calls (`Shared` lends the source hub until it becomes a service in step 8); `ui.rs`
  binds the toolbar, menus, Try again and the toggle.
- Notes to `App` (until their readers move): `PreviewClosed` (sound and feed), `PreviewOpened`
  (feed, sound, bubbles), `PreviewJoined`, `PreviewState` (the state message, still composed in
  `App::show_preview_state` until the view moves, T022), `PreviewChanged` (audio, record and
  stream rows, view), `MenusPicked`. Recording and live tell the preview with
  `Event::Recorded`/`Streamed` (its locks).
- Tests: 17 logic tests (every event, R8 cases 2 and 3, the edits). `capture::Device` compares
  without its GStreamer handle (manual `PartialEq`).
- Accepted differences (same end state, FR-001): the camera access is read for each preview
  event (four registry reads on Windows) instead of on demand; the preview's 1 s tick runs as the
  features' `Tick`, before the recording and live ticks still in `App`; sound, feed and bubbles
  after a join arrive through queued notes (R8 case 3); a session acquired too late is dropped
  without opening and closing sound and feed; the device monitor stops at the start of quit,
  before the recordings are dropped.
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

Plan step 6: T020 `bubbles`, T021 `backdrop`, T022 `view` (with the preview state message from
`App::show_preview_state`), T023 router tests (R8 cases 2, 3 and the tick part of 7), then the Linux check
T024 (card still on the Linux PC; include a run that hides the window in the tray and shows
it again under Wayland, the T018 destroy and reopen path). Ask the maintainer
for a go before any foreground run.
