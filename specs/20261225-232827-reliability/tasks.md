# Tasks: Reliability

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

Each code task ends with quickstart §1 green (format, clippy with `-D warnings`, tests; logs in
`scratch/`), then its own commit. Each fault's test is written with its fix and run once without it:
it must fail (FR-027), and the task's result line says so. No existing test is removed or weakened.
A task that touches Linux code is also built and tested on the Linux PC over SSH.

Phases follow the plan's steps, not one story each: the tests on simulated time (US6) come first
because the recording's tolerance relies on them, and US3 is split where its parts meet other code.
`[P]` = other files than the open tasks around it, no dependency on them.

Never stage the uncommitted `docs/roadmap.md` hunks (#10e's mockup, #18, #19), nor `scratch/`.

## Phase 1: Setup

- [X] T001 Record the baseline in `specs/20261225-232827-reliability/handoff.md`: number of tests of
  `cargo test --workspace` on Windows and on Linux; the number never drops

## Phase 2: Tests on simulated time (plan step 1; US6, P3, but first)

**Goal**: the four tests of FR-026 give the same result at any machine speed.
**Independent test**: 50 of 50 runs with every processor busy; a 50 ms shift makes them fail.

- [X] T002 [US6] `Feeder` in `crates/record/src/feeder.rs` takes its time from a value given at
  construction (research R5): real time in the product, unchanged; a simulated one where "now" is the
  frame's own time plus a fixed delay, the pacer is ticked before each frame and no timer thread runs
- [X] T003 [US6] Feature `test-support` in `crates/record/Cargo.toml`, turned on only by
  dev-dependencies (the crate's own and `app/Cargo.toml`'s): the simulated time, and in
  `crates/record/src/pipeline.rs` sources that are not live and block when full; check that
  `cargo build --workspace --release` builds without it
- [X] T004 [US6] Move `a_flash_and_a_beep_pushed_together_stay_together`,
  `a_flash_and_a_beep_stay_together_in_a_live_stream` and
  `thirty_seconds_of_1080p30_with_two_sources` in `crates/record/tests/pipeline.rs` to simulated time,
  with the same exact checks; a generous limit only stops a hung test
- [X] T005 [US6] The same for `a_tap_records_a_continuous_track_through_a_gap` in
  `app/src/features/inputs/io/tap.rs`
- [X] T006 [US6] One smoke test in real time in `crates/record/tests/pipeline.rs`: the file plays, has
  both tracks, is no longer than its source, and its times always go up; nothing else is checked
- [X] T007 [US6] Quickstart §2 on Windows, unattended (script in `scratch/`): 50 runs under load, then
  sound moved 50 ms in a scratch edit must fail; results in
  `specs/20261225-232827-reliability/measurements.md`
- [x] T059 [US6] The tests of `keep` in `app/src/features/live/router.rs` wait for the openings and the
  renewals they check, not for 50 or 250 ms (added 2026-12-26); results in the handoff

**Checkpoint**: a failing sync test now means a real fault.

## Phase 3: Known failures, first part (plan step 2; US3, P2)

**Goal**: an internal error leaves its cause in the log, and no known failure takes the app down.
**Independent test**: each failure forced by a test; the app's state and the log are right (SC-005,
with phases 7 and 8).

- [X] T008 [P] [US3] Panic hook in `app/src/log.rs`, set where the log is installed
  (`app/src/main.rs`): thread name, message, place and backtrace in the log file, then the default
  hook (FR-010); test with a panic in a named thread
- [X] T009 [P] [US3] `Server::start` in `crates/live/src/server.rs` returns `Result` instead of the two
  `expect`s, and frees the port on failure (server-limits rule 6); `app/src/features/live/io.rs`
  answers with `Refusal::Other`, "Live not started" (FR-011); update `crates/live/examples/probe.rs`
  and `crates/live/tests/server.rs`
- [X] T010 [US3] One helper, `set_option` in `crates/capture/src/option.rs` (the screen capture sets
  options too; research R8), that parses a property's value, and logs and skips an unknown property or value (element, property, value;
  FR-012); used at every `set_property_from_str` in `encoders.rs`, `pipeline.rs` and `screen.rs`; test with an
  unknown property and an unknown value
