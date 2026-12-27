# Feature Specification: Reliability

**Feature Branch**: `feat/20261225-232827-reliability`

**Created**: 2026-12-25

**Status**: Approved (2026-12-25)

**Input**: User description: "Reliability (see docs/roadmap.md #10c): the faults in our own code
found by the diagnosis of spec 20261221-204822-code-structure: sources that fail while listed reopen
by themselves (video and Windows audio), the recording's 100 ms frame tolerance, tests that do not
depend on the machine's speed, panics logged and no crash on known failures, encoders kept after
passing errors, the live server's per-/64 limits. No new feature."

## Context

The diagnosis of the code structure spec (2026-12-21) and its regression pass (2026-12-24 and 25)
found faults in our own code. Each one is a silent stop, a lost frame, a wrong state or a crash, and
none needs unusual hardware to happen. That spec kept them on purpose; this one fixes them, on top
of the new structure. The list is the roadmap's [#10c](../../docs/roadmap.md#10c-reliability); the
evidence and the sources are in that spec's
[research.md](../20261221-204822-code-structure/research.md) (R4, R6) and
[diagnosis/](../20261221-204822-code-structure/diagnosis/). Sources marked `[?]` there were cited
from memory and are opened in this spec's plan before anything relies on them.

What breaks only on other PCs, systems or networks is the next spec (#10d Compatibility).

## Clarifications

### Session 2026-12-21 (in the roadmap)

- Q: Which sources reopen by themselves? → A: Only one that had already played: not a first open,
  and not **In use**.
- Q: How often, and until when? → A: After about 1 s, then 2 s, then every 5 s. The preview shows
  **Reconnecting** with **Try again** and gives up after 60 s, back to the failed state; a recording
  or a live keeps trying while it runs.
- Q: May a file recording wait for a late frame? → A: Yes, up to 100 ms. The live and the preview
  keep their low delay.

### Session 2026-12-25 (in the roadmap)

- Q: Where do the regression pass's findings go (the Linux blocked state, the Auto audio row, the
  Windows tray menu), and the *missing* mark that only the live clears? → A: Here.
- Q: And the shorter wait for a request when the live's server is nearly full? → A: Here.

### Session 2026-12-25 (approval)

- Q: After a passing encoder failure, what does **Try again** do? → A: It uses the next encoder, for
  that attempt only; the next Start or Go live tries the first one again (FR-014).
- Q: What does the audio choice say on Linux with no sound service? → A: "Audio unavailable / Waiting
  for PipeWire" (FR-025).

### Session 2026-12-25 (plan approval)

- Q: Past 20 wrong passwords a minute from everyone, delay or refuse? → A: Delay: every password answer
  comes 2 s late, none is refused, so nobody can lock friends out (FR-020).

### Session 2026-12-26 (implementation)

- Q: The live's router renewal test failed once on Linux, as it waits a fixed time. Fix it here? → A:
  Yes: it waits for the renewal, not for a time (FR-026).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A source that fails comes back by itself (Priority: P1)

The user watches, records or streams a device, with its sound. The device's stream breaks while the
system still lists the device (a driver error), or its audio is reset (the sample rate changed in
the Sound settings, Voicemeeter or the audio service restarted). Today the picture stays on "Cannot
open", or the sound on "Device in use", until the user clicks **Try again**; a recording or a live
keeps the last frame until it ends. Now the app reopens the source by itself.

**Why this priority**: it hits the app's core use, and a recording can lose its picture for hours
with nobody noticing.

**Independent Test**: with a simulated device that breaks while listed, preview, record and stream
it; then, on Windows, change the output's sample rate and restart Voicemeeter during a preview.

**Acceptance Scenarios**:

1. **Given** a device plays in the preview, **When** its stream fails and the device stays listed,
   **Then** the preview shows **Reconnecting** with **Try again**, and the picture returns by itself,
   in the same mode, once the device works again.
2. **Given** the same failure lasts over 60 s, **When** the time passes, **Then** the preview stops
   trying and shows the failed state with **Try again**.
