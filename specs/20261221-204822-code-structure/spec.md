# Feature Specification: Code Structure

**Feature Branch**: `feat/20261221-204822-code-structure`

**Created**: 2026-12-21

**Status**: Approved (2026-12-22)

**Input**: User description: "Code structure (see docs/roadmap.md #10b): a diagnosis of the code
built so far, then App as a thin router and each feature owning its state through
handle(event) -> Vec<Command>, pure and tested; no duplicates, workarounds or dead code; each
technique in use compared with similar open source programs and the systems' APIs. No new feature.
Maintainer decision 2026-12-21: this spec is the structure only; the fragile-code fixes and the
compatibility findings go to two new specs."

## Context

Other people will soon run CapturaX on their own PCs and networks, so its code has to be easy to
change without breaking something else. On 2026-12-21 the whole code base was read in six areas
([diagnosis/](diagnosis/), summed up in [research.md](research.md)):

- **The app's center is one large object.** `App` holds 81 fields and about 10,700 lines of code
  spread over 14 files; one event type has 52 kinds, handled in one 376-line block. Preview,
  recording, live, screens, panels, tray, window and notices all read and write each other's
  state there. That code takes most of the app's decisions and has 8 tests, against about 380 in
  the modules that already keep their own state.
- **Some modules already follow the target shape** (preview, preview audio, recording, live): they
  take an event and return the commands to run, with no input or output of their own. The others
  each do it differently (different names, signatures and return types; some do their own input
  and output).
- **The same thing is written twice** in several places: the recording's and the live's device
  source, the Record and Stream panels' audio and quality code, two mechanisms that keep the
  screens on, three copies of one helper, two event loops.
- **Little is dead**: four stale lint exceptions, two unused theme values, many items visible
  beyond the crate that uses them.