- [X] T011 [US3] The four `expect("the parts' lock")` in `crates/record/src/pipeline.rs` take the data
  as it is (FR-013); test with a poisoned lock

Results of T008 to T011 (each test fails without its fix): the handoff, "Done in the last session".

## Phase 4: The recording waits for a late frame (plan step 3; US2, P2)

**Goal**: a frame up to 100 ms late is in the file at its own time.
**Independent test**: 60 s at 60 fps with frames held back by up to 90 ms: 0 repeated, 0 lost.

- [x] T012 [US2] **Gate**: test with held-back video and on-time sound into `mp4mux`: the file keeps
  every frame and sound sample. Passed; in `crates/record/src/pipeline.rs`, past the feeder (research R4)
- [x] T013 [US2] `Pacer` in `crates/record/src/feeder.rs` gets `tolerance`, fixed when made: 100 ms for
  a file, 0 for the live; slot deadline = slot end + learned delay + 1 ms + tolerance. Tests: 90 ms
  late is kept, 150 ms late is repeated once, on-time frames wait for nothing, the live's deadlines
  are today's (FR-008, FR-009)
- [x] T014 [US2] Dropped: the file pipeline needs no added `min-latency` (T012, research R4)
- [x] T015 [US2] Tap depth given by the consumer, in place of `TAP_DEPTH` alone
  (`app/src/services/sources.rs`): 2 for the live, 100 ms of frames at the source's rate, 2 to 32, for
  a file; in `app/src/features/device_source/io.rs`, `app/src/features/screen_source/io.rs` and
  `io/sessions.rs`; kept when the hub reopens a session
- [x] T016 [US2] Stop in `crates/record/src/{feeder,pipeline}.rs`: marks the end time, waits at most
  100 ms for frames captured before it, fills the slots up to it, then ends the file; tests with a
  frame on its way and with one that never comes
- [x] T017 [US2] SC-003's test in `crates/record/tests/pipeline.rs` on simulated time: 60 s at 60 fps,
  frames held back up to 90 ms at random (fixed seed), 0 repeated and 0 lost

## Phase 5: A lost device comes back, video (plan step 4; US1, P1) 🎯 MVP

**Goal**: a device that breaks while listed returns by itself to the preview, a recording and a live.
**Independent test**: SC-001 with a simulated device and simulated time.

- [x] T018 [P] [US1] `app/src/core/backoff.rs`: pure `Backoff` (`failed_at`, `tries`, `limit`): 1 s
  after the failure, 2 s after the last try, then every 5 s, never before the last try ended; limit
  60 s for the preview, none for a recording or a live; **Try again** makes the next try now and does
  not move the limit (FR-001, FR-002); tests of reconnection rules 2 and 8
- [x] T019 [P] [US1] `crates/capture/src/{session,monitor}.rs`: the error thread waits for the
  device's `Removed` instead of sleeping, 1 s at most (FR-006); the error carries the moment of the
  failure and whether a first frame had come; tests with `Removed` before, during and after the wait
- [x] T020 [US1] `Hub` in `app/src/services/sources.rs`: reopen a device only if it is still lost, with
  all its taps, and say whether it is lost; No signal keeps its own `retry_signal`; test of rule 7
  (any sequence of events, never two openings at once; FR-007)
- [x] T021 [US1] Reconnection records in `app/src/features/device_source/logic.rs`, with their
  `next_wake` and their end as in data-model "Reconnection"; the open in `io.rs`; one log line for the
  start, each try and the end; tests of rules 1 and 3 to 6 in `logic/tests.rs`
  (FR-003, FR-005)
- [x] T022 [US1] The order of one try in `app/src/core/route.rs`: preview first, then `device_source`,
  and the preview's **Try again** while reconnecting as its own event; tests beside today's signal
  retry ones