3. **Given** a recording or a live of that device, **When** its stream fails, **Then** the last frame
   holds, the app keeps trying for as long as the recording or the live runs, and the device's frames
   go on once it works.
4. **Given** the preview's sound plays on Windows, **When** the input or the output is reset while it
   stays connected, **Then** the sound returns by itself on the same device.
5. **Given** another app took the audio device for itself alone, **When** the app tries to reopen it,
   **Then** the audio choice shows **Device in use** with **Try again**, as today.
6. **Given** a device that never played since it was chosen, **When** it fails to open, **Then** it
   shows its state at once and the app does not retry, as today.
7. **Given** the open device is unplugged, **When** the system reports it gone, sooner or later than
   1 s after the error, **Then** the state is **disconnected**, and the device reopens when it
   returns.

---

### User Story 2 - A busy PC does not cost a recording its frames (Priority: P2)

The user records to a file while a game loads the PC. Short stalls make some frames arrive a few
hundredths of a second late. Today a frame about 10 ms late is replaced by a copy of the one before.
Now the recording waits for it.

**Why this priority**: every recording on a busy PC is affected, but each loss is small.

**Independent Test**: record a source whose frames are held back by up to 90 ms now and then, and
count repeated and lost frames in the file.

**Acceptance Scenarios**:

1. **Given** a file recording, **When** a frame arrives up to 100 ms late, **Then** it is in the file
   at its own time, with nothing repeated or lost.
2. **Given** a file recording, **When** a frame arrives later than that or never, **Then** the last
   frame is repeated and the file goes on, as today.
3. **Given** a live or a preview, **When** frames arrive late, **Then** their delay is the same as
   before this spec.
4. **Given** a recording is stopped, **When** the file is finished, **Then** it ends at the moment of
   Stop, its last frames included.

---

### User Story 3 - The app does not crash or lose a feature on a known failure (Priority: P2)

Something the app depends on fails: the live's server cannot start, the system lacks an encoder
option, the graphics card has no free encoding session, its driver is slow the first time, the sound
service is not up yet, an audio device stalls. The app says what happened or recovers, keeps
running, and writes the cause in its log.

**Why this priority**: rarer than the first two, but each costs the whole app, or a feature until the
next restart, and an internal failure leaves no trace to diagnose.

**Independent Test**: force each failure (automated where possible) and check the app's state, what
is still offered, and the log.

**Acceptance Scenarios**:

1. **Given** any part of the app stops by an internal error, **When** the log is opened, **Then** it
   names the part, the error and the place in the code.
2. **Given** the live's server cannot start, **When** the user presses Go live, **Then** the app says
   the live did not start and everything else goes on.
3. **Given** the system does not know an encoder option, **When** encoders are checked or used,
   **Then** the app logs it and goes on.
4. **Given** a hardware encoder fails at Start for a passing reason (all its sessions in use),
   **When** the user presses **Try again**, **Then** that attempt uses the next encoder; **and**
   later recordings and lives try the first one again, with no restart of the app.
5. **Given** a graphics driver that takes seconds to open the first time, **When** the app checks the
   encoders, **Then** a working one is offered.
6. **Given** Linux with the sound service not running when the app starts, **When** it comes up,
   **Then** the audio devices appear and the sound plays with no restart; until then the audio choice
   says why there is none.
7. **Given** an exclusive output on Windows that stops asking for sound for a moment, **When** it
   goes on, **Then** the sound goes on, with no failed state.

---

### User Story 4 - The live stays open to the user's friends (Priority: P2)

A live is reachable from the internet. Today one home connection with IPv6 has so many addresses that
it can fill the server's address list and lock new viewers out for 10 minutes, or try passwords with
no effective limit; one viewer's key can open many streams, each using the full upload. The limits
now count what they were meant to count.

**Why this priority**: it needs someone hostile with the link, but it then takes the live from
everyone (constitution V).

**Independent Test**: automated tests against the running server, with many addresses of one network,
many wrong passwords, many streams of one key, and nearly every connection taken.

**Acceptance Scenarios**:

1. **Given** one IPv6 network connecting from thousands of its addresses, **When** a friend elsewhere
   opens the link, **Then** the live plays.
