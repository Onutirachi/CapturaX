# Measurements: Reliability

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## Tests on simulated time (T007, FR-026, SC-008; 2026-12-26, code of T006)

The four tests are the two flash and beep ones, the thirty seconds of 1080p30, and the audio gap one.

| Check | Windows (32 logical processors) |
|---|---|
| 50 runs of the four, one busy process per logical processor | 50 of 50 (200 tests passed, 0 failed), 147 s; the runs went in 5 series side by side, so the load was above the one asked |
| Sound moved 50 ms (scratch edit in `push_samples`) | the four fail: beep at +50.0 ms with the flash at +0.0 ms, in the file and in the live; the thirty seconds' sound ends at 30.050 s; the gap starts at 1060 ms |
| Time of the record crate's three, alone | 5.5 s (the thirty seconds alone took over 30 s before) |

Two checks got stricter, as their old margins (100 and 250 ms) let a 50 ms shift through: on simulated
time every track of the thirty seconds ends within one AAC packet (21 ms) of 30 s, with 900 frames, 0
repeated and 0 dropped; and the gap's edges are at their own times (1000 to 1030 ms, 1970 to 2010 ms).

The Linux half (T049, 2026-12-26, code of T048, 8 logical processors), run the same way:

| Check | Linux |
|---|---|
| 50 runs of the four, one busy process per logical processor | 50 of 50 (200 tests passed, 0 failed), 319 s, also in 5 series side by side |
| Sound moved 50 ms (the same scratch edit) | the four fail, with the same numbers as on Windows |

Windows again on the finished code (T052, 2026-12-26, code of T048), run the same way:

| Check | Windows |
|---|---|
| 50 runs of the four, one busy process per logical processor | 50 of 50 (200 tests passed, 0 failed), 165 s; the build of the scratch edit ran during part of it, so the load was higher still |
| Sound moved 50 ms (the same scratch edit) | the four fail, with the same numbers as before |

## Tray menu open (SC-007)

Quickstart step 5, Windows, 2026-12-26, T048's release build, the C920 at 1080p (15 fps in the room's
light), a preview and a 30 fps recording of it, the real tray menu open.

| Check | Result |
|---|---|
| Menu open for 30.0 s | open all the time; the main window's slowest answer 1 ms; the preview never left Playing |
| The file, 34.1 s | video step 33.3 ms, sound step 21.3 ms, first to last: no gap |
| Record key with the menu still open | the recording stopped and was saved at once; the menu kept **Parar gravação**, and showed **Gravar** when opened again |
| `WM_CANCELMODE` on the open menu | closed |
| **Sair** clicked in the menu | the app quit, exit code 0, in 1.2 s |

A first run did not count for the 30 s: a click of the maintainer closed the menu.

## Latency (SC-004)

### Linux half (T050, quickstart step 3, 2026-12-26)

RTX 3050, CachyOS, release builds of `566cb89` (`main`) and `1192709` (the branch), interleaved, 60 s
counted per run, three runs each. A virtual camera at 1920x1080 YUY2, a virtual input playing a tone,
a null sink as the output, presentation Lowest latency. Each cell: the medians of the three runs, in ms.

| Number | Scenario | `main` | Branch | Result |
|---|---|---|---|---|
| Frame ready → presented (`ready_ms`) | preview alone | 1.0, 1.0, 1.0 | 1.0, 1.0, 1.0 | pass |
| | with a recording | 1.3, 1.3, 1.3 | 1.2, 1.3, 1.3 | pass |
| | with a live | 1.1, 1.1, 1.1 | 1.1, 1.1, 1.1 | pass |
| The sound's waiting time (`wait_ms`) | all three | 4.8 in all 9 | 4.8 in all 9 | pass |
| The live's encoded frame delay | with a live | 112.0, 112.2, 112.5 | 112.1, 111.9, 112.6 | pass |

Every frame received was presented, with no sound gap, in all 18 runs.

- The app logs no encoded frame delay, so it is measured from outside: the virtual camera writes the PC's
  time into each frame, a headless viewer on the same PC notes when each part of `/live.mp4` arrives, and
  the delay is that time minus the one in the part's last frame (521 parts per run). It includes the
  virtual camera, the 100 ms parts and the wait for their sound, the same in both builds; it is not the
  delay a viewer sees. Over every frame of each part: 154.3 to 154.5 on `main`, 154.2 to 154.8 on the branch.