- [x] T023 [US1] `Reconnecting(device)` in `app/src/features/preview/logic/machine.rs`, entered only
  from `Playing`: in use → **In use**; 60 s → failed; `Removed` at any moment → **Disconnected**;
  another device, another mode or Hide ends it; plays again when the device returns for a recording or
  a live, also after giving up. The 30 s rule after a wake stays
- [x] T024 [US1] The state shown: `app/src/features/view/{logic,ui}.rs`, `app/src/panels/source.rs` if
  it names device states, `app/ui/texts.slint`, `app/lang/pt-BR/LC_MESSAGES/capturax.po`,
  `app/ui/previews/state-message-preview.slint`. Texts of FR-025: "Reconnecting" / "Reconectando",
  the device's name, "Try again" / "Tentar novamente"
- [x] T025 [US1] `app/src/features/{recording,live}/logic.rs`: the last frame holds while the tries go
  on with no limit, the frames go on when the device returns, and the notice counts that time as
  source missing (FR-003); tests in both
- [x] T026 [US1] SC-001's test through the router (`app/src/core/route.rs`), simulated device and time:
  3 s of failure, 5 of 5, back within 6 s in the preview, a recording and a live; 10 minutes: back in
  the recording within 6 s, the preview failed at 60 s

**Checkpoint**: US1 works for video on both systems.

## Phase 6: A lost device comes back, Windows audio (plan step 5; US1, P1)

**Goal**: sound returns by itself after a reset. **Depends on** T018 and T024.
**Independent test**: a sample rate change and a Voicemeeter restart during a preview (SC-002).

- [X] T027 [US1] `AudioError::Reset` in `crates/platform/src/audio.rs` and
  `windows/audio/stream.rs`: a stream that was running is invalidated, its service stopped or its
  resources invalidated, with the endpoint still active; never returned by an open, where `InUse`
  stays (research R3); tests of the mapping
- [x] T028 [US1] Exclusive output in `crates/platform/src/windows/audio/stream.rs`: `Event::wait` says
  whether the device asked for sound; nothing is written when it did not, and 2 s of that is `Reset`
  (FR-017); tests of the decision
- [x] T029 [US1] `Reconnecting(name)` in `app/src/features/preview_audio/logic/controller.rs`: one
  `Backoff` per side with `ReopenInput` and `ReopenOutput`, neither side waiting for the other; same
  device, same chosen mode; in use → **Device in use**; 60 s → failed, or the default output for a
  chosen one, as today; with both waiting the card names the input (FR-004, FR-005);
  tests of each
- [x] T030 [US1] `app/src/features/inputs/logic/hub.rs`: a recording's and a live's inputs use
  `Backoff` with no limit in place of the fixed 2 s `RETRY`; adapt its tests to the new times
- [x] T031 [US1] The audio tag and card "Reconnecting" with **Try again** in
  `app/src/features/preview_audio/ui.rs`, `app/ui/texts.slint` and `capturax.po` (texts of T024)

## Phase 7: Encoders (plan step 6; US3, P2)

**Goal**: a passing failure does not cost the encoder until the app restarts.
**Independent test**: each kind of failure forced; what is offered after it is right.

- [x] T032 [US3] In `crates/record/src/encoders.rs`, a pure function that says whether a failure
  repeats (element missing, format refused, text naming an unsupported device, version or parameter);
  everything else is passing, an unknown text included. `RecordError::EncoderFailed` in `pipeline.rs`
  carries it, with one log line (encoder, kind, debug text); tests with NVENC's texts (research R6)
- [x] T033 [US3] The check in `crates/record/src/encoders.rs`: 10 s to open, then `CHECK_LIMIT` (1 s)
  to encode (FR-015); tests with an encoder that opens in 3 s and one that never opens; confirm that
  the panel opens at once while a check runs (research R6)
- [x] T034 [US3] `app/src/features/{recording,live}/logic.rs`: only a failure that repeats marks the
  encoder failed; a passing one fills `skip_once` (at most one encoder per output), used by the next
  **Try again** only and cleared by Start and Go live. `RetryRecording` and `RetryLive` become events
  of their own in `app/src/core/route.rs`; tests: Try again takes the next encoder, the next Start the
  first one, and every encoder failing gives the existing notice with nothing retried (FR-014)