2. **Given** wrong passwords sent from many addresses, **When** they pass the overall limit, **Then**
   every further try waits, and viewers already watching notice nothing.
3. **Given** a key already playing two streams, **When** it opens a third, **Then** the oldest closes.
4. **Given** connections with no key taking nearly every place, **When** an accepted viewer
   reconnects, **Then** the viewer gets in.

---

### User Story 5 - The states tell the truth (Priority: P3)

Four small cases where the app shows or does the wrong thing: on Linux, a device it may not open
reads as "No devices", and with the card gone the audio choice names another device's input; on
Windows, a tray menu left open freezes the app's own work and then restarts the preview; a device
that was missing is remembered differently by a recording and by a live.

**Why this priority**: none loses anything, and each has a way around.

**Independent Test**: the regression pass steps that found them (code structure measurements.md,
T048 and T053), repeated.

**Acceptance Scenarios**:

1. **Given** Linux and a capture device the user may not open, **When** the app lists or opens it,
   **Then** the preview shows the blocked state naming it, not **No devices**.
2. **Given** Linux with the card gone and the virtual camera chosen, **When** the Audio dropdown
   opens, **Then** the camera's Auto row reads `Auto (none)`.
3. **Given** a device plays on Windows, **When** the tray icon's menu stays open for 30 s, **Then**
   the preview, a recording, a live, their timers and the keys go on, and nothing reopens after it.
4. **Given** the PC slept, **When** it wakes, **Then** the preview reopens and a live ends with its
   notice, as today.
5. **Given** a device that went missing and came back, **When** a recording or a live prepares it
   again, **Then** both treat it as present; one still missing is missing for both.

---

### User Story 6 - The tests fail only for a real fault (Priority: P3)

The maintainer opens a pull request. Today a slow test machine makes four tests fail now and then,
and they are rerun by hand. Now their result depends on the code only.

**Why this priority**: no user sees it, but a test that fails by chance hides one that fails for a
reason.

**Independent Test**: run the four tests repeatedly on a PC with every processor kept busy.

**Acceptance Scenarios**:

1. **Given** a machine under full load, **When** the synchronization and audio gap tests run, **Then**
   they pass with the same exact checks as today (every frame, flash and beep in step).
2. **Given** a fault that shifts sound against picture, **When** they run, **Then** they fail.

### Edge Cases

- **Unplugged while reconnecting**: the disconnected rule wins; the device reopens on its return, with
  no time limit, as today.
- **Reopens, then fails again**: if it played, a new failure starts over (1 s, 2 s, 5 s, 60 s); a
  device that plays a moment and fails, again and again, is never retried faster than 1 s.
- **Reconnecting finds the device in use**: the preview shows **In use** and stops trying; a
  recording or a live keeps trying.
- **The preview gave up, a recording or a live still tries**: when the device returns for them, the
  preview shows it again too (one session per device).
- **The user chooses another device or mode, or hides the preview, while reconnecting**: the retries
  end and the choice applies.
- **No signal** (frames stop with no error) keeps its own state and rule (hardening FR-001 to FR-003).
- **After a wake**, the 30 s rule of the device preview's FR-014 stays.
- **Input and output reset together** (audio service restart): both return, without waiting for each
  other to be given up.
- **An exclusive device whose new sample rate refuses exclusive mode**: it plays shared and says so,
  as today.
- **Stop during a late frame's wait**: Stop does not wait for frames that never come beyond the
  100 ms.
- **Every encoder fails**: the existing notice; nothing is retried by itself.
- **An encoder that fails for good** (unsupported by the hardware) is left out for the run, as today.
- **The server's address list is full of addresses in use**: a new one is refused; only idle ones are
  dropped.
- **A viewer who hands the live to another tab** has two streams for a moment: allowed.
- **Many friends behind one IPv4 or one IPv6 network** still watch together within today's limits per
  address, which now apply per IPv6 network.

## Requirements *(mandatory)*

### Functional Requirements

**Sources that fail while listed (US1)**

- **FR-001**: A video device that had delivered frames and fails while it stays listed MUST be
  reopened by the app in the same mode, about 1 s after the failure, then 2 s, then every 5 s.