- The camera runs at 59.9 fps against the live's 60, so each run meets every phase between the two.
- Both builds share one `target/` on that PC, and cargo then reused `main`'s crates in the branch (it did
  not compile): touch the sources of each before its build. The measured builds were made so.

Scripts and logs: `scratch/t050/` (`run.sh`, `cam.py`, `viewer.py`, `analyze.py`), not in git.

### Windows half (T053, quickstart step 3, 2026-12-26)

RTX 5070 Ti, release builds of `566cb89` (`main`) and `a35f6fb` (the branch), interleaved, 60 s counted per
run, three runs each. The capture card at 1920x1080@60 with a video on the PS5, its sound on
`Voicemeeter VAIO3 Input` (exclusive, 2 ms; the strip routed to B3), presentation Lowest latency. Each cell:
the medians of the three runs, in ms.

| Number | Scenario | `main` | Branch | Result |
|---|---|---|---|---|
| Frame ready → presented (`ready_ms`) | preview alone | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | pass |
| | with a recording | 0.9, 0.9, 0.9 | 0.9, 0.9, 0.9 | pass |
| | with a live | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | pass |
| The sound's waiting time (`wait_ms`) | preview alone | 10.1, 9.5, 9.2 | 9.3, 10.1, 10.1 | pass (medians 9.5 and 10.1) |
| | with a recording | 10.0, 8.4, 10.1 | 9.2, 10.1, 8.2 | pass (10.0 and 9.2) |
| | with a live | 10.1, 10.1, 9.5 | 10.0, 8.8, 9.8 | pass (10.1 and 9.8) |
| The live's encoded frame delay, out of the muxer | the live's pipeline alone (below) | 104.2, 104.2, 104.4 | 104.2, 104.3, 104.1 | pass |
| The same, read by a viewer on the PC | the live's pipeline alone (below) | 105.1, 105.4, 104.9 | 104.3, 104.4, 104.2 | pass |

No sound gap and no warning in the 18 runs; frames received and presented are equal or one apart.

- The sound's wait moves between 8.1 and 10.1 ms from second to second in both builds, so one run's
  median can be anywhere between them. Over all nine runs the mean is 9.34 on `main` and 9.31 on the branch.
- **The live's delay in the app could not decide 1 ms.** Measured as on Linux (the time in the picture, a
  headless viewer; the live's source was a screen, as the PC's time cannot be put in the PS5's picture):
  132.9, 130.1, 118.8 on `main`, 125.6, 131.9, 134.1 on the branch. The median of the branch is 1.8 above, but
  `main` alone spreads over 14 ms. Within a run the delay holds; the likely cause is each start's own
  alignment with the capture's 60 fps and with the card's 10 ms sound packets, kept to the end (parts
  arrive in steps of about 10 ms).