## Phase 8: PipeWire not running at start (plan step 7; US3, P2)

**Goal**: sound works with no restart once the service is up. **Depends on** T031 (shared files).
**Independent test**: the app started with PipeWire stopped, then started.

- [x] T035 [US3] `crates/platform/src/linux/pipewire.rs`: a first connection that fails enters the 1 s
  retry, and the thread ends only if its loop cannot be made (FR-016); `AudioEvent::Connected(bool)` in
  `crates/platform/src/audio.rs`, also after a later loss
- [x] T036 [US3] `Unavailable` in `app/src/features/preview_audio/{logic/controller,ui}.rs`,
  `app/ui/texts.slint` and `capturax.po`: tag "Unavailable" / "Indisponível", card "Audio unavailable"
  / "Áudio indisponível" with "Waiting for PipeWire" / "Aguardando o PipeWire"; the normal states come
  back once connected; tests

## Phase 9: The live's server (plan step 8; US4, P2)

**Goal**: one hostile network cannot take the live from the others.
**Independent test**: the rules of [contracts/server-limits.md](contracts/server-limits.md) against
the running server, or on the pure limits where addresses are simulated. **Depends on** T009.

- [x] T037 [US4] Client key (IPv4 address, or IPv6 /64, with `::ffff:a.b.c.d` turned back into IPv4)
  for `Limits` in `crates/live/src/server.rs` and the wrong passwords in `crates/live/src/viewers.rs`;
  both tables hold 4,096, a full one drops the idle record unused the longest, and refuses (`503`) when
  all are in use (FR-018, FR-019); tests of rules 1 and 2
- [x] T038 [US4] Past 20 wrong passwords in the last minute from everyone, every answer to
  `POST /api/key` comes 2 s late, right or wrong, none refused, with no lock held (FR-020); tests of
  rules 3 and 4
- [x] T039 [US4] At most 2 `/live.mp4` per key in `crates/live/src/{viewers,server}.rs`; a third closes
  the oldest (FR-021); test, and today's tab handover tests stay green
- [x] T040 [US4] Connections in `crates/live/src/server.rs` (FR-022): above 112 of 128 only a valid key
  is served (`503` for others); above 96 a request's head has 1 s instead of 5 s; at 128 the connection
  waiting the longest with no request in progress is closed for the new one, `503` when there is none
- [x] T041 [US4] SC-006 in `crates/live/tests/server.rs`: with the table full, wrong passwords passing
  the limit and places nearly gone, a viewer from another network plays within 5 s and one already
  watching sees no gap (rule 5)

## Phase 10: True states (plan steps 9 and 10; US5, P3)

**Goal**: the app shows and does what is really happening.
**Independent test**: the regression pass steps that found each case, repeated.

- [x] T042 [P] [US5] `blocked_cameras()` in `crates/platform/src/camera.rs` and `linux/camera.rs`:
  capture nodes that exist but refuse this user, with their names (research R10); nodes without the
  capture capability left out; empty on Windows; tests on a folder of sample files
- [x] T043 [US5] `app/src/features/preview/{io,logic}.rs` and `logic/machine.rs`: **Blocked** naming the
  device when it is the wanted one or no other is listed, and it plays once allowed (FR-023); tests
- [x] T044 [US5] `auto_name()` in `app/src/features/preview_audio/logic/controller.rs` uses the
  disconnected input's name only when the choice is Auto (FR-023); test: `Auto (none)`
- [x] T045 [US5] `missing` in `app/src/features/device_source/logic.rs` is set from the hub's real state
  when a device is prepared, by one rule for the recording and the live (research R12); remove the two
  `#10c` notes and change the test that kept the old behavior
- [x] T046 [P] [US5] `suspended()` in `crates/platform/src/lib.rs`: Linux, `CLOCK_BOOTTIME` minus
  `CLOCK_MONOTONIC`, and logind's notices (`linux/sleep.rs`); Windows, `PowerRegisterSuspendResumeNotification` with
  `QueryInterruptTime` (`windows/sleep.rs`) (research R11); it only grows, and a paused app does not
  change it; tests