- **FR-002**: While it does, the preview MUST show **Reconnecting** with **Try again** (tries at
  once). After 60 s without success it MUST stop and show the failed state (device preview FR-019).
  The time the PC sleeps does not count: a failure from before a wake counts from the wake.
- **FR-003**: A recording or a live of the device MUST keep the last frame, keep trying at FR-001's
  pace for as long as it runs, and take the device's frames when they return (recording FR-013a);
  the recording's notice counts that time as source missing, as today.
- **FR-004**: A Windows audio input or output that had played and is invalidated while it stays active
  MUST be reopened the same way, on the same device and in the mode chosen for it. In the preview it
  follows FR-002, shown in the audio choice; an input of a recording or a live follows FR-003.
- **FR-005**: A device that never played since it was opened, or one another app holds, MUST NOT be
  retried in the preview: its state and **Try again** stay as today.
- **FR-006**: Whether a failed device is disconnected or failed MUST be decided by what the system
  reports about it, not by a fixed wait. A removal reported after the failure MUST still turn the
  state into disconnected.
- **FR-007**: One rule MUST decide retries for the preview, the recording and the live of the same
  device: they never reopen it twice at once.

**Recording (US2)**

- **FR-008**: A file recording MUST accept a frame that arrives up to 100 ms late, at its own time,
  before repeating the last one.
- **FR-009**: The live's delay and the preview's MUST NOT change.

**Known failures (US3)**

- **FR-010**: An internal error that ends any part of the app MUST be written to the log file with the
  part's name, the message and the place in the code. Nothing is sent anywhere (constitution V).
- **FR-011**: A live's server that cannot start MUST be reported as a live that did not start
  (direct link FR-033), with the app running.
- **FR-012**: An encoder or media option unknown to the system MUST be logged and skipped.
- **FR-013**: An internal error in one part of the audio MUST NOT bring down the others that share
  its data.
- **FR-014**: An encoder MUST be left out for the rest of the run only when its failure will repeat.
  After a passing failure, **Try again** MUST use the next encoder for that attempt only, and the
  next Start or Go live tries the first one again.
- **FR-015**: The time limit of the encoder check MUST start when the encoder is open. Opening has a
  longer limit of its own (10 s), so a stuck driver cannot hold the check for ever.
- **FR-016**: On Linux, a sound service that does not answer at start MUST be tried again like one
  lost later. While there is no connection, the audio choice MUST show it (FR-025).
- **FR-017**: On Windows, an exclusive output MUST be written only when it asks for sound. A stall of
  2 s counts as a failure and follows FR-004.

**The live's server (US4)**

- **FR-018**: Every limit per address (connections, requests, wrong passwords) MUST count an IPv6
  client by its network (/64), and an IPv4 client by its address.
- **FR-019**: A full address list MUST drop the idle entry unused the longest to take a new one.
- **FR-020**: Wrong passwords from all addresses together MUST have a limit: past 20 in a minute,
  every password try, right or wrong, is answered 2 s late, on top of the wait per address, until the
  rate falls. No try is refused for it, so nobody can lock friends out. Viewers already accepted are
  not affected.
- **FR-021**: One viewer key MUST play at most 2 streams; a third closes the oldest.
- **FR-022**: The last 16 of the 128 connections MUST be kept for requests with a valid key, and the
  time allowed for a request to arrive MUST drop from 5 s to 1 s when more than three quarters of the connections are
  taken.

**True states (US5)**

- **FR-023**: On Linux, a capture device that the user has no permission to open MUST show the blocked
  state (device preview FR-021), and an Auto audio row MUST never name an input that belongs to
  another device.
- **FR-024**: On Windows, the app's work MUST go on while the tray icon's menu is open. On both
  systems, only a real sleep and wake MUST be treated as one, never a pause of the app; and a device
  prepared again MUST be marked missing or present by its real state, by the same rule for a
  recording and a live.

**Texts**