- So it was measured with the real recorder (NVENC, the live's settings) and server of each build, without
  the app: generated 1080p frames at 59.9 fps against the live's 60 and sound in 10.1 ms packets, which
  meet every alignment in the 10 s counted. The delay is when a 100 ms part is out, minus the media time of
  its end. Runs of one build agree within 0.2 ms, and input made 2 ms late on purpose showed as 2.0 to 2.1 ms.
  Not covered by it: screen frames in GPU memory (these were in system memory).
- Before the runs the card was stuck after the PC's sleep: listed, with sound, and no picture ("Internal data
  stream error"), the same on `main` and in `gst-launch-1.0` without the app. Restarting the card's device was
  not enough; turning its own USB controller off and on was. The app showed the failed state and logged the
  cause: a real device that breaks while listed, which part 4 calls impossible to force.

Scripts and logs: `scratch/t053/` (`run.py`, `analyze.py`, `lab/`, `stuck-card/`), not in git.

## By hand, Linux (T051, quickstart step 4, 2026-12-26)

CachyOS, KDE Wayland, the release build of `1192709` (only documents changed since), a virtual camera at
1280x720 60 fps, a virtual input playing a tone and a virtual output.

| Row | Check | Result |
|---|---|---|
| 9 | camera with `chmod 000` at the start, then allowed | **Blocked** naming it; plays 2.7 s after being allowed |
| 10 | PipeWire stopped at the start, then started | the picture plays, the audio choice says **Unavailable**; sound and devices 0.8 s after the start command, no restart |
| 11 | PipeWire restarted 3 times during a preview, in each of two runs | sound back every time, 0.4 to 1.1 s after the loss in the run timed; no silence in the 1.5 s recorded from 2.5 s after each |
| 12 | sleep and wake | passed in T047's session |
| 13 | texts of FR-025, Portuguese with the dark theme and English with the light one | as the table: the preview's Reconnecting, and Unavailable in the tag and the card. The audio's **Reconnecting** is Windows' only (FR-004): row 13 there |
| 14 | audio states | No paired audio, Disconnected and back, output fallback and back: as before |
| | tray | close hides, a second start and a click show it, the menu records and stops, **Quit** exits with code 0 |
| | encoders | NVENC and Software: 60 fps files of 6.3 s, two sound tracks, with the tone |
| | viewer page | wrong password refused, right one plays in 0.3 s, "Transmissão encerrada" at the end |
| | tab handover | the second tab plays with no password, the first says "Aberta em outra aba", **Assistir aqui** takes it back; 1 viewer all along |

- The preview's Reconnecting was forced by a library loaded with the app that makes the camera's reads
  fail: tries at 1, 3 and 8 s, and it played at the first one after the reads worked again.
- A sound stream destroyed from outside (`pw-cli destroy`) shows **Failed** with **Try again**, as before
  this spec: FR-004 is for Windows, and no normal use was found that does it.
- A second start stays open until its message "already open" is closed: the app shell's contract, unchanged.

Scripts and screenshots: `scratch/t051/` (`go.sh <script>` runs one there), not in git.

## By hand, Windows, the agent's rows (T054, quickstart step 4, 2026-12-26)

The release build of `a35f6fb` (only documents changed since), the capture card at 1920x1080@60 with a game on
the PS5, sound on `Voicemeeter VAIO3 Input` (exclusive, 2 ms), recorded from B3.

| Row | Check | Result |
|---|---|---|
| 1 | the output's rate changed 5 times, in each of two runs | sound back by itself 10 of 10, 2.0 s after the change (Windows takes 1 s of it to change the rate); **Reconnecting** meanwhile |
| 2 | Voicemeeter's engine restarted 5 times, and twice more | sound back by itself every time, after 1.0 to 1.2 s of silence; Windows reports no loss, so the app shows no state |
| 3 | another program takes the output alone, then frees it | chosen output: plays on the default one, as before. Default output: **Device in use** 1.1 s later; **Try again** plays at once after it is freed |
| 5 | tray menu open for 30.0 s, preview and 60 fps recording | nothing reopened, slowest window answer 1 ms; file of 34.1 s with every video step 16.7 ms and sound step 21.3 ms: no gap |
| 13 | the audio's **Reconnecting**, tag and card, Portuguese with the dark theme and English with the light one | as FR-025's table |
| 14 | audio states | missing input: Disconnected; missing output: plays on the default, with its notice (ids that do not exist, in the settings; nothing was unplugged) |
| | tray | close hides, a second start shows the window and exits with 0, the menu follows the recording, **Quit** exits with code 0 |
| | encoders | NVENC H.264, HEVC and AV1, and Software H.264: 5 s files at 60 fps with no gap, no warning |
| | viewer page | wrong password refused, right one plays in 0.3 s, "Transmissão encerrada" at the end |
| | tab handover | the second tab plays with no password, the first says "Aberta em outra aba", **Assistir aqui** takes it back |

- **A 2 ms hole after row 1's return, from outside the app.** In the 4 recordings of the 5 whose start could
  be read, B3 has 2.0 ms of pure silence 4 to 9 ms after the sound returns, at a low level (0.001 to 0.003).
  GStreamer's `wasapisink` alone, exclusive on the same output, has the same hole in 3 of 3 starts, so nothing
  compensates for it. The app's own first start did not show it (3 of 3, `main` and branch); not explained,
  perhaps as it falls while the start is still silent. Not listened to.
- Row 2's recordings have an 8 ms hole every 30 ms after the restart in 6 of the 7. It is the recorder: one opened
  after the restart, side by side with it, has none (2 of 2).
- The preview's **Reconnecting** was not forced on Windows: seen on Linux (T051), and the same interface code.

Scripts, logs and pictures: `scratch/t054/`, not in git.

## By hand, Windows, the maintainer's rows (T055, quickstart step 4, 2026-12-26)

The same builds and card as T054, sound on `Voicemeeter VAIO3 Input` (exclusive, 2 ms). The load of rows 4 and 8 is
synthetic, not a game: a heavy shader without a window (GPU at 95 %) and 24 of the 32 processors busy (91 % in
all). It does not present to a screen, as a game would.

| Row | Check | Result |
|---|---|---|
| 1 | four rate changes, listened to | clean every time, no click: T054's 2 ms hole is not heard |
| 4 | exclusive output, 10 min under load | always Playing, no warning, 0 ms of gaps and drops after the first 3 s; the maintainer heard no noise |
| 6 | sleep with a preview of the card | the card gives no picture after a sleep, without the app either (known); the app tries for 30 s, then shows the failed state with **Try again**, as specified |
| 6 | sleep with a live and a preview of the C920, after the fix below | the live ends with "Transmissão encerrada · O PC entrou em suspensão"; the preview plays again by itself 4.7 s after the wake |
| 7 | the C920 unplugged and back, 3 times | **disconnected** each time, then plays by itself 0.42 to 0.44 s after Windows lists it, sound included |
| 8 | recordings of the card at 1080p60 under load, against `main` | passes, with the note below |

**Row 6 found a defect, fixed here.** The first time, the preview showed the failed state 0.1 s after the wake,
with no try. The live still held the session that failed as the PC fell asleep; the preview joined it at the wake, and
its 60 s counted from that failure, the 72 s asleep included. Now a failure from before a wake counts from the wake
(FR-002, contracts/reconnection.md rule 9; `the_time_asleep_is_not_time_spent_trying` fails without it). On the real
PC, the same case: one try, playing 0.5 s after the failure was told. Windows 1658 tests passed, none failed.

Rows 4, 7 and 8 ran on the build before this fix, which only acts after a wake.

A sleep that only turned the displays off came from Logitech G HUB's agent, stuck while closing (an away mode request,
`powercfg /requests` as administrator), as in the direct link spec. It starts again by itself: check it before a sleep.

