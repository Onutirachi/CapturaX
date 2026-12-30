# Feature Specification: Crash in the Recording Tests

**Feature Branch**: `feat/20261230-091531-recording-crash`

**Created**: 2026-12-30

**Status**: Approved

**Input**: User description: "Crash in the recording tests (see docs/roadmap.md #23): find why the recording's test
process crashed on Windows in the CI, and fix it if the cause is in the app."

## Context

On 2026-12-30 the recording's tests on Windows ended with an access violation (`0xc0000005`), in the first try of pull
request #22 (run 52679958176, job 163031382520), which changes nothing in the recording. The second try passed.

What the job's log shows:

- The process ended about 2.2 s after its tests started. Two tests had run to their end: the full range input, at 1.1 s,
  and the flash and beep in a live stream, at 2.2 s. The crash was reported 18 ms after the second.
- Nothing says which test crashed, nor where in the code: a crash ends the whole process, and nothing was kept of it.
- Tests run side by side, so the fault may be in a test at work, in one just ending, or in one just starting.

What else is known:

- GitHub still lists 50 runs, since 2026-11-06. The recording's tests ran on Windows in 36 tries of them, and this is the only one
  that ended with a crash code. Several others failed in the same file, by a check that did not hold: another kind of failure.
- It did not repeat on the maintainer's PC: 3 runs of the whole file and 27 of its first tests, three at a time.

The cause is **not known**. If it is in the recording, or in a library the app ships, the same crash can end the app during a
recording or a live. If it is only in the tests or in the CI's machine, users are not affected.

## Clarifications

### Session 2026-12-30

- Q: The crash does not come back: when does the search end? → A: After 1,500 runs of the test file without it. They show a crash of
  1 in 300 with 99% probability. The spec then closes with the record of crashes in place (FR-004).
- Q: Where are the runs made? → A: In a temporary public repository in the maintainer's GitHub account (FR-001).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The cause of the crash is known (Priority: P1)

The maintainer learns where the crash happens, why, and whether it can happen in the app, from evidence and not from a guess.

**Why this priority**: without the cause, any fix is a guess, and nobody can say whether users' recordings are at risk.

**Independent Test**: read the written diagnosis and follow it from the crash's record to the faulty place.

**Acceptance Scenarios**:

1. **Given** the recording's tests run many times on a machine like the CI's, **When** one crashes, **Then** its record shows
   the place in the code of every thread at that moment.
2. **Given** a crash's record, **When** the diagnosis is written, **Then** it names the fault, whose it is (the app, a test, a
   library, the machine), the evidence, and whether the app can reach it.

---

### User Story 2 - A recording or live does not end by this crash (Priority: P1)

If the app can reach the fault, the user records and streams without the app closing because of it.

**Why this priority**: a crash ends the preview, the recording and the live at once.

**Independent Test**: run the case that crashed, with and without the fix, as many times as SC-002 asks.

**Acceptance Scenarios**:

1. **Given** the case that made the crash, **When** it runs with the fix, **Then** it does not crash, and without the fix it
   still does.
2. **Given** a fault in a library the app ships, **When** the app can reach it, **Then** the app avoids it, by a corrected
   version or a way around, with the library's own report named.
3. **Given** a fault only in the tests, **When** it is fixed, **Then** the app's code does not change.

---

### User Story 3 - The next crash in the checks explains itself (Priority: P2)

When a test's process crashes on Windows in the project's checks, whoever reads the failed run finds the record of the crash
there.

**Why this priority**: this crash was lost because nothing was kept. It also covers the case where it does not come back now.

**Independent Test**: make a test crash on purpose outside the project's repository and open what the run kept.

**Acceptance Scenarios**:

1. **Given** a test's process that crashes on Windows, **When** the run ends, **Then** the run is red and holds a record that
   shows the place of the crash by function and line in our code.
2. **Given** a run where nothing crashes, **When** it ends, **Then** nothing is kept and it takes no longer than before.

### Edge Cases

- The crash does not come back: see FR-004.
- Another crash, not this one, appears in the runs: it is told apart by its place in the code and gets its own place, here or
  in the roadmap.
- It comes back only with several tests at once: whether the app also does those things at once (a recording, a live and a
  screenshot together) decides if the app can reach it.
- The record shows only library code with no names: the library's own symbols are used before anything is concluded.
- The process crashes while the tests' output is held back: the record must not depend on that output.
- The crash happens while the process is closing, after every test passed: it still counts as a crash.

## Requirements *(mandatory)*

### Functional Requirements

**Finding the cause**

- **FR-001**: The recording's tests MUST be run repeatedly on Windows on a machine like the CI's (4 processors, no graphics
  card, the same GStreamer version), keeping a record of every crash. These runs MUST be made in a temporary public repository, never
  in the project's, and it is removed, with the maintainer's agreement, when the spec no longer needs it.
- **FR-002**: The diagnosis MUST be written in the spec's research, with the evidence for each claim and what stays assumed.
- **FR-003**: The diagnosis MUST say whether the app can reach the fault, and in which use.
- **FR-004**: The search MUST end after 1,500 runs of the recording's test file without this crash. The spec then closes with FR-010
  to FR-012 built, the cause written as not found, and the roadmap saying what to do when a record of it appears.

**Fixing it**

- **FR-005**: A fault in the app's code MUST be fixed at its cause, not hidden by trying again or by leaving a test out.
- **FR-006**: A fault in a library the app ships MUST be avoided when the app can reach it. The way around names the library's
  report, and says when it can be removed.
- **FR-007**: A fault only in the tests or in the CI's machine MUST be fixed there, without changing the app.
- **FR-008**: Where the fault can be made to happen reliably, a test MUST cover it.
- **FR-009**: A fix MUST NOT change what recordings and lives hold, nor add latency or lost frames to the preview.

**The next crash**

- **FR-010**: On Windows, a test's process that crashes in the project's checks MUST leave a record of the crash in the failed
  run, readable without repeating it, kept for at least 14 days.
- **FR-011**: The record MUST NOT hold secrets of the project or of its checks, since others may be able to download it.
- **FR-012**: A crash MUST keep the run red. The checks MUST NOT try a crashed test again by themselves.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The diagnosis names one cause, shown by at least one crash's record, or the search ended as FR-004 says.
- **SC-002**: With the fix, the case that crashed runs without a crash as many times as needed to have seen it with 99%
  probability at the rate measured before the fix (about 4.6 divided by that rate: 460 runs for 1 crash in 100).
- **SC-003**: A crash made on purpose leaves a record in 3 of 3 tries, and the record leads to the line that made it.
- **SC-004**: Runs of the checks with no crash take at most 1 minute longer than before.
- **SC-005**: Every existing test of the recording and the live still passes on Windows and Linux.

## Out of Scope

- The checks in the same test file that failed by timing in earlier runs, unless they have the same cause.
- Records of crashes in the app on users' PCs, and sending any of them anywhere.
- A record of crashes in the Linux checks: the crash was seen only on Windows.
- Updating GStreamer for any reason but this fault.

## Assumptions

- The crash is rare: once in 36 tries. Its rate is not known. If it is much rarer than 1 in 300 runs, it may not come back within
  the search.
- The crash comes from what the tests do, not from a faulty machine. If it never comes back, this cannot be told.
- The machines GitHub offers today are close enough to the one that crashed (image `windows-2025-vs2026`, 20261213.340).
- Linux needs no change unless the fault is in code both systems share; then the fix is accepted on both (constitution IV).
- A fix in the path of the preview is not expected. If one is needed, the plan gives its latency budget (constitution I).
