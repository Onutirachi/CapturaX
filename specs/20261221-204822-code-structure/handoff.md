# Handoff: Code Structure

**Updated**: 2026-12-22 (T022) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2, plan steps 3-5 and T019-T022 are done: twelve features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`),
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
| 6 backdrop (T021) | 1311 | 11 |
| 6 view (T022) | 1320 | 11 |

Linux after step 3 (T015, `44f718b`): 1215 passed, 10 ignored, with a short run with the card
(handoff history). Linux after step 4: handoff history. Linux not checked after steps 5 and 6 (next check T024).

## Done in the last session (2026-12-22)

- T022 `view`: `app/view.rs` became `features/view/logic.rs` (`View`: who is viewed, the
  preview's feed, what the bubbles describe of the viewed source). It decides **View in preview**
  (`can_view`, the last pressed wins, back to preview), the video thread's session, the hub's
  viewed device (`Command::MarkDevice` through `Shared::sources`), the footers' buttons and the
  toolbar (`Controls`) and the video area's state message (`State`: the preview's state with its
  device's name and the waiting rule, or the viewed source's; "Recording continues"). `ui.rs`
  shows them and names screens (`screen_name`); `io.rs` holds `ViewSink` and the inbox sink.
- It publishes `Facts::view` (`viewing`, `shown`); `view::logic::shown(facts)` says what the
  video area shows (the viewed source, else the preview's playing device). The bubbles read it on
  `bubbles::Event::Show` (no payload now); `Note::InfoDue` routes to them directly.
  `App::show_info`, `UserEvent::ShowInfo`, `App::new_source_info`, `App::device_viewable` and
  the `preview_feed`/`viewing` fields are gone.
- New notes: `NewSource` (→ bubbles) and `StateShown` (→ `UserEvent::StateShown`: `App` shows
  the audio state and runs `update_power`, until the sound and the power move).
  `Note::PreviewClosed`/`PreviewOpened` reach the view first (feed), then `App` (sound);
  `UserEvent::PreviewOpened` lost its feed. The test video hands its feed to the view.
- `App` keeps thin wrappers (`view_sources`, `start_view`, `end_view`, `toggle_view`,
  `view_changed`, `show_view`, `show_preview_state`, `device_plays`): it builds the recording's
  and the live's `Sources` payload for every view event and makes and removes the screens' view
  taps itself (`view_screen`), since the screen hub and the held screens stay in `App` until
  step 8. `end_view` removes the tap before the view's `End`, so a release still untaps before
  it closes the screen.
- Tests: 10 logic tests (every event; can view; last pressed wins with the device marks; back to
  preview with the feed kept while viewing; minimized; footers; the preview's state; a closed
  preview), 2 route tests; the bubbles' tests publish the shown source as the view does.
- Accepted differences (same end state, FR-001): the bubbles describe the viewed source as
  reported at the last view event, not read again at each second (every change of it reaches the
  view through `view_changed`, the language through the state message); a new source reaches
  the bubbles through a queued note in the same drain; on a start that replaces the other
  consumer's source, its screen tap goes after the new session is set (the inbox drops frames of
  another session); the footers, toolbar and state message are set before the new screen tap.
- Built, clippy and tests only on Windows; no run on screen; Linux not built yet (T024).

## Decisions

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

Plan step 6: T023 router tests (R8 cases 2, 3 and the tick part of 7), then the Linux check T024
(card still on the Linux PC; include a run that hides the window in the tray and shows it again
under Wayland, the T018 destroy and reopen path, and a recording with **View in preview** and
**Back to preview** for the moved view). Ask the maintainer for a go before any foreground run.