**Row 8.** 59.94 into 60 repeats about 7 frames in 2 min by itself.

| Run | `main` | branch |
|---|---|---|
| 2 min each (order main, branch, branch, main), first 5 s left out | 6 and 7 | 18 and 19 |
| 50 s each, window not focused, 40 s counted | 4 and 3 | 4 and 4 |
| 50 s, window focused, 40 s counted | | 3 |

- The first run was not even: the branch's window lost the focus 9 s after its start, `main`'s two kept it. 18 and
  19 did not come back in the second run.
- The pacing rules of both builds on the same simulated frames (24 runs of 120 s, late arrivals and late stamps):
  the branch never repeats more. Late arrivals: `main` 13 to 26, branch 7. Late stamps: the same in both. So the
  extra repeats came from the frames' own times, whose code this spec did not change.
- Without the focus and under load, frames come irregularly in both builds (gaps above 20 ms) and the present waits
  longer: up to 26.7 ms in `main` over 9 min, 25.7 ms in the branch. It was there before this spec. Why is not
  proven.
- 4K60 was not tested: nothing here gives it.

Scripts and logs: `scratch/t055/`, not in git.

## Every requirement (T057, 2026-12-26)

Tests are named by their file; "hand" is a row of quickstart part 4, above. Where a fix
can be simulated, its test fails without it (FR-027): per task in [handoff-history.md](handoff-history.md), and
below for the tasks that had no record.

| Requirement | Covered by |
|---|---|
| FR-001, FR-002, FR-003, FR-005, FR-007 | `core/backoff.rs`, `device_source/logic/tests.rs`, `core/route.rs`, `services/sources.rs`, `preview/logic/machine.rs`, `recording/logic.rs`, `live/logic.rs`; hand, Linux: the preview with reads made to fail; hand 6 (the time asleep) |
| FR-004 | `preview_audio/logic/controller.rs`, `inputs/logic/hub.rs`, `windows/audio/stream.rs`; hand 1 to 3. Inputs of a recording or a live: tests only |
| FR-006 | `capture/src/{monitor,session}.rs`; hand 7 |
| FR-008, FR-009 | `record/src/feeder.rs`, `record/src/pipeline.rs`, `record/tests/pipeline.rs`; the latency (SC-004); hand 8 |
| FR-010 | `app/src/log.rs` |
| FR-011 | `live/src/server.rs`, `live/logic.rs` |
| FR-012 | `capture/src/option.rs` |
| FR-013 | `record/src/pipeline.rs` |
| FR-014 | `record/src/encoders.rs`, `recording/logic.rs`, `live/logic.rs` |
| FR-015 | `record/src/encoders.rs` |
| FR-016 | `platform/tests/pipewire_connection.rs`, `preview_audio/logic/controller.rs`; hand 10 and 11 |
| FR-017 | `windows/audio/stream.rs`; hand 4 |
| FR-018, FR-019 | `live/src/{clients,server,viewers}.rs` |
| FR-020 to FR-022 | `live/src/{server,viewers}.rs`, `live/tests/server.rs`; hand 14 (tab handover) |
| FR-023 | `linux/camera.rs`, `preview/logic/machine.rs`, `preview_audio/logic/controller.rs`; hand 9 |
| FR-024 | `windows/tray.rs`, `platform/src/sleep.rs`, `windows/sleep.rs`, `linux/sleep.rs`, `preview/logic/tests.rs`, `live/logic.rs`, `device_source/logic/tests.rs`, `core/route.rs`; hand 5, 6 and 12 |
| FR-025 | hand 13 |
| FR-026 | the tests under load, above; `live/router.rs` |
| FR-027 | the tasks' results, and "Tests without their fix" below |