- [x] T047 [US5] The preview (`app/src/features/preview/logic.rs`, in place of `WAKE_GAP` and the wall
  clock) and the live (`app/src/features/live/{io,logic}.rs`, in place of the uptime check, 5 s kept)
  read sleep from `suspended()` as data; remove `Ctx.wall` and `platform::uptime` if nothing else uses
  them; tests: a paused loop is not a sleep, a real one is
- [X] T048 [US5] `crates/platform/src/windows/tray.rs`: icon and menu on a thread of their own, changes
  sent through one queue and applied after an open menu closes, clicks back as today's events; dropping
  it removes the icon before returning (FR-024); Linux does not change → research R11, "As built (T048)"

**Checkpoint**: every fix is in. Tell the maintainer before the foreground checks below.

## Phase 11: Final checks, Linux half (plan step 11)

Results of phases 11 and 12 go to `specs/20261225-232827-reliability/measurements.md`. The card stays
on the Windows PC; Linux uses a virtual camera and a virtual input.

- [x] T049 Quickstart §1 and §2 on the Linux PC (SC-008); results in [measurements.md](measurements.md)
- [x] T050 Quickstart §3 on the Linux PC, `main` at `566cb89` and the branch back to back: every median
  within 1 ms (SC-004); results in [measurements.md](measurements.md)
- [x] T051 Quickstart §4 on the Linux PC: rows 9 to 11, 13 and 14, then row 12 (the maintainer wakes the
  PC); clean up after; results in [measurements.md](measurements.md)

## Phase 12: Final checks, Windows half (plan step 12)

- [x] T052 Quickstart §2 on Windows again, on the finished code (SC-008); results in [measurements.md](measurements.md)
- [x] T053 Quickstart §3 on Windows, with the card and `Voicemeeter VAIO3 Input` (check first that the
  strip is routed to B3) (SC-004); results in
  [measurements.md](measurements.md)
- [x] T054 Quickstart §4 on Windows, the agent's rows in one announced block: 1 to 3, 5, 13 and 14
  (SC-002, SC-007, SC-009); results in [measurements.md](measurements.md)
- [x] T055 Quickstart §4 on Windows, the maintainer's rows in one block: 4, 6, 7 and 8; results in
  [measurements.md](measurements.md)

## Phase 13: Close (plan step 13)

- [x] T056 [P] `AGENTS.md` status, and #10c in `docs/roadmap.md` (table and section), staging only
  this spec's hunks
- [x] T057 Check every FR and SC against its test or measurement in `measurements.md`; list what could
  not be tested (modern standby, a real camera breaking while listed); update `handoff.md`; results in
  [measurements.md](measurements.md), "Every requirement"
- [x] T058 With the maintainer's go: push, open the pull request, CI green on both systems

## Dependencies

```text
T001 → Phase 2 (US6) → Phase 4 (US2)
              Phase 3 (US3) → Phase 9 (T009 before T037)
              Phase 5 (US1 video) → Phase 6 (US1 audio) → Phase 8 (shared texts and audio states)
              Phase 7 (US3 encoders): after T010 and T022 (same files)
              Phase 10 (US5): T045 after T021; T044 after T036; T043 and T047 after T023
All → Phases 11 → 12 → 13
```

- Within a phase, tasks run in order unless marked `[P]`.
- Phase 5 also needs T015 (the tap depth the hub keeps when it reopens).

## Parallel opportunities

- Phase 3: T008 and T009 together (app log; live server).
- Phase 5: T018 and T019 together (pure steps; capture crate).
- Phase 9 touches only `crates/live`: any time after T009, beside phases 4 to 8.
- Phase 10: T042 and T046 together (both in `crates/platform`, different files).

## Implementation strategy

1. Phase 2 first: it makes every later test result trustworthy.
2. The most valuable part alone is US1 (phases 5 and 6); US2, US3 and US4 each stand on their own.
3. The whole spec ships as one pull request; each phase leaves the app working and is a good point to
   start a new conversation, with the handoff up to date.
