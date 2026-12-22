# Handoff: Code Structure

**Updated**: 2026-12-22 (T026) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-6 (T001-T024) are done: thirteen features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`, `preview_audio`),
each with its logic, executor and interface. Step 7 is under way: the shared audio service in
`app/src/services/audio.rs` (T025) and `preview_audio` (T026) are done; `app/src/sound.rs` keeps
only the recording inputs and the event sounds (T027-T028). Everything else still runs in `App`
through `Msg::Legacy`. Earlier sessions: [handoff-history.md](handoff-history.md).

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

Linux after steps 3, 4 and 6: handoff history (T024: 1304 passed, 10 ignored, and a run with the
card: tray hide and show, a recording with View in preview and Back to preview). Linux not
checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026 (as T018:
build, clippy and tests per step; the Linux run after step 7).

## Done in the last session (2026-12-22)

- T026: `app/src/features/preview_audio/` (logic with `AudioController` in `logic/controller.rs`,
  moved from `app/src/audio.rs`; `io.rs` with the preview part of `sound.rs`; `ui.rs` with
  `show_audio` and the audio rows from `ui.rs`). `Wheel` moved to `app/src/core/wheel.rs`. The
  fact `Facts::preview_audio` (inputs, paired input, sound output, output format) and the note
  `PreviewAudioChanged`. R8 case 5: `an_audio_pick_is_saved_before_the_open_it_leads_to` (router)
  and `a_picked_input_is_saved_before_the_controller_hears_it` (logic).

## Decisions

- The agent (T026): until T027-T028, the preview audio executor calls what is left of `Sound`
  synchronously through `Shared::sound`, which keeps today's order (on Open the inputs give up the
  exclusive input and the sound player closes before the held/queue decision). The commands
  `MonitorHeard`, `SessionClosed`, `InputLive`, `InputLost`, `OutputOpen(format)` and
  `OutputClosed` stand for the notes and facts the inputs and sounds will read; the sounds read
  the output format from `facts.preview_audio.output()` already. App queues
  `preview_audio::Event::Released` after legacy `SoundSession` and `Capture` events; the executor
  answers `Event::Queued(wake)` when the queued-session wake changes and `Event::Opened` when a
  session opens (starts the `--stats` `[audio]` clock). Microphone access and the device's audio
  link are read in `features::Bound::handle` per event (`Input`), the link only when
  `PreviewAudio::wants_link` says so. `--no-audio` and the test video: only Volume and Wheel act.
- The agent (T026), accepted differences (FR-001 behavior kept): microphone access is read per
  preview audio event, not only at decision points; its check runs every 3 s by its own wake, not
  on the 1 s App tick; the queued open follows the wake and `Released`, not a poll every loop;
  `show_stream_audio` runs only when the published fact changes; the preview audio ticks with the
  features, before App's tick.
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

Plan step 7, the sound split (FR-013), continued: T027 (`inputs`), then T028 (`sounds`;
`app/src/sound.rs` and `Shared::sound` gone, the bridge commands become notes and facts). Built
and tested on Windows (T027 also moves `Taps`, which `services/audio.rs` still imports from
`sound::tap`);
the card stays in the Linux PC (Linux check after the step, as T024; the regression pass
later keeps its order: Linux half first, then the card moves once to Windows).
