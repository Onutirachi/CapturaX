# Handoff history: Reliability

Finished sessions, newest first. The current state is in [handoff.md](handoff.md).

- T055: the maintainer's rows of quickstart part 4 passed on Windows (4, 6, 7, 8, and the rate change listened to):
  [measurements.md](measurements.md), "the maintainer's rows".
- Row 6 found a defect, fixed in the sleep commit: with a live open, the time asleep counted in the preview's 60 s, so
  it gave up at the wake. A failure from before a wake now counts from the wake (FR-002, contract rule 9).
- Row 8 ran at 1080p60 under a synthetic load, not 4K60 with a game: nothing here gives 4K60.

Before that:

- T054: the agent's rows of quickstart part 4 passed on Windows (1 to 3, 5, 13, 14):
  [measurements.md](measurements.md), "By hand, Windows". No code changed.
- After a rate change the sound comes back with a 2 ms hole in its first 10 ms. Another program has it on the
  same output, so it is not the app's and nothing compensates for it.

Before that:

- T053: on Windows the preview, the sound and the live are within 1 ms of `main`:
  [measurements.md](measurements.md), "Windows half". The app's own live runs could not decide 1 ms, so the live
  was measured with the recorder and server alone. No code changed.

Before that:

- T052: on Windows the four tests of FR-026 passed 50 of 50 under load on the finished code, and all four
  fail with the sound moved 50 ms: [measurements.md](measurements.md). No code changed.

Before that:

- T051: quickstart part 4 passed on the Linux PC, rows 9 to 14 (row 12 in T047's session):
  [measurements.md](measurements.md), "By hand, Linux". No code changed. Phase 11 is done.

Before that:

- T050: on the Linux PC every latency median of the branch is within 0.4 ms of `main` (preview, sound and
  live, 18 runs): [measurements.md](measurements.md), "Latency (SC-004)". No code changed.

Before that:

- T049: the four tests of FR-026 passed 50 of 50 under load on the Linux PC, and all four fail with the
  sound moved 50 ms: [measurements.md](measurements.md). Part 1 stands from T048 (only documents changed since).

Before that:

- T048: on Windows the tray icon and its menu run on a `tray` thread of their own, so an open menu no longer
  stops the app (research R11, "As built (T048)"). Dropping the tray closes an open menu and waits.
- Four new tests, with a simulated menu; each of four broken variants fails one (FR-027). Quickstart
  step 5 passed in the real app: [measurements.md](measurements.md), "Tray menu open (SC-007)".
  Script: `scratch/t048-menu.py`.

Before that:

- T047: the preview and the live take only a real sleep for one, from `platform::suspended()` (research R11,
  "As built (T047)"). A paused app no longer reopens the device.
- T046 corrected, in its own commit: on Linux the clocks alone missed a suspend-to-idle, so logind's notices
  count too; on both systems a sleep of 10 s or more shows as soon as the app runs again (research R11,
  "Linux, corrected" and "Both").
- Each of nine broken variants fails at least one test (FR-027). Quickstart step 12 (Linux, a real sleep)
  passed in both sleep modes, with a live too, woken by the PC's own alarm. Step 6 (Windows) is still
  the maintainer's.

Before that:

- T046: `platform::suspended()` says how long the PC has slept since the first call. Windows: the system's
  suspend and resume notices; Linux: the difference of its two clocks (corrected in T047's session).
- Five tests on Windows, four on Linux; each of nine broken variants fails at least one (FR-027).

Before that:

- T045: a device prepared again is missing or present by the hub's real state, by one rule for the
  recording and the live; before, the live always cleared the mark and the recording always kept it. The
  two `#10c` notes are gone (research R12, "As built (T045)").
- Three tests, one of them through the real hub, in place of the one that kept the old behavior; all
  three fail on the old behavior (FR-027).

Before that:

- T044: the audio menu's Auto row takes the name of the disconnected input only when the choice is Auto.
  With another input chosen and unplugged, on a device with no paired input, it says `Auto (none)`.
- One new test, `auto_never_names_a_chosen_input_that_left`; it fails on the old behavior (FR-027).

Before that:

- T043: on Linux the preview shows **Blocked** with the device's name when this user may not open it: the
  last used device (another one listed does not take its place; the user can pick it), or the first
  blocked one when none is listed. It opens by itself within 3 s of being allowed.
- The open point is answered: GStreamer's monitor never hears a permission change, so the app starts a
  new one, as Windows does when camera access is back (research R10, "As built (T043)").
- Six new tests; each of nine broken variants fails at least one (FR-027). In the real app on the Linux PC, with two
  virtual cameras (quickstart step 9): both cases above named, then played; all removed.

Before that:

- T042: `blocked_cameras()` gives the node, the capture's id and the name of each capture node that
  refuses this user (`crates/platform/src/linux/camera.rs`); empty on Windows. The `id` is new in the
  contract: T043 compares it with the wanted device, and two equal cameras do not mix.
- Five tests on sample folders; each of seven broken variants fails one (FR-027). On the Linux PC, with
  a virtual camera: empty when allowed, named after `chmod 000`, empty again once allowed; all removed.
- A virtual camera needs a program feeding it and `udevadm trigger --action=change` before the
  `chmod` to be seen as a camera (research R10, "Limit"): `scratch/t042-live.sh` has the steps, for T043
  and quickstart step 9.

Before that:

- T041: `a_viewer_joins_and_another_sees_no_gap_during_an_attack` (`crates/live/tests/server.rs`), on a
  running server: 4,200 addresses seen, wrong passwords past the limit and going on, 126 connections that
  never finish their request, 64 of them reopened all along. A friend with no key plays in about 3.1 s
  (1 s refused, 2 s of late password); the viewer already watching gets every chunk in order, with no
  wait over about 0.1 s.
- Not in it: IPv6 networks (a PC has one IPv6 loopback address; the `clients.rs` and `server.rs` unit
  tests cover the /64) and a full table of wrong passwords (`viewers.rs` unit tests).
- 12 repeats beside the whole check: none failed. Four broken variants each fail (FR-027): a full table that
  refuses, 5 s kept when crowded, no late answer, a connection in use closed as if waiting.
- The attack's sockets are reset when dropped: closed the usual way they used up the ports of Windows
  and failed other tests.

Before that:

- T040: past 112 of 128 connections only a valid key (`k=`, any route) is served, `503` for the others;
  past 96 a request has 1 s, also one already awaited; at 128 the connection waiting the longest closes
  without an answer. "Waiting" includes one that sent only a part of its request, and one kept open
  between requests; a password held 2 s is in progress.
- The closed one gives its place at once (`Phase::Closed` in `Connections`, `server.rs`); its thread ends
  right after. A client past its 64 gets `429` first, so it never costs another one its connection.
- Six new tests, one of them in place of the old 128 test; each of seven broken variants fails at
  least one (FR-027). 12 repeats of the crate's tests: none failed.

Before that:

- T039: each key keeps the ids of its open `/live.mp4` connections, oldest first; a third one closes the
  oldest (`Viewers::extra_stream`, `Shared::close_connection`). The two left play on, still one viewer.
- Found on Windows: shutting a socket does not wake a write blocked on it, so a stalled stream stayed
  open 9.7 s. `/live.mp4` now writes without blocking (`Connection::send_stream`; research R9).
  Event streams and HLS still use blocking writes (`Connection::send`): T040 closes only connections
  with no request in progress, so it does not meet this.
- Three new tests; without the close, with blocking writes, with the newest closed or a limit of 3, at
  least one fails (FR-027). The tab handover tests pass; their streams only got ids.

Before that:

- T038: `Viewers::answers_late` is true with more than 20 wrong passwords in the last 60 s, from every
  client; it keeps only the times of the last 21. The 21st wrong one is already late.
- The password is checked first and only its answer waits, so parallel tries count at once. Every answer
  waits, also the per-client `429`, the `503` and a live with no password; the wait holds no lock.
- `Connection::hold` ends early, with no answer, when the client leaves or the server stops.
- Three new tests; without the wait, with a lock held in it, or without its end they fail (FR-027).
  The one part no test needs: without the stop check, stop still ends in 1 s, as it shuts the sockets.
  The run against a real server is T041.

Before that:

- T037: `crates/live/src/clients.rs` holds `Client` (IPv4 address, or IPv6 /64) and `make_room`, used by
  the connection and request limits and by the wrong passwords. Both tables hold 4,096.
- A full table drops the idle record unused the longest. Idle: nothing open; for wrong passwords, not in
  its wait. With every record in its wait, a new client gets `503` before its password is looked at
  (`Mint::Busy`): refusing only wrong ones would give free, uncounted tries.
- Rules 1 and 2 of the contract and both full tables have tests; each failed without its part of the
  fix (FR-027). The run against a real server is T041.

Before that:

- T036: `AudioState::Unavailable` (tag `warn`, card with no action), from `Connected`. `state()` gives it
  over any other while there is no connection and a video device is open, also with No audio chosen.
- `Connected(false)` closes the session, so the sides' `Failed` that follow say nothing. Its input, or
  one that had failed, waits as Disconnected and opens when the new connection reports it `Added`. If
  that comes before the chosen output, the sound starts on the default and moves to it, as today.
- With the preview hidden or in a state of its own, the audio says nothing, as its other states (FR-018).
- Four new tests; each failed without the fix (FR-027). Not run in the app yet, nor its look seen:
  quickstart rows 10, 11 and 13 (T051).

Before that:

- T035 (Linux): a PipeWire that does not answer at start is tried every 1 s, like one lost later. The
  thread ends only if its loop (or PipeWire's own client setup) cannot be made.
- New `AudioEvent::Connected(bool)`, sent only when it changes: false comes before the endpoints are
  `Removed`, true once the new server has answered, before `Listed` or `Added`. A healthy start sends none.
- The app does not show it yet (`AudioController` ignores it): that is T036.
- `--list-devices` without PipeWire says "PipeWire is not running" at once, not after its 10 s wait.
- `crates/platform/tests/pipewire_connection.rs` runs a private PipeWire with no devices: missing, started,
  killed, started again. It fails without the fix (FR-027). CI installs no server, so there only the
  missing one is tested. Not run in the app: that is quickstart rows 10 and 11.

Before that:

- T034: only an encoder failure that repeats leaves the encoder out for the run. After a passing one,
  **Try again** (now `RetryAsked`, its own event) skips that encoder once; Start, Go live and their keys
  begin with the first one again. Nothing is tried by itself.
- A live started by **Try again** leaves the encoder out until it ends, so an Apply does not go back to
  the one that failed. With no other encoder, the same one is tried again.
- With at most one skipped (data-model), a second passing failure goes back to the first encoder: with
  NVENC and AMD both failing, H.264 Software is never reached.
- Proven by unit tests with simulated failures, each run once without its part of the change and failing
  (FR-027). No real failure was provoked and the notice was not clicked in the app.

Before that:

- T033: an encoder has 10 s to open, then 1 s to give a key frame (`encoders::check`). Each is checked on
  its own thread; one that never opens is left out and its thread abandoned. How and why: research R6.
- The encoders are checked in turn, so each stuck one delays the table by up to 10 s; the panel shows
  H.264 Software meanwhile.
- Tested with simulated encoders (opens in 3 s, never opens, encodes in 2 s) and this PC's real ones
  (same table as before). No stuck driver was provoked, and the panel was not watched in the app.

Before that:

- T032: an encoder's failure now says whether it repeats (`encoders::failure`), carried by
  `RecordError::EncoderFailed(Failure)`, with one log line. The texts and their sources: research R6.
- The app does not use it yet: every encoder failure still leaves the encoder out for the run. That
  changes in T034.
- Proven by unit tests with NVENC's texts as its source writes them; no real failure was provoked.

Before that:

- T031: the audio's Reconnecting tag, card and **Try again** needed no change in the look. Seen by the
  agent in both themes, in the full and the icon toolbar, with the pt-BR texts and a long device name.
- They were rendered with `slint-viewer --screenshot`, which opens no window, from the real toolbar and
  menu with sample rows. Not seen in the running app, nor by the maintainer; the images are
  `scratch/t031-*.png` (not in git). The shadows are not drawn there.

Before that:

- T030: a recording's or a live's input that fails is tried at 1, 3, 8, 13 s... with no end, whatever
  the error (in use and blocked too), in place of every 2 s. The tries last until a capture reports
  `Opened`; then a new failure starts at 1 s again.
- A removal ends the tries, and the device's return opens it at once (before, a failure other than
  `Gone` could wait out its 2 s). While the preview opens the same input, or releases it, the try
  waits; the preview's samples end the tries.
- Proven by unit tests with simulated time only, as T029: no real service restart was run.
- T059 (the maintainer's decision): the router tests in `app/src/features/live/router.rs` wait for the
  second renewal, or for both openings, in place of 250 and 50 ms. With the router's thread 300 ms late,
  five of the old tests fail and none of the new; 50 of 50 runs passed on Windows with every processor
  busy. Only tests changed.

Before that:

- T029: a preview side that is `Reset` shows Reconnecting and is tried at 1, 3, 8, 13 s... on the same
  device and in its mode, each side with its own times. In use ends the tries; after 60 s the input or
  the default output fails, and a chosen output gives way to the default. `Removed` ends them at once.
- The doubt about the service restart: a reopen told "invalidated" by a device that stays is now
  `Reset`, a try that failed, so it does not end the tries (research R3). A first open still gives `InUse`.
- `ui.rs` had to name the new state to compile, so the tag, the card and **Try again** of T031 are
  written, with T024's texts (pt-BR too). Nobody has seen them on screen yet.
- Proven by unit tests with simulated time only: no real service restart or sample rate change was run.

Before that:

- T028: an exclusive output writes only when the device asks; 20 waits of 100 ms in a row without it
  are `Reset` (`Gone` when the endpoint left). A lost device is still told within 100 ms.
- The first period is now filled with silence before the start, as Microsoft's sample does
  (research R3): without it a device could wait for a write that never comes.
- Proven by unit tests, and opened on one real output (Open checks); no real stall was provoked.

Before that:

- T027: `AudioError::Reset` (Windows): a running stream whose device is invalidated, whose service
  stopped or whose resources were invalidated, while the endpoint stays. An open still gives `InUse`.
- An endpoint state Windows cannot say counts as staying: `Gone` waits for a device event that may
  never come (data-model "Audio error").
- Until T029 the controller shows `Reset` as Device in use, as before; the code that ended a
  stream is now in the log.
- Proven by unit tests only: no real service restart was run (the acceptance does it).

Before that:

- T026: SC-001 holds. `ReturnRun` and `Return` in `app/src/core/route.rs` run the real router, source hub,
  preview, device source, recording and live over a simulated device and clock; no app code changed
  besides making the device source's executor functions generic over the hub's backend.
- 5 of 5 after 3 s, for all three together and each alone, also when the device works again just
  after a try (the longest wait: 5.8 s with an opening of 0.8 s). A device slower than 1 s to its
  first frame would pass 6 s in that worst case.
- Six forced defects (steps, 60 s limit, moment of the failure, the hub's try, its taps, the
  preview's turn): each made the tests fail.

Before that:

- T025: the hold of the last frame and the tries with no limit already came from T020 to T022; new tests
  prove 10 minutes of it in the recording and in the live.
- The recording's "Source missing for" counts from the failure, not from its report, which on
  Windows can come 1 s later: `Change::Missing` and `Event::SourceMissing` carry the moment.

Before that:

- T024: Reconnecting has its own state id (`reconnecting`), the texts of FR-025, **Try again** and the
  `refresh.svg` icon (the agent's choice, open to correction). The title is `Texts.reconnecting`, for
  the audio's tag and card to use too (phase 6).

Before that:

- T023: `PreviewState::Reconnecting(id)`, entered when a session that played fails with `Failed`. It stays
  while a try opens the device. **Try again**, or picking the same device, tells `Note::TryDeviceAgain`;
  leaving it for anything but Playing tells `Note::PreviewLeftDevice`.
- The 60 s: `device_source` tells `Note::PreviewGaveUp` and the preview shows Failed.
- The preview takes tries only while Reconnecting, not in Failed as planned: it would have opened and
  failed every 5 s beside the recording. When the device plays again without it, `Note::DeviceBack`
  has it join, also from In use or Blocked.
- In the tray the tries end for the preview; the device opens again when the window is shown.

Before that:

- T022: a try that starts tells `Note::TryDevice`; `route.rs` gives it to the preview
  (`Event::TryDevice`), then to `device_source` (`Event::Reopen`, which gives `Command::Reopen` unless
  the record ended meanwhile). `Note::TryDeviceAgain` is **Try again** while reconnecting: the next
  try is now, by the same way.

Before that:

- T021: `device_source` keeps one `Reconnection` per device; its tick gives `Command::Reopen`, which
  asks `Hub::reopen_lost`. The try ends with the session's events, or with `NotReopened` when the hub
  has no session of the device. `Note::DeviceRemoved`, told by the preview, ends the record.
- Each new test was run once with its rule broken and failed.
- No signal and Blocked during the tries were not in the data model: now they are.

Before that:

- T020: `Hub::reopen_lost` (`app/src/services/sources.rs`) is the try's last step: it opens a device
  only while `Hub::is_lost`, with all its taps. One lost to No signal is left to `retry_signal`, which
  the router already asks for after each such error, so the two never answer for the same loss.
- Rule 7's test runs 500 fixed pseudo-random sequences of 40 events; it fails without the "still lost"
  check.

Before that:

- T018: `Backoff` (`app/src/core/backoff.rs`): the owner asks `next_try` and `gives_up_at` for its
  timer, then calls `start_due` or `try_again`, and `try_failed` when a try ends. Steps count from the
  start of the try before; one that takes longer than its step is followed at once. Nothing uses it yet: an
  `expect(dead_code)` in `core/mod.rs` makes clippy fail until T021 removes it.
- T019: `SessionEvent::Error` carries `Failure { error, at, played }`; T021 starts a record only when
  `played`, from `at`. The monitor keeps the devices reported removed (`monitor::DEPARTED`), and the
  Windows error thread waits for that, 1 s at most, then reads the list as before.

Before that:

- T017: `sixty_seconds_of_late_frames_are_all_in_the_file` (`crates/record/tests/pipeline.rs`): 3600
  frames, 0 repeated, 0 lost, read back from the file. `push_arriving` gives a frame its own arrival on
  simulated time.
- One frame in 30 is held back, the others are on time. With every frame late the test also passed
  without the tolerance, as the feeder learns a constant delay; as it is, without the tolerance it
  gives 7 repeated and 7 lost.

Before that:

- T016: Stop marks the end; the feeder ends the file by itself, at the first of: a frame captured
  after Stop, the slot of Stop's moment sent, or 100 ms. It never blocks. A live does not wait.
- The app let the video source go before the end of stream, so no late frame could come. Now
  `Note::RecordingStopping` lets only the sound's taps go, then Stop; the source goes once the file is
  finished (`RecordingReleasing`), so a device stays open for that moment more (research R4).

Before that:

- T013: `Pacer::new` and `Feeder::new` take a `tolerance`; `Output::tolerance` (`pipeline.rs`) gives
  `FILE_TOLERANCE` (100 ms) to a file and zero to the live, whose deadlines are today's.
- Five new tests. Without the tolerance in the deadline three fail; the other two hold the choice
  between file and live, and that a frame on time is sent at once.
- Until T016, Stop loses up to about 100 ms at the end when the source is still or stalled: those
  repeats wait for their deadline and `Recorder::stop` halts the feeder at once. Do not leave T016 out.

Before that:

- T015: each hub works out a tap's depth from its consumer and the open session's rate, also after a
  reopen: `sources::file_tap_depth` (100 ms of frames, 2 to 32) for the recording,
  `LIVE_TAP_DEPTH` (2) for the live. A screen counts twice its rate (`screens::feed_depth`), as it
  may give that many frames; why, the portal's limit and the Linux camera's buffers: research R4.

Before that:

- T012, the gate, passed: `mp4mux` waits for late video and loses nothing, whatever latency the inputs
  declare (research R4). T014 (the added `min-latency`) is dropped as not needed.
- The test, `a_file_keeps_everything_when_the_video_is_late`, is a unit test in
  `crates/record/src/pipeline.rs`: it pushes past the feeder, which would repeat the late frames
  today. It failed when the loss was forced (3 s bursts).

Before that:

- T008: `log::log_panics` (`app/src/log.rs`): thread, place, message and backtrace in one log line, then
  the default hook. The log writes to stderr without `eprint!`, whose panic would lock the hook.
- T009: `Server::start` returns `io::Result`; `Event::Bound` carries a `Refusal`, so a server that does
  not start shows "Live not started: <reason>". `examples/probe.rs` never started a server: no change.
- T010: `capture::set_option`, also for the screen capture's two options (research R8). It covers a
  value out of range and a property that cannot be written.
- T011: the parts' lock is taken as it is after a panic.
- Each of the five new tests was run once without its fix and failed (FR-027).

Before that:

- Phase 2: `Recorder::start_simulated` (`crates/record/src/pipeline.rs`) and `feeder::Time`, behind the
  feature `test-support`; a tap has its own in `tap.rs`. 50 of 50 under load:
  [measurements.md](measurements.md).
- The plan was approved, with the delay (not a refusal) past 20 wrong passwords a minute (FR-020).
- Both open questions answered (option A each) and recorded in the spec's Clarifications.
- [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
  [contracts/](contracts/) and [quickstart.md](quickstart.md). The sources the diagnosis cited from
  memory were opened, except the ones no decision here uses.
- Checked on the Linux PC: a blocked camera's name stays readable (research R10). Cleaned up after.
