# Handoff: Code Structure

**Updated**: 2026-12-22 (T025) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-6 (T001-T024) are done: twelve features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`),
each with its logic, executor and interface; step 7 has begun with the shared audio service in
`app/src/services/audio.rs` (T025). Everything else still runs in `App` through `Msg::Legacy`.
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
| 6 backdrop (T021) | 1311 | 11 |
| 6 view (T022) | 1320 | 11 |
| 6 router tests (T023) | 1323 | 11 |
| 7 audio service (T025) | 1324 | 11 |

Linux after steps 3, 4 and 6: handoff history (T024: 1304 passed, 10 ignored, and a run with the
card: tray hide and show, a recording with View in preview and Back to preview). Linux not
checked after step 5 alone (covered by the step 6 run).

## Done in the last session (2026-12-22)

- T024 (no code change): Linux check of steps 5 and 6 over SSH, all green; details and the run
  in the handoff history (2026-12-22, T023-T024). T023 moved there too.
- T025: `app/src/services/audio.rs` (`Audio`: the monitor, the preview's `Feed`, the sessions
  closing, `CLOSE_WAIT`, the quit wait; `Feed`, `Closed`, `Closing` with their tests). `App` owns
  it and lends it through `Shared::audio`; `Sound` takes it as a parameter until T026-T028.

## Decisions

- The agent (T025): the service keeps one closing list; an apps capture (`ClosingKind::Apps`)
  holds no device, so it never holds a new preview session back (`Audio::held`), only the quit
  waits for it, as before with its own list. The preview's `Feed` lives in the service, not in
  the session: the inputs route taps to it and the sounds mix their voice over it.
  `Shared::audio` carries `#[expect(dead_code)]` until the first executor reads it (T026).
  `services/audio.rs` still imports `Taps` from `sound::tap`; T027 moves it with the inputs.
- The agent (T018): `App::update_power` still reads `on_screen` from the window live; the window
  publishes no shown/focused fact yet (no reader). When the power reads facts (steps 6, 9, 10),
  the window must report shown on every change, or a minimize with no window event (X11) is seen
  late, where today the 1 s tick reads it.
- The agent (T022): until the recording, the live and the screen source move (steps 8-10), `App`
  hands the view their sources as a payload with each event (`view::logic::Sources`, as the
  screenshot's T017 payloads) and makes the screens' view taps around the view's events; the
  view decides everything else. They become facts and executor commands when those move.
- The agent (T021): the window's draw reads the backdrop from the settings, not from a fact (the
  T018 plan): the settings are its only source and are saved before the next event, so there is
  no copy, and no wrong first frame while the facts are still empty before the first `handle`.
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

Plan step 7, the sound split (FR-013): T026 (`preview_audio`), then T027-T028 (`inputs`,
`sounds`; `app/src/sound.rs` gone). Built and tested on Windows;
the card stays in the Linux PC (Linux check after the step, as T024; the regression pass
later keeps its order: Linux half first, then the card moves once to Windows).
