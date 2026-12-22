# Handoff: Code Structure

**Updated**: 2026-12-22 (T032) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-7 (T001-T028) are built: fifteen features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`, `sounds`), each with its logic, executor
and interface (`inputs` and `sounds` have no interface). Step 7, the sound split, is done on
Windows: the shared audio service in `app/src/services/audio.rs` (T025), `preview_audio` (T026),
`inputs` (T027) and `sounds` (T028); `app/src/sound.rs` and `app/src/sounds.rs` are gone. Its
Linux check passed (handoff history). Step 8 is under way: the device and screen hubs are in
`app/src/services/` (T029), unchanged; the sixteenth and seventeenth features, `device_source` (T030)
and `screen_source` (T031), no interface, hold the recording's and the live's devices and screens,
windows and casts; the eighteenth, `source_tabs` (T032), keeps the Record and Stream panels'
Screens, Windows and Screen or window tabs. Everything else still runs in `App` through
`Msg::Legacy`. Earlier sessions: [handoff-history.md](handoff-history.md).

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

Linux after steps 3, 4, 6 and 7: handoff history (T024: 1304 passed, 10 ignored, and a run with
the card: tray hide and show, a recording with View in preview and Back to preview; step 7: 1346
passed, 10 ignored, and a run with the card: the event sounds, the output-only session, a
recording with the card's input, System and an app track, a preview input switch while it
records). Linux not checked after step 5 alone (covered by the step 6 run). No app run on Windows
for T026 to T032 (as T018: build, clippy and tests per step; the Linux run covered them).

## Done in the last session (2026-12-22)

- T031 moved to the handoff history.
- T032: `app/src/features/source_tabs/` (logic `SourceTabs`: the card tab shown, the Screens and
  Windows lists in their places, listing, the next list time, the thumbnails wanted, the windows
  picked in this run; per panel the Screen or window tab shown, the portal asked (picker or
  restore), the stream open, the card (name, window, size), restored once; `Edit::Token`).
  `io.rs` keeps the list worker, `Thumbnails`, the images and icons, and per panel the portal
  session asked, the open stream, the card image's session and image, a stream handed back.
  `ui.rs` reads what the panels show (`view`), sets the tabs' start (`init`, both former `init`s)
  and shows the cards. `Handed` and `OpenCast` moved to `app/src/services/cast.rs` (both features'
  executors use them). `app/src/app/source_cards.rs` and `source_portal.rs` are gone;
  `app/src/app/source_tabs.rs` keeps `App`'s side (the lock, the picks' effects, the Title bar
  switches, take and hand back, the panels shown on their cast tab, the facts read). `App` fields
  `cards` and `portals` gone. New notes `SourcePicked(Panel, Pick)` and `PanelCastChanged(Panel)`
  (to `UserEvent::SourcePicked`, `PanelCastChanged`); new fact `Facts::source_tabs`
  (`portal_source`, `panel_cast_open`); `UserEvent::SourceCards`/`SourceCast`/`CastImage` gone,
  `UserEvent::SourceTabs(TabsUi)` in their place. Boundary test: `capture::Screen`, `Window`,
  `Thumbnail`, `Rgba` added to the platform data a logic may name. 15 logic tests and a route
  test. Clippy, fmt and 1411 tests green; no app run (as T026-T031).

## Decisions

- The agent (T032): the logic keeps no serial or session number. The executor routes a portal
  session's events by serial (`App::cast_news` asks `Io::cast`, which answers the tab's
  `Event::Cast` with `asked` for the picker's answer, else hands the event back for the screen
  source) and drops the events of a card image session already closed (`Io::current`, in
  `features::Bound::handle`). The card image's session events and first frame go straight to the
  feature (`Event::Shot`, `Event::ShotFrame`): `App`'s check between the tabs and the screen
  source on `UserEvent::Screen` is gone.
- The agent (T032): until the recording and the live move, `App` keeps the Record panel's lock
  (it hands a pick, Choose or a card click to the logic only when the panel is free), the Title
  bar switches, what a pick makes the source (the window picked in this run, its Audio list) and
  the panels shown on their cast tab; it tells `Event::WindowsPicked` each time a picked window
  changes, and `Event::Show` where it showed the cards before. Start and Go live take the
  panel's stream through the executor (`Io::take`, then `Event::Taken`); an end hands it back
  (`Io::hand_back`, then `Event::HandedBack`, the logic keeping or closing it at once).
- The agent (T032), accepted differences (FR-001 behavior kept): a pick reaches `App` as a queued
  note (same drain), so a card the picker just chose first shows with the choice before it and
  shows chosen when `App` saves it; the card image's session opens before `App` saves the
  portal source (before: after); a cast pick shows every card again, not only the cast card; the
  restore's Devices tab follows a queued note; the shown tab's list is read again by the
  features' wake, before `App`'s tick (before: every loop after it); the quit closes the
  panels' portal sessions through the drain, at the same place in the sequence.

- The agent (T031): the screen hub keeps the sessions' state, so its bookkeeping of an event
  (`playing`, `lost`, `first_frame`, the tick's window checks and missing screens) runs in the
  executor as the event arrives (`Io::intake`, called in `features::Bound::handle`, as the inputs
  read the audio service), and the logic gets it as `Report`: the hub's changes, whether the hub
  took a loss, per consumer whether the window is minimized, held alone and framed, and the hub's
  next check, which the logic keeps for its wake (no other event changes it).
- The agent (T031): `App` still chooses the source (the choice, the panel's cast, the token, the
  live's Apply) and needs Start's and Go live's answer at once, so it holds through the executor
  (`begin`, `acquire`, `take_cast`, `start_cast`, `open`) and tells `Event::Held` with the hold at
  once (`handle_now`), as T030; a release tells `Released`. The pure parts are `Hold` methods
  (`acquired`, `stream_from`, `reapply`), tested. The portal's events: `App` keeps the panel's
  check, the executor keeps the stream (`Io::cast`) and the logic gets `CastNews`.
- The agent (T031), accepted differences (FR-001 behavior kept): what changes for a held screen
  reaches the recording and the live as a queued note, not inside the event (same drain; a ready
  source starts them in the same drain, R8 case 4, its router test in T033); a refusal (did not
  play in time, lost before frames, the portal failed) is told once and the hold waits as
  `Failed` until the consumer lets it go, where on `main` the release came inside the event; the
  hub's checks and the waits tick with the features by their wake, after the device source, before
  `App`'s 1 s tick (before: after it, in `about_to_wait`); a screen that goes away while idle logs
  "missing" before `App` lets it go.

- The agent (T030): `App` still chooses the device (record_device, live_device, the live's reopen
  in another mode) and needs Start's and Go live's answer at once, so it holds the device through
  the executor's `hold` and tells the logic at once (`handle_now(Held)`, with the native mode when
  it plays), as T027 does for the taps; a release tells `Released`. `App::session_event` reads the
  hub (the device, whether it plays, the preview's own session number) and whether the recording
  records, and hands one `device_source::Event::Session`; the logic tells the recording's change,
  the live's, the preview's session event, then the No signal retry, in that order (R8 case 1).
- The agent (T030), accepted differences (FR-001 behavior kept): a device that plays, fails,
  changes range, goes missing or comes back reaches the recording and the live as a queued note,
  not inside the session event (same drain, same order between them); the preview's session event
  is queued after them instead of handled at once, also when the preview joins a running session
  (R8 case 3: same end state); the waits tick with the features by their wake, the recording's
  then the live's, before `App`'s recording and live ticks (before: the recording's every loop
  after `App::tick`, the live's in `tick_live`). As on `main`, a wait that ran out keeps failing on
  each tick until the consumer releases the device, and only the live forgets `missing` when it
  prepares again (`// #10c:`).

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

T033: router-level tests of research R8 case 1 (a session event to the recording, then the live,
then the preview; the device source's logic test already covers the order) and case 4 (a ready
screen starts the recording or the live in the same drain, same end state). Then T034, the step 8
Linux check: build and tests first (the portal paths of T031 and T032 were only compiled on
Windows), then a run with the card for T030 (a recording and a live of the card, its wait, a
missing device while recording and live), for T031 (a recording and a live of a portal cast, the
picker cancelled, the sharing stopped from the system) and for T032 (the Screen or window tab:
the saved source restored on first show, Choose and Change, the card's image and size, a cancel
keeping the source, the stream taken by Start and handed back after Stop, the tab hidden closing
the session). The card stays in the Linux PC (the regression pass later keeps its order: Linux
half first, then the card moves once to Windows).