- **The techniques in use** (capture, audio, encoding, the live's server and page, the platform
  code) do what earlier specs' research decided; the gaps found are faults or other-PC problems,
  which the maintainer sent to two new specs (roadmap #10c Reliability, #10d Compatibility).

This spec changes how the code is organized, not what the app does. Every behavior stays as it is
today, faults included: fixing them is #10c's work, on top of this structure.

## Clarifications

### Session 2026-12-21

- Q: What goes into this spec? → A: The structure only. The faults in our own code (the two bugs
  the roadmap listed for this spec, the same fault in Windows audio, tests that depend on the
  machine's speed, unlogged panics, short fixed waits, the live server's limits) go to a new spec,
  Reliability (#10c); the problems on other PCs and networks go to another, Compatibility (#10d).
  The diagnosis and the technique review stay here, as their source.
- Q: (For #10c, written in the roadmap) A device that fails while it stays listed → reopens by
  itself only if it had played; **Reconnecting** with **Try again**, 1 s, 2 s, then every 5 s; the
  preview gives up after 60 s; a recording or a live keeps trying. A file recording waits up to
  100 ms for a late frame.

### Session 2026-12-22

- Q: Preview latency check? → A: Glass-to-glass on both systems, as SC-002 says (quick to do),
  not only the app's internal frame timing.
- Q: Regression pass size? → A: Complete on both systems, every earlier story (SC-001), not a
  reduced Linux or Windows half.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Everything works as before (Priority: P1)

The user previews the capture card and the webcam, hears them, takes screenshots, records a device,
a screen or a window with app sound, streams by link, uses the hotkeys and the tray, changes
settings and themes, on Windows and on Linux. Nothing looks, sounds or behaves differently, and the
preview is not slower.

**Why this priority**: the work is only worth doing if users lose nothing; a structural change that
breaks a feature is worse than no change.

**Independent Test**: the acceptance steps of the earlier specs' user stories, grouped into one
regression pass per system, plus the preview latency measured before and after on the same PC.

**Acceptance Scenarios**:

1. **Given** the code before and after this spec, **When** every automated test of the project
   runs, **Then** all of them pass, none removed or weakened except where a test moves with the
   code it covers.
2. **Given** the regression pass (one per system), **When** each earlier story is replayed,
   **Then** each gives the same result as on `main` before this spec, faults included.
3. **Given** the capture card at 1080p60 on each system, **When** the preview latency is measured
   with the project's glass-to-glass method before and after, **Then** the median does not grow by
   more than 2 ms.
4. **Given** a recording and a live running together with the preview, **When** they run for 10
   minutes, **Then** their files, viewers and the preview behave as on `main` (same frame and drop
   counts within the run-to-run variation measured on `main`).

---

### User Story 2 - Each feature owns its state and decisions (Priority: P1)

A contributor (or an agent starting from a fresh context) changes how the recording behaves. They
find everything the recording decides in one place, with its own state, its own events and the
commands it asks for; they test the change without a device, a window or a network; and they do not
need to read the preview, the live or the panels to know they did not break them.

**Why this priority**: this is the outcome the maintainer asked for; it is what makes the later
fixes (#10c, #10d) and every new spec cheaper and safer.

**Independent Test**: for each feature, read its module alone and run its tests alone; check that
`App` keeps no feature's state and takes no feature's decision.

**Acceptance Scenarios**:

1. **Given** any feature of the app (the list in FR-002), **When** its module is read, **Then** it
   holds all of that feature's state and decisions, and another feature reaches them only by
   sending it an event or reading a published fact, never by changing its fields.
2. **Given** a feature's decision logic, **When** its tests run, **Then** they run without a
   device, a window, a network, a thread or the real clock, and each kind of event it accepts is
   covered by at least one test.
3. **Given** the app's central object, **When** it is read, **Then** it only receives inputs,
   hands them to the feature they belong to, runs the commands the features return, and keeps
   the handles to the window, the threads and the system resources; it holds no feature's state.
4. **Given** a decision that today lives in the central object (for example when the info
   bubbles appear, whether a screenshot can be taken during a recording, the live's link
   gathering, the screen-and-window source waiting), **When** this spec is done, **Then** it lives
   in its feature and has tests.

---

### User Story 3 - One way to do each thing (Priority: P2)

A contributor fixes how a device source waits for its first frame. They fix it once, and the
recording and the live both get it. They add a feature and follow the same pattern every other
feature uses, without choosing between five styles.

**Why this priority**: duplicates already drift apart (the live resets a "missing" flag that the
recording does not), and each style a contributor must learn is a chance to get it wrong.

**Independent Test**: search the code for the duplicates the diagnosis listed; compare every
feature's contract.

**Acceptance Scenarios**:

1. **Given** the duplicates listed in research.md (device source, panel audio and quality, the two
   screen-on mechanisms, event loops, helpers written more than once, record and stream stats),
   **When** this spec is done, **Then** each exists once and serves every consumer.
2. **Given** every feature, **When** their contracts are compared, **Then** all take an event with
   the same context (the time, the settings, the published facts) and return a list of commands,
   with the same names for the same ideas.
3. **Given** a feature that needs to save a setting, change the interface, talk to another feature
   or wake up later, **When** it does so, **Then** it does it the same way as every other feature
   (a command, a published fact, its next wake time).

---

### User Story 4 - The structure stays clean by itself (Priority: P2)

Months later someone adds code that writes a feature's decision straight into the central object,
calls the window or the system from a feature's decision logic, or leaves an unused function behind.
The project's checks fail and say why, as the existing language-file and platform-boundary tests
already do.

**Why this priority**: without a check, the structure erodes with the first hurried change.

**Independent Test**: add a forbidden use on purpose in a scratch change and see the check fail.

**Acceptance Scenarios**:

1. **Given** a feature's decision logic, **When** it uses the interface toolkit, the window, the
   platform layer, threads, files, the network or the real clock, **Then** a test fails naming
   the file.
2. **Given** the code, **When** the checks run, **Then** no dead code, no unused interface value
   and no lint exception without a written reason remains.

---

### User Story 5 - The techniques in use are reviewed and recorded (Priority: P3)

The maintainer, who does not read Rust, wants to know whether each technique the app uses is
correct and whether a more robust one exists, with sources, and where each finding will be handled.

**Why this priority**: it was part of the request and feeds #10c and #10d; it changes no code here.

**Independent Test**: read research.md.

**Acceptance Scenarios**:

1. **Given** each area (capture, screen capture, preview rendering, audio, encoding and recording,
   the live's server and page, the platform code), **When** research.md is read, **Then** it says
   what we do, what reference projects and the system's API do, the verdict, and the spec that
   handles each finding (this one, #10c or #10d), with sources, and marks the ones cited from
   memory and not yet checked.

---

### Edge Cases

- A change of order: today some code runs a second feature's reaction in the middle of the first
  one's (a device session event that fans out to preview, recording and live; a screen that
  becomes ready and starts the recording at once). In the new structure every reaction is queued
  and run in a fixed order; where the order matters to the result, the new order MUST give the same
  result, and a test MUST show it.
- Quitting while a recording and a live both run: both must still finish their files and close
  their router openings before the app exits, as today.
- Settings written by one feature and read by another in the same turn (for example a pick saved
  before the event that uses it): the reader sees the written value, as today.
- Something the diagnosis calls a fault but whose fix belongs to #10c: it is kept as it is, even if
  moving the code makes the fix look easy, and the move keeps a test or a note pointing to #10c.
- A test that fails now and then on CI for reasons this spec does not change (the record sync
  tests, the tap gap test, both #10c): rerun it, and note it in the handoff; do not change it here.

## Requirements *(mandatory)*

### Functional Requirements

#### Behavior kept

- **FR-001**: The app MUST behave exactly as `main` did before this spec (commit `8a2fa9d`), on
  Windows and on Linux: same interface, texts, settings file, defaults, logs that the tools read,
  files written, network traffic and timings. Faults the diagnosis found are kept; #10c fixes them.

#### Features own their state

- **FR-002**: Each feature MUST be one module that owns its state and its decisions. The features
  are at least: window, theme and language, tray, keeping the screens on, notices, preview, info
  bubbles, ambient light and backdrop, view in preview, preview audio, audio inputs of recordings
  and lives, event sounds, screenshot, hotkeys, device sources, screen and window sources, source
  tabs (cards and the Linux portal), recording, live, link access, and the settings panel. The
  plan MAY merge or split them when it explains why.
- **FR-003**: A feature's decision logic MUST take an event and a read-only context (the time, the
  settings, the facts other features publish) and return the commands to run. It MUST NOT do
  input or output itself: no interface toolkit, window, platform calls, threads, files, network,
  logging decisions aside, or reading the clock.
- **FR-004**: The work a command asks for (opening a device, writing a file, updating the
  interface, starting a server) MUST be done by that feature's executor, which keeps the handles
  and turns what comes back into the feature's events.
- **FR-005**: A feature MUST NOT change another feature's state. It talks to another feature by a
  command the central object routes as that feature's event, and reads another feature's state
  only through facts the central object publishes (for example "a recording runs", "the preview
  shows this device").
- **FR-006**: Settings MUST be written only through commands, run in order, so the next event of
  any feature sees the written value.
- **FR-007**: Each feature with timers MUST say when it next needs to wake; the central object
  wakes it then with a tick. No feature's deadline is written in the central object.

#### The central object

- **FR-008**: The central object MUST only translate inputs (window events, interface callbacks,
  messages from threads) into feature events, run the features' commands through one queue in a
  fixed order, collect wake times, and keep the window, the video thread and the system handles.
  It MUST hold no feature's state and take no feature's decision.
- **FR-009**: Interface callbacks MUST only turn a user action into an event; they MUST NOT read
  the system or change the interface's data themselves (today two do).
- **FR-010**: Quitting MUST be one step the central object runs by asking each feature whether it
  is ready to quit, instead of one feature driving another.

#### One way to do each thing

- **FR-011**: Every feature MUST follow the same contract and naming (event, command, context, next
  wake); the modules that already do so differently (sounds, screens, sources, screenshot, hotkeys,
  inputs, notices) MUST move to it.
- **FR-012**: The duplicates listed in research.md MUST be merged: one device source for recording
  and live, one screen-source path without paired per-consumer methods, one panel audio and quality
  code for Record and Stream, one way to keep the screens on (keeping the union of today's two
  rules), one event loop, one copy of each helper and constant, one stats shape for recording and
  live, and a check that keeps the viewer page's glow values equal to the app's.
- **FR-013**: The sound object that today runs three features (preview audio, recording and live
  inputs, event sounds) MUST be split so each feature owns its part.

#### No dead code

- **FR-014**: Dead code, unused interface values and lint exceptions that are no longer needed MUST
  be removed; every remaining exception MUST say why. Items MUST be visible only as far as they
  are used.

#### Checks

- **FR-015**: A test MUST fail when a feature's decision logic uses the interface toolkit, the
  window, the platform layer, threads, files, the network or the real clock, in the manner of the
  existing platform-boundary test.
- **FR-016**: The decisions moved out of the central object MUST have tests: each event kind of
  each feature at least once, and the orders that matter (Edge Cases).
- **FR-017**: The project's continuous integration (format, lint, tests, build on both systems)
  MUST pass on the final branch.

#### Review recorded

- **FR-018**: research.md MUST record, for each technique in use, the finding, its sources, the
  verdict and the spec that handles it (#10b, #10c or #10d), and mark the sources not yet checked.

### Key Entities

- **Feature**: one area of the app with its own state, its events, its commands, its executor and
  its tests.
- **Event**: something that happened, addressed to one feature (a user action, a device message,
  a tick, a message from another feature).
- **Command**: something a feature asks to be done: input or output for its executor, a setting
  to save, an interface update, a message for another feature.
- **Context**: what a feature may read when it decides: the time, the settings, the published
  facts.
- **Published fact**: a small, read-only piece of one feature's state other features need (a
  recording runs, a live runs, the device the preview shows).
- **Executor**: the part of a feature that does the input and output its commands ask for and
  keeps the handles.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The regression pass on Windows 11 and on CachyOS gives the same result as `main` for
  every user story of specs #2 to #10a, accepted by the maintainer.
- **SC-002**: The preview's glass-to-glass latency median at 1080p60 grows by no more than 2 ms on
  either system (latency budget, constitution principle I: the preview's frames keep their own
  thread and path; this only confirms it).
- **SC-003**: The central object holds no feature state: none of today's 81 fields remains there
  except the window, video thread, system handles and the features themselves, and it has no
  method that takes a feature's decision.
- **SC-004**: Every feature's decision logic runs in tests without hardware, window, network or
  the real clock; the code that today has 8 tests for about 10,700 lines has at least one test per
  event kind after the move.
- **SC-005**: Zero duplicates from research.md's list remain; zero stale lint exceptions; zero
  unused interface values.
- **SC-006**: The boundary test fails on a scratch change that adds a forbidden use to a feature's
  decision logic, and passes on the final branch.
- **SC-007**: Continuous integration passes on the final branch (the flaky tests that belong to
  #10c excepted, by rerun, as today).

## Assumptions

- The video frames' path (capture thread, mailbox, renderer on its own thread) is not changed;
  only the code that decides what feeds it moves. This keeps the latency budget.
- The pure modules that already follow the target shape keep their logic and get the shared
  contract; most of the work is moving the central object's code into features.
- The capture card (ezcap) is on the Linux PC (maintainer, 2026-12-22). The regression pass is
  complete on both systems (maintainer, 2026-12-22: every earlier story, glass-to-glass latency
  included) and is split into one half per system: the Linux half first, with the card where it
  is, then the card moves once to the Windows PC for the Windows half.
- The work goes in steps that each leave the app building and every test passing; each step is a
  commit on this branch, and the whole is one pull request.
- No guide for people is written; the code's comments and the specs are the documentation.

## Out of Scope

- Fixing the faults the diagnosis found (#10c Reliability) and the problems on other PCs and
  networks (#10d Compatibility), even when moved code makes them easy to reach.
- New features, new settings, interface changes, and the interface's reusable elements (#10e
  Design system).
- Restructuring the crates other than the parts the duplicates and the boundary need; the live's
  server, the capture, audio and record crates keep their design.
- The viewer page's own structure, apart from the glow values check.