- **FR-025**: The new texts MUST be these; every other state keeps its text:

  | Where | English | Portuguese (Brazil) |
  |---|---|---|
  | Preview: title / detail / action | Reconnecting / {} / Try again* | Reconectando / {} / Tentar novamente* |
  | Audio: tag, and its card | Reconnecting / {} / Try again* | Reconectando / {} / Tentar novamente* |
  | Audio, Linux: tag | Unavailable | Indisponível |
  | Audio, Linux: title / detail | Audio unavailable / Waiting for PipeWire | Áudio indisponível / Aguardando o PipeWire |

  `{}` is the device's name; * marks a text that already exists.

**Tests (US6)**

- **FR-026**: The recording's synchronization tests and the audio gap test (the four named in the
  roadmap) MUST give the same result at any machine speed, keeping their exact checks. One test in
  real time stays, checking only what holds on any machine. The tests of the live's router openings
  (`app/src/features/live/router.rs`) MUST wait for what they check, not for a fixed time.
- **FR-027**: Every fault fixed here MUST have an automated test that fails without the fix, where the
  fault can be simulated; the others are listed as manual checks in the plan.

### Key Entities

- **Reconnection**: per device, why its session was lost, whether it had played, the next try and,
  for the preview, when it gives up.
- **Encoder failure**: the encoder, and whether the failure will repeat (left out for the run) or may
  pass (skipped for one attempt).
- **Client record**: what the live's server remembers of an IPv4 address or an IPv6 network: open
  connections, request rate, wrong passwords, last use.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A simulated device that fails while listed for 3 s returns to the preview, to a
  recording and to a live within 6 s of working again, in 5 of 5 tries, with no click; one that fails
  for 10 minutes returns to a recording within 6 s, and leaves the preview in the failed state 60 s
  after the failure.
- **SC-002**: On Windows, after a sample rate change and after a Voicemeeter restart, the preview's
  sound returns by itself within 6 s of the device being usable, in 5 of 5 tries each.
- **SC-003**: A 60 s recording at 60 fps, with frames held back by up to 90 ms at random, has 0
  repeated and 0 lost frames.
- **SC-004**: The preview's latency does not change: the median of frame ready → presented and of the
  sound's waiting time stay within 1 ms of the build before this spec, on both systems, also while
  recording. The live's encoded frame delay stays within 1 ms too.
- **SC-005**: None of the forced failures of US3 closes the app, and each leaves its cause in the log.
- **SC-006**: With 10,000 addresses of one IPv6 network against the server, a viewer from another
  network starts playing within 5 s; that network gets no more connections or free password tries than
  one IPv4 address.
- **SC-007**: With the tray menu open for 30 s, the preview does not reopen, and a recording made
  meanwhile has no gap.
- **SC-008**: The tests of FR-026 pass 50 of 50 runs with every processor kept busy.
- **SC-009**: Everything else behaves as before: the automated tests pass on both systems, and the
  earlier specs' manual checks of the parts changed here give the same results.

## Assumptions

- The failed state's text is today's "Cannot open {device}" (the roadmap calls it "Could not open").
- The audio choice gives up after the same 60 s as the preview's picture; the two are independent.
- The numbers in FR-015, FR-017 and FR-020 to FR-022 that the roadmap does not give (2 s, 20 a minute,
  three quarters, 1 s, closing the oldest stream) come from the diagnosis; the 10 s and the 16 places
  come from the plan. A change to any of them updates this spec first.
- A camera that breaks while listed cannot be forced at will on real hardware (it was seen once, by
  chance): simulated devices carry US1's video, on both systems.
- The capture card stays on the Windows PC, and nothing here needs it on Linux: a virtual camera
  serves there. No signal and unplug checks use the C920.
- A PC with PulseAudio only has no PipeWire sound to wait for: what it shows beyond FR-016's state
  is #10d's.

## Out of Scope

- What fails only on other PCs, systems or networks (#10d Compatibility), PulseAudio-only Linux, wide
  screens, Intel and second-GPU encoders and router behavior included.
- Findings rated "nice" that no spec holds (code structure research.md, end of R6).
- A message to the user about an internal error, or sending it anywhere: the log only.
- Taking a device back by itself once another app frees it, in the preview.