| Criterion | Result |
|---|---|
| SC-001 | pass, simulated device and time: 5 of 5 after 3 s, in the preview, a recording and a live, 5.8 s at most; after 10 minutes the recording is back within 6 s and the preview failed at 60 s (`core/route.rs`) |
| SC-002 | pass: 10 of 10 rate changes and 7 of 7 engine restarts, at most 2.0 s |
| SC-003 | pass, simulated time: 3600 frames, 0 repeated, 0 lost, read back from the file (`record/tests/pipeline.rs`) |
| SC-004 | pass on both systems. On Windows the live's delay was measured with the recorder and server alone, not in the app (above) |
| SC-005 | pass by parts: each failure forced in a test or by hand, none ends its part of the app. That the log gets the cause is tested for a panic, seen by hand for the devices, and read in the code for the server, the options, the encoders, PipeWire and the output's stall |
| SC-006 | pass by parts: 10,000 addresses of one /64 are one client, with one client's connections and password tries (`live/src/{server,viewers}.rs`, on the limits alone); on a running server under attack from 4,200 IPv4 addresses a friend plays in about 3.1 s (`live/tests/server.rs`). Not run together: a PC has one IPv6 loopback address |
| SC-007 | pass: 30.0 s, twice, no gap |
| SC-008 | pass: 50 of 50 on Windows (twice) and on Linux |
| SC-009 | pass: Windows 1659 tests, Linux 1635, none failed (1512 and 1493 at the baseline); hand 14 on both systems |

### Tests without their fix

T015, T016, T019, T027 to T030 and T032 had no such run written down. Each fix was broken and its tests run: seven
failed as they should. T019's did not: its simulated device was not in the system's list either, so the
answer was right by chance. The decision is now a function of its own (`still_listed`, `capture/src/session.rs`,
no change in behavior), and `a_reported_removal_wins_over_a_list_that_still_has_the_device` fails with the old
fixed wait. Folded into T019's commit.

### Not tested

- **A PC with modern standby**: none here. Reports about its sleep notices differ (research R11, "As built (T046)").
- **A real camera that breaks while listed and works again by itself**: it cannot be forced. Simulated in the
  tests; on Linux a real session with its reads made to fail. The card stuck after a sleep breaks in this way, but
  does not recover without its controller being restarted.
- **4K60**: nothing here gives it. Hand 8 ran at 1080p60.
- **A game as the load**: hand 4 and 8 used a synthetic one, which does not present to a screen.
- **An encoder with all its sessions in use, a stuck or slow graphics driver, a real 2 s stall of an exclusive
  output**: simulated in tests only.
- **An exclusive output on real hardware**: only Voicemeeter's virtual one was used; the G533 was in use.
- **A hostile IPv6 network against the running server**: see SC-006.

### A test that still fails by chance

`fed_pictures_are_scaled_with_bars_and_follow_a_new_size` (`capture/src/screen.rs`), with 8 copies side by side: 8 of
48 runs failed on the branch and 9 of 48 on `main` at `566cb89`. The first frame is sometimes the black background,
without the picture. It is older than this spec and not one of FR-026's tests; the cause was not looked for.

### Known limits

- With two hardware encoders that both fail in passing, **Try again** goes from one to the other and never
  reaches Software: at most one is skipped (data-model, "Encoder failure").
- A device that takes over 1 s to give its first frame can pass SC-001's 6 s when it works again just after a try.
- The server's full table and the cameras allowed while another plays: [handoff.md](handoff.md), "Known limit".
