# Handoff: Code Structure

**Updated**: 2026-12-23 (T039 done: the access feature) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan steps 3-7 (T001-T028) are built: fifteen features live in `app/src/features/`
(`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`, `screenshot`, `window`, `preview`,
`bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`, `sounds`), each with its logic, executor
and interface (`inputs` and `sounds` have no interface). Step 7, the sound split, is done on
Windows: the shared audio service in `app/src/services/audio.rs` (T025), `preview_audio` (T026),
`inputs` (T027) and `sounds` (T028); `app/src/sound.rs` and `app/src/sounds.rs` are gone. Its
Linux check passed (handoff history). Step 8 is done: the device and screen hubs are in
`app/src/services/` (T029), unchanged; the sixteenth and seventeenth features, `device_source` (T030)
and `screen_source` (T031), no interface, hold the recording's and the live's devices and screens,
windows and casts; the eighteenth, `source_tabs` (T032), keeps the Record and Stream panels'
Screens, Windows and Screen or window tabs; the router tests of R8 cases 1 and 4 are in (T033). Its
Linux check passed (T034, handoff history). Step 9 is done on Windows: the panels' shared code is in
`app/src/panels/` (T035); the nineteenth feature, `recording` (T036), has its machine, recorder,
encoder table, footer and the whole Record panel; the apps both Audio lists offer are the service
`app/src/services/apps.rs`. Its Linux check comes with step 10's (T040). Step 10 began: the
recording and the live share one pipeline shape and stats printer (`app/src/panels/running.rs`,
T037); the twentieth feature, `live` (T038, done), has its machine, server, pipeline, router keeper, footer, bubble and the Stream panel's rows and choices
(Devices, Audio, Quality, Title bar, category, the window picked). The pipelines that run are the
service `app/src/services/pipelines.rs`; the sources' features feed them (`Note::PipelineBuilt`)
and the audio taps are the inputs' (3a). The view reads the sources itself (3b-1). The device source, the screen source and the
source tabs let the holds go on the routing table's release (3b-2). The device source and the
screen source hold through their executors on `Hold` and tell `Plays` (with the session's mode,
format and range) or `Ready`, at once when the source already gives frames (3b-3, part 1). The
recording and the live choose their source themselves (`app/src/panels/source.rs`, what the system
and the hubs show read in `features::Bound::handle`), release and hold through notes, and hear
`HeldDeviceChanged`/`HeldScreenChanged` straight; Start, the Record key, Go live, Apply and the
swap are their events (3b-3, part 2). Commit 4: the view runs **View in preview**'s buttons and the
view across an Apply (4a); the recording and the live show "Starting…" (and the port's lock), the
live its pending changes (4b); each prints its own `[record]`/`[live]` line by its wake (4c); the
source tabs show the empty token's tab (4d). The twenty-first feature, `access` (T039), has the
Access category, the link gathering, the router check, the STUN lookup, the 30 s gathering as its
wake and the settings' Streaming rows; `app/src/app/access.rs` is gone.
Everything else still runs in `App` through `Msg::Legacy`. Earlier sessions:
[handoff-history.md](handoff-history.md).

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

Linux after steps 3, 4, 6, 7 and 8: handoff history (T024: 1304 passed, 10 ignored, and a run with
the card: tray hide and show, a recording with View in preview and Back to preview; step 7: 1346
passed, 10 ignored, and a run with the card: the event sounds, the output-only session, a
recording with the card's input, System and an app track, a preview input switch while it
records; step 8: 1395 passed, 10 ignored, and runs with the card: the card shared and on its own
for a recording and a live, missing and back; the portal's picker, cancel, saved token, the system
stopping each sharing; the Screen or window tab's restore, Change, take and hand back, close).
Linux not checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026
to T038 (as T018: build, clippy and tests per step; the Linux runs covered them).

## Done in the last session (2026-12-23)

- T039, one commit (`refactor: move Access into its own feature`). `app/src/features/access/`:
  the logic (`Access`: what was found, the lookups, the copy that waits, the live's UPnP switch, the
  next gathering as its wake; `link_row`, `picked_link`, `public_address_valid` and their tests
  moved in), the executor (the PC's addresses and the port's holder, `router::check` and the STUN
  thread, answered `CheckFailed`/`LookupFailed` when no thread starts, the clipboard, the rows) and
  the interface (Access's own callbacks and the settings' Streaming rows; the live's
  `category_changed` and `view_changed` tell `access::Event::Shown`). `features::Bound::handle`
  reads whether Access shows, the live's `bound()` and, when the event gathers
  (`Access::wants_net`), the PC's side. `LiveBound`, `LiveRouterStarted`, `LiveRouterFound`,
  `LiveServerClosed` route to Access; `Note::ViewerLimitPicked` to `live::Event::ViewerLimit`
  (`Command::SetViewerLimit`). Gone: `app/src/app/access.rs`, `App.access`, `StreamUi`,
  `StreamingRow` in `App`, `open_streaming_settings`, `live_set_viewer_limit`, `live_server_bound`,
  `live_bound`, `tick_access`, `access_wake`, `UserEvent::StreamUi`/`LiveBound`/`LiveRouterStarted`/
  `LiveRouterFound`/`LiveServerClosed`/`RouterChecked`/`Stun`, the Streaming `SettingChange`s,
  `All::live_ref`; the boundary test's list lost `access`. 1495 passed, 11 ignored (10 new); clippy
  clean. No app run.

## Decisions

- The agent (T039): the PC's side (addresses, the port's holder) is read in `features::Bound::handle`
  only for the events that gather (`Access::wants_net`, with the port the event's own edit gives),
  as the preview's camera access is; whether Access shows and the live's `bound()` are read for
  every Access event. The logic folds its own edits into a copy of the settings for the rest of the
  event (a port, an address, IPv4 when IPv6 goes). It names `core::net::Ipv4Addr` (the boundary
  test denies `std::net`; `core` has no input or output). The settings' Streaming rows are Access's
  (their changes were only Access's and the live's, which reads them at Go live); Presentation stays
  in `App`. The viewer limit reaches the server through the live (`Note::ViewerLimitPicked`), whose
  executor holds it.
- The agent (T039), accepted differences (FR-001 behavior kept): Access's events reach it as queued
  messages (same drain); the pending changes follow the password only (before: every Access
  event; the others change nothing pending, and `ShowPending` shows only a change); the 30 s
  gathering runs among the features' ticks, after the live's (before: after `App`'s tick); a
  router check or a lookup with no thread answers as a queued event after the row shown (before:
  inside the gathering; the row then shows the lookup's failure on `LookupFailed`); the viewer limit
  reaches the server after its save, through the live, in the same drain (before: at once).
- The agent (T038, 3b, commit 4): four parts, each its own commit (4a the view, 4b "Starting…" and
  the pending changes, 4c the stats lines, 4d the empty token's tab). "Starting…" is worked out by
  its consumer after each of its events from its machine and the source's wait in the facts; the
  sources tell `SourceWaiting` when a wait begins or ends, so no loop-turn poll is left. The pending
  changes are the live's own, on the notes that already followed a choice and the footer
  (`LiveChoicesChanged`, `LiveShown`, routed back to the live so the saved choice is read), reading
  only the hub's sessions and the portal (no screen or window list each second). The stats line's
  clock stays in `Running` (the pipelines service); the logic keeps only its wake (`StatsWake`),
  and the tap's drops are read in `features::Bound::handle` on a tick, as the live's chunks are.
- The agent (T038, 3b, commit 4), accepted differences (FR-001 behavior kept): **View in preview**,
  Start, Go live and Apply reach their features as queued messages from the callback, not through
  `App` (same drain); "Starting…" and the port's lock follow within the drain that changed them
  (before: the next loop turn); the pending changes no longer follow Go live and Apply themselves
  (nothing pending changes there: idle shows none, and an Apply's new choices show at the footer
  that follows) and follow Access's password as a queued message; the stats line's clock after an
  Apply starts at the build (before: the next loop turn), and a line is printed on the live's or the
  recording's tick (before: on the loop turn at or after its time); the empty token's tab saves its
  Source category before the panel shows (before: after), and the window is asked to show after the
  tab's view is read (before: before).
- The agent (T038, 3b, commit 3): in two parts, each its own commit: part 1 the holds on the
  features, part 2 the choice in the consumers (both done). A device's `Plays` carries the
  hub's `Playing` (its mode too: the live's lower output comes from the mode's even size and whole
  rate, `live::lower_output`, not from the video). The tab's stream reaches the screen source's
  executor through the cast service (`Handover::lend`), not a note payload (an `OpenCast` owns the
  portal's descriptor). In part 1 a screen's `Ready` still brings Start and Go live back to the
  choice, which finds the hold ready; part 2 decides with the consumers' events.
- The agent (T038, 3b, commit 3, part 2): what the choice reads of the system and the hubs is one
  value, `panels::source::Found`, read in `features::Bound::handle` only for the events that
  choose (Start, the Record key, Go live, Apply, the swap, a screen's `Ready`, the live's device
  `Plays`), so the logic stays pure and nothing is listed on other events. A screen's `Ready` runs
  the choice again, as on `main` (the Record panel is free while its source opens, so a new pick
  then is chosen). The live's `choices_now` is one function for the live's `Source` and Apply and
  for `App`'s pending changes until commit 4. The empty token's tab stays `App`'s
  (`Note::CastTabAsked`), as the panels' view (`source_view_changed`) is still there; **View in
  preview** across an Apply stays `App`'s (`LiveSwap` notes it, `LiveSwapped` shows it) until
  commit 4 moves `Lives::viewed`.
- The agent (T038, 3b, commit 3, part 2), accepted differences (FR-001 behavior kept): a release,
  a hold, a lent stream and a reopen of the choice run as queued notes after the consumer's event,
  same drain and same order (before: at once, inside the choice); a refusal's notice (no device, no
  source) is queued after the release it follows, as before; **View in preview** follows an Apply's
  new source after the live handled `Swapped` (before: just before it); the empty token's tab shows
  from a queued note; the view follows a held source's change as a note after the consumer's
  machine event (before: inside it, after); a recorded or streamed device's range reaches the
  pipeline from the consumer's executor (same log line).
- The agent (T038, 3b, commit 3, part 1), accepted differences (FR-001 behavior kept): Start, Go
  live and an Apply go on with the video `Plays` brings, without choosing and holding the device
  again (before: they ran again, found the same device held and playing, and told `Held` again,
  whose second `DeviceHeld` changed nothing for the preview); a source that already gives frames
  answers in the same drain after the hold's queued notes (the preview's lock), not inside the
  call; a device that opened gets its native height and rate at its `Plays` (before: at that second
  `Held`).
- The agent (T038, 3b design, 2026-12-23): the choice and the holds move into the features, as
  queued messages in the same drain (plan decision 3: the hubs are services called by executors,
  their answers come back as events), not a synchronous call: T042 leaves no `App` method to call.
  What a logic needs from a hub or another executor is read in `features::Bound::handle` as the
  event is handled (as the screen source's `intake`), never kept as a copy. 3b is four commits:
  (1) the view reads its sources itself (`view::logic::Input`, built in `Bound::handle` from the
  facts, the hubs and the screen source's portal; the screen name resolved there), and the view's
  tap on a held screen is the view's note `ViewTap` to the screen source; `App::view_sources`,
  `viewed`, `screen_viewed`, `device_viewed`, `view_screen`, `device_plays` go (the power reads the
  view's `device_plays` fact); (2) the release on a note (`ReleaseSources`): the view's end, the
  device source, the screen source (a live portal cast handed back to the panel through the cast
  service), then the consumer's `Released`; (3) the hold on a note: the consumer's logic chooses
  (its executor reads the screens, the windows, the portal and the hub's session for the device) and
  tells `HoldDevice`/`HoldScreen`; the source features hold through their executors and tell
  `Plays`/`Ready` at once when the source already gives frames; Start, Go live, Apply and
  `LiveSwap` become the consumers' events; `HeldDeviceChanged`/`HeldScreenChanged` go straight to
  them; (4) the pending changes, "Starting…" and the port's lock, **View in preview**'s buttons and
  the `[record]`/`[live]` lines into the features.
- The agent (T038, 3b, commit 2): no `Note::ReleaseSources`: no feature tells it, so the shared
  list is a function, `route::release(consumer)`, used by the two routes and by
  `App::release_sources` (handed at once with `handle_now`, as the prepare paths need the old
  hold gone before the new one). The cast handed back passes through a service slot keyed by panel
  (`services::cast::Returned`), not a note payload (an `OpenCast` owns the portal's descriptor);
  the repicked portal in `prepare_screen` releases through the feature and closes what the slot
  got. `Lives::lower` is no longer reset at a release: it is set at every Ready before
  `App::prepared` reads it, so the reset was never read.
- The agent (T038, 3b, commit 2), accepted differences (FR-001 behavior kept): **View in preview**
  is asked to end once per release, before the device (before: before each kind held; it does
  nothing when not viewing, and a viewed source is always held); a portal session handed back
  reaches the tab's logic as the executor's queued answer, after the consumer's `Released` (before:
  at once, inside the release); the screen source logs "released" from its logic, after the hub
  call (before: before it).
- The agent (T038, 3b, commit 1), accepted differences (FR-001 behavior kept): the view's tap on a
  held screen is made or dropped as a queued note just after the view's own commands (before: just
  before End, just after Start and Changed); a frame of the old session meanwhile is dropped by
  the inbox (it takes only the session set); the power reads whether the viewed device plays from
  the view's fact, set at each view event (before: from the hubs at each 1 s tick; a held device's
  missing and back reach the view as `Changed`).
- The agent (T038, third commit): in two parts, each its own commit: 3a the pipelines and the
  feeds (done), 3b the holds and the rest (next step). 3a's design: the `Running` of the recording
  and of the live moved from their executors into the service `services/pipelines.rs` (lent as
  `Shared::pipelines`; only the feature's own executor puts it in or takes it out), so the
  pipeline's gstreamer handles never pass through a logic or a note. The recording's
  `OpenSources` and the live's tell `Note::PipelineBuilt { consumer, audio }` (`audio`: the
  sources in effect as `inputs::logic::Tapped`, by their number in the plan; the live's from the
  choices it built with, so the taps match its tracks), routed to `DeviceSource(Feed)`,
  `ScreenSource(Feed)`, `Inputs(Feed)` in today's order (device, screen, audio). Each feeder's
  logic asks its executor (`Tap`, `Feed { framed }`, `Tap { audio }`), which reads the pipeline from
  the service; the inputs' executor keeps each consumer's taps and hands each tap's ratio to
  `Running` (`add_ratio`), so the stats printer reads `Running::ratios`. `RecordingReleasing` is
  routed to `Inputs(Unfeed)` then `App`; `LiveReleasing(Feeding)` to the three `Unfeed`s then
  `Live(Released)` with no `App`; `LiveReleasing(All)` to `Inputs(Unfeed)` then `App`. The screen
  source tells the live's pages a minimized window as `Note::LiveMinimized` (`live::Event::
  Minimized` → `Command::SetMinimized`).
- The agent (T038, 3a), accepted differences (FR-001 behavior kept): a pipeline's feeds run as
  queued messages just after the build, same drain (before: inside `App`'s handling of the note);
  an input tap's `TapAdded` and `TapRemoved` reach the inputs' logic after all the consumer's taps
  started or went (before: each at once), so a capture stream's open or close is asked later in the
  same drain; the live's pages hear a minimized window as a queued note; the live's taps follow the
  choices it built with rather than the settings read again at the note (equal within the drain).

- The agent (T038): three commits, not two: (1) the machine, the server, the pipeline and the
  router keeper (done); (2) the Stream panel's rows and choices and the window picked with its
  Audio list (done); (3) the source glue and the taps leave `App` for both the recording and the
  live (`App::recording_source`/`live_source`, `attach_*`, `release_*`, `Lives::lower` and the
  taps, "Starting…" and the port's lock, and `App::print_pipeline_stats`, which becomes each
  feature's own line by its wake), with Go live, Apply, **View in preview** (`StreamUi`, as
  `RecordUi`), `from`, `viewed` and the pending changes (`live_choices` needs the held sources'
  native size and the hub), since the glue is shared and moving it for the live alone would
  split it.
- The agent (T038, second commit): the Quality source needs the capture hub (the session open for
  the live's device and whether the live alone holds it): the logic names the device in
  `ListScreens { device }` and the executor answers `Listed.device` (`Opened`), as the screens.
  The panel's choices are saved whole (`Edit::Live`), the known apps apart (`Edit::KnownApps`);
  every Stream panel choice tells `LiveChoicesChanged`, so `App` shows the pending changes.
- The agent (T038, second commit), accepted differences (FR-001 behavior kept): Quality is read
  and shown only while the Stream panel shows it (before: whenever the Devices rows were shown,
  also hidden; `App::apps_view_changed` shows it when the panel opens, as the Record panel's);
  the pending changes follow a choice as a queued note (same drain) and no longer follow the
  Devices rows being shown again (a change by itself shows within the second, by `LiveShown`);
  a pick, the Title bar and a typed app reach the live as events and the cards as queued notes;
  the Audio list and Quality show once the executor answered (same drain).
- The agent (T038): the sleep check keeps `platform::uptime` (read in `features::Bound::handle`
  as each live event is handled, with the server's chunks, `live::logic::Input`), not
  `Ctx::wall`: the wall clock jumps when the time is set, and `uptime` is what `main` measures
  (FR-001). `Ctx::wall` stays for the window's `WAKE_GAP` when it moves.
- The agent (T038), as T036: `App` prepares Go live's source and hands `Event::Go { from, source }`
  at once (`handle_now`) with the choices it was prepared with (`live::Source`: the video, the lower
  output, the settings in effect and the held cast's pick); an Apply's source is asked as
  `Note::LiveSwap` and answered by `Event::Swapped`. The pipeline just built is told as
  `Note::LiveBuilt`; `DropPipeline` and `Release` wait for `App`'s `Event::Released` after
  `Note::LiveReleasing(Feeding | All)`, with every step after them, so the taps push nothing into
  a pipeline dropped (FR-001 order kept). Back to idle with nothing built, the logic asks `App`
  to let the sources go (the old end of `live_event`). The server's, the pipeline's and the router's
  answers are queued events (`Bound`, `BuildFailed`, `RouterStarted`, `ServerStopped`); the logic
  counts the parts stopping from what it asked, and a build's own refusals (no source, no
  encoder) are handled after the steps, as `live_event` did.
- The agent (T038), accepted differences (FR-001 behavior kept): Access hears the bind, the router
  start and the server's close as queued notes, later in the same drain (before: inside the
  command); the footer's second and the sleep check follow the live's own clock (every second while
  it starts, runs or ends; before: `App`'s 1 s grid, also when idle, where nothing happened);
  "Starting…" and the port's lock are read every loop turn, as the recording's "Starting…"
  (before: with each footer shown); the tray, the taskbar, **View in preview** and the pending
  changes follow the footer as the queued note `LiveShown`; the tray's Live when idle and the
  Linux cast tab show the window from the drain (`ShowWindow`), not in `about_to_wait`; a failed
  encoder reaches the Record panel's Codec as a note before the machine's refusal; the openings'
  list is written to disk on the queued `OpeningsSaved`; the router cleanup at start is handed to
  the live at once (`handle_now`) from `App::clean_router`.

- The agent (T037): R2's "one event loop" is the router's drain: the recording's own loop went
  with T036; the live's (`App::live_event`, with its sleep check) went with T038's first commit.
  The printer reads the taps, so it stays an `App` method until the taps leave `App` (T038's
  third commit); then it becomes the features' wake (each feature's executor prints its own
  line through `Running`). The line's kind is chosen by the sample's `server` (None: `[record]`).

- The agent (T036, second commit): the logic keeps the panel's rows, the window picked and its
  Audio list (published in `facts.recording` for Start's source); what needs the system is asked of
  the executor and answered, as `Measure`: `ListAudio` → `KnownApps`, `ListScreens` → `Screens`
  (None while Quality does not show, so nothing is read), `ResolveApp` → `AppResolved`. A panel
  event applies its edits to a copy of the settings, so what it shows next reads them
  (`panel::save`); `Edit::Recording` saves the changed recording settings whole.
- The agent (T036, second commit): the apps service keeps an icon while either panel's last
  known list has its app; an icon change shows both panels' rows again (`Apps::take_stale`), the
  Stream panel's at its next show. `App` keeps until the live moves: Start, **View in preview**,
  "Starting…" (it reads `App`'s source glue), the watcher with the remembered apps, Escape over a
  sheet and the sheet closed with the panel, the Record Title bar forwarded from the source tabs'
  glue, and a pick's window app name (`Event::Picked { name }`, from the watcher).
- The agent (T036, second commit), accepted differences (FR-001 behavior kept): the Audio list and
  Quality show once the executor answered, later in the same drain (before: at once); a moved row
  moves in the shown list when its event is handled, not in the callback (FR-009, both panels); the
  Record panel's own changes no longer show the Stream panel's rows again (it is hidden then, and
  shows them when it opens); the sheet a picked executable goes to is read when its name comes back,
  and a typed app is added then (same drain); Codec shows a new table from the recording's own
  event, not from a note.

- The agent (T036): T036 is two commits: first the machine, the recorder, the copies, the encoder
  table and probe, Start's measures and plan, the footer and the bubble; then the Record panel (the
  Devices rows, the Audio list and its apps, Quality, the window picked with its Audio list, the
  Title bar switch, `on_source_moved` as an event for both panels, FR-009), which empties
  `App::recordings` and the `record_*` fields.
- The agent (T036): until the live moves, `App` keeps the source glue it shares with the live (the
  device and screen holds, the audio taps). Start: `App` prepares the source and hands
  `Event::Begin { source, settings }` (the settings in effect, the window's Audio list) at once;
  the logic asks `Command::Measure`, the executor answers `Event::Measured` (folder made, free space,
  local time, the names taken, found by `file_name`'s own loop so the check is the same
  `Path::exists`), the logic plans. The recorder built is told as `Note::RecordingBuilt`; `App`
  attaches through `All::recording_ref`. A step that needs the sources let go first (end of stream,
  discard, release, refusal, the exit) asks `Note::RecordingReleasing` and waits, with every step
  after it, for `App`'s `Event::Released` (`Recording::steps`), so the machine's order holds.
- The agent (T036): the `[record]` line stays in `App` (`Io::running`) until T037 shares the stats
  printer with the live. The live reads its encoder from `facts.recording.live_encoder` and tells a
  failed one as `Event::EncoderFailed`.
- The agent (T036), accepted differences (FR-001 behavior kept): the footer's second follows the
  recording's own clock from `Started` (before: `App`'s 1 s grid); the start's and the quit's limits
  tick by the recording's wake, after the other features' ticks (before: in `about_to_wait`); the
  steps after a release (the end of stream, the drop, the file removed, the refusal notice) run
  later in the same drain, once `App` answered, in the same order; what follows a recording outside
  the panel (the view, the preview's state, the Devices tab, the tray) comes as a queued note after
  the footer shows (before: inside `show_recording`); the Codec shows a failed encoder's loss from a
  queued note; the tray's Record when idle and the Linux cast tab show the window from the drain
  (`ShowWindow`), not in `about_to_wait`; the sounds and notices are notes (queued, same drain).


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

T040: the router tests and the Linux check of steps 9 and 10 over SSH, with the card: a recording
and a live of the card, a screen, a window and the portal; Apply to another source and another
size; the empty token's tab; View in preview across an Apply; "Starting…" and the port's lock; the
pending changes; the `--stats` lines; Access (the link, Copy, the router check and the lookup, the
30 s gathering during a live, the viewer limit during a live, the settings' Port, UPnP and Public
address rows). Then T041 (Quit as a router step) and T042 (the last of `App`). Build, clippy and
tests per commit on Windows (workspace: `cargo test --workspace`,
`cargo clippy --workspace --all-targets -- -D warnings`). The card stays in the Linux PC (the
regression pass later keeps its order: Linux half first, then the card moves once to Windows).
