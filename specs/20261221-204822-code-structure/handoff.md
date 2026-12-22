# Handoff: Code Structure

**Updated**: 2026-12-22 (T028) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-7 (T001-T028) are built: fifteen features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`, `sounds`), each with its logic, executor
and interface (`inputs` and `sounds` have no interface). Step 7, the sound split, is done on
Windows: the shared audio service in `app/src/services/audio.rs` (T025), `preview_audio` (T026),
`inputs` (T027) and `sounds` (T028); `app/src/sound.rs` and `app/src/sounds.rs` are gone. Its
Linux check is still to run. Everything else still runs in `App` through `Msg::Legacy`. Earlier
sessions: [handoff-history.md](handoff-history.md).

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

Linux after steps 3, 4 and 6: handoff history (T024: 1304 passed, 10 ignored, and a run with the
card: tray hide and show, a recording with View in preview and Back to preview). Linux not
checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026 to T028 (as
T018: build, clippy and tests per step; the Linux run after step 7 covers a recording with an
input, System and an app track, and the event sounds).

## Done in the last session (2026-12-22)

- T028: `app/src/features/sounds/` (logic `Sounds` with `Router` and `Queue` in
  `logic/router.rs`, moved from `app/src/sounds.rs`; `io.rs` with the embedded sounds, the voices
  and the output-only session). `app/src/sound.rs`, `Shared::sound`, `App::sound`,
  `UserEvent::SoundSession` and `UserEvent::PlaySound` are gone. `Note::PlaySound` reaches
  `sounds::Event::Play`; the preview audio's commands `OutputOpen` and `OutputClosed` became the
  note `PreviewOutput(OutputState)`; an output-only session's `Closed` tells `AudioReleased`. R8
  test: `the_inputs_and_the_event_sounds_hear_an_open_before_the_executor_tries_it` (preview audio
  logic) and `the_preview_opening_closes_its_own_session` (sounds logic).

## Decisions

- The agent (T028): the event sounds read the output a sound plays on (`sound_output`) and the
  format the preview's output opened in (`output`) from the preview audio's fact as each event is
  handled; how the output is (Closed, Opening, Open) comes as the note `PreviewOutput`, since a
  change must act at once (an Open plays a waiting sound, an Opening closes the own session) and a
  fact read later could skip a state. The preview audio tells `Opening` before its `Open` (first
  of its notes), so the sounds' close is among the sessions closing when the held decision runs,
  as T027 does for the inputs; `Closed` after its `Close`, as the executor did.
- The agent (T028): the executor decodes the sounds (`Io::new(audio)`, nothing without sound) and
  hands each one's length to the logic (`Sounds::new`); it answers each play with `Played(length)`
  (None: it did not begin), which the queue reads. `App::play_sound` stays for the recording and
  the live until they move (steps 9, 10): it hands `sounds::Event::Play` over at once
  (`handle_now`), as the sound played at once before.
- The agent (T028), accepted differences (FR-001 behavior kept): the sounds hear the preview's
  output just after the preview audio acts on it, not inside its executor (same drain); the queue
  hears that a viewer sound began from the executor's answer, later in the same drain; the
  sounds' timers tick with the features by their wake, before `App`'s recording and live ticks;
  the quit asks their session to close in their own step, after the inputs' captures and before
  the preview session (before: after it), and the preview audio's quit still waits for them all;
  a reopen of the output tells `Opening` even with no session open or queued (the executor
  ignored it then; the controller asks a reopen only with a session).

- The agent (T027), how the order of today is kept (FR-001): `Sound` gave up an input its
  capture stream held exclusive before the executor decided whether a new preview session waits.
  Now the preview audio's `Command::Open` always queues the session (the executor answers
  `Queued`, its `told` reset so the answer always comes) and the logic tries it
  (`OpenQueued`) on that answer only: the notes to the inputs, told before the `Open`, are queued
  ahead of the answer, so the capture's close is among the sessions closing when the held
  decision runs. The logic forgets its own `queued` wake when it asks an `Open`, so no other event
  tries the session before the answer. Same drain, no time added.
- The agent (T027): whether the preview's closing session still holds its input (today: the
  executor knew it was open, not only queued) is read from the audio service as the inputs'
  `PreviewClosing` is handled (`Audio::is_closing`, in `features::Bound::handle`); the preview
  audio's logic tells the number of the session it last asked to open (`asked`).
- The agent (T027): until the recording and the live move (steps 9, 10), `App::start_tap` and
  `App::drop_tap` start and let go of their taps through the inputs' executor
  (`All::inputs_io`) and tell the logic at once (`handle_now`: `TapAdded`, `TapRemoved`), since
  the recorder needs the tap's number at once; `All::tap_ratio` gives the `[record]` and `[live]`
  ratios. Tap numbers come from the executor (`Io::last_tap`), no longer from the hub.
- The agent (T027), accepted differences (FR-001 behavior kept): the inputs hear the monitor and
  a reopened input just after the preview audio acts on them, not just before (same drain; the
  session's reopen and the capture's close are both asked of their own threads); their retries
  and release waits tick with the features by their wake, after the preview audio, not on every
  loop in `App`; the quit asks the inputs' captures to close in their own step, just before the
  preview audio's quit, which still waits for them all.
- The agent (T026): the executor answers `Event::Queued(wake)` when the queued-session wake
  changes and `Event::Opened` when a session opens (starts the `--stats` `[audio]` clock).
  Microphone access and the device's audio link are read in `features::Bound::handle` per event
  (`Input`), the link only when `PreviewAudio::wants_link` says so. `--no-audio` and the test
  video: only Volume and Wheel act.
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

The Linux check of step 7 over SSH (as T024), on the Linux PC where the card is: pull the branch,
build, clippy and tests there; then a run with the card: a recording with an input track, System
and an app, a preview input switch while it records, and the event sounds (screenshot, record
start and stop, heard in the log as `sound: ... playing`; one with the preview audio closed, so the
output-only session opens and closes after 3 s). Then plan step 8 (T029, the hubs to
`app/src/services/`). The card stays in the Linux PC (the regression pass later keeps its order:
Linux half first, then the card moves once to Windows).
