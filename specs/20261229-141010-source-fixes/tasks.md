# Tasks: Source Fixes

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/rules.md](contracts/rules.md), [quickstart.md](quickstart.md)

Each code task: read its item (R*n*) in the research and open its source again; write its test and see it fail without the fix (FR-026);
build; run quickstart §1 with the logs in `scratch/`; compare the code with the source; commit. No existing test is removed or
weakened, except the two that research R2 and R20 name, which fix the old behavior. Linux code is also built and tested on the Linux PC over
SSH. Texts come word for word from the spec, with their Portuguese in `app/lang/pt-BR/LC_MESSAGES/capturax.po`. A changed rule goes
into the earlier spec's contract in the same commit. Test data of another program names its origin or says it is invented.

`[P]` = other files than the open tasks around it. **Foreground** = tell the maintainer and wait for the go. Never stage `scratch/`.
Results go to `measurements.md`, not here.

## Phase 1: Setup

- [x] T001 Write the baseline in `specs/20261229-141010-source-fixes/measurements.md`: number of tests on Windows, on Linux and in `viewer/`; they never drop
- [x] T002 Build `main` at `57a14817` on both PCs, in a worktree outside the repository, and keep the binaries for T032, T035 and T036; check the free disk space first

## Phase 2: Foundational

None: the stories do not depend on each other.

## Phase 3: User Story 5 - No dependency with a known vulnerability (P2)

First, so that everything after is tested on the new versions.
**Independent test**: the check passes, and fails with one vulnerable version put back.

- [x] T003 [US5] Update `Cargo.lock` (FR-023; R24): no vulnerable or withdrawn version left where a newer one exists; whole tests on both systems
- [x] T004 [US5] Ignore the six unmaintained crates in `deny.toml`, each with who brings it and what would let it go (FR-024; R24)
- [x] T005 [US5] The `advisories` job in `.github/workflows/ci.yml`, on pull requests and `main`, not required (FR-025; R24); tried on Linux first; in a copy with a vulnerable version back, the command fails (SC-007)

## Phase 4: User Story 2 - Settings and the app's single window are safe (P1)

**Independent test**: hold the settings file at start and at a save; start the app several times during a slow first start.

- [x] T006 [US2] `LoadOutcome::Unreadable` in `crates/settings/src/file.rs`, tried every 100 ms for 2 s; memory-only mode in `app/src/main.rs`; the notice and its texts in `app/src/features/notices/` and `app/ui/texts.slint` (FR-005; R6)
- [x] T007 [US2] A refused save: 5 tries 100 ms apart on Windows in `crates/settings/src/file.rs`; the change stays marked and is tried every 5 s in `crates/settings/src/store.rs`; `flush` does not wait for that time (FR-006; R7)
- [x] T008 [US2] The name is released only at quit, and a `show` whose sender left is still done, in `crates/platform/src/single_instance.rs`, `windows/instance.rs` and `linux/instance.rs` (FR-007; R8)
- [x] T009 [US2] In the same files and `app/src/main.rs`: the second start waits up to 20 s, opens itself when the first closes or dies, and the instance is claimed before the settings are read (FR-007; R6, R8)
- [x] T010 [US2] SC-002 and SC-003 as tests in `crates/settings/tests/` and `crates/platform/tests/single_instance.rs`: 20 starts, 10 saves, 20 rounds of several starts

## Phase 5: User Story 1 - A passing problem does not end what the user was doing (P1)

**Independent test**: each failure simulated during a preview, a recording and a live, touching nothing. The tests of T011, T013 and T014 repeat their failure 10 times (SC-001); T012's 10 are T031's.

- [x] T011 [P] [US1] A new record at the first other failure after No signal, in `app/src/features/device_source/{logic,io}.rs` and `preview/logic/machine.rs`, with the `Return` simulation in `app/src/core/route.rs` (FR-001; R1)
- [x] T012 [P] [US1] Lost System and app sound reopened on the same tap, with the existing steps (1 s, 2 s, then every 5 s), in `app/src/features/inputs/{logic,io}.rs` (FR-002; R2)
- [x] T013 [P] [US1] The growing wait in new `viewer/src/retry.ts` and its use for a refused stream in `viewer/src/player.ts`; `viewer/dist` rebuilt; `viewer/test/player.test.js` (FR-003; R3, R4)
- [x] T014 [US1] `Updates` in `viewer/src/retry.ts`, used by `viewer/src/main.ts`: refused updates open again after the status is asked; `viewer/dist` rebuilt; `viewer/test/retry.test.js` (FR-004; R3, R5)

## Phase 6: User Story 4 - The live's link is found on more networks (P2)

**Independent test**: simulated routers and lookup servers that lose, refuse or answer only a direct question.

- [x] T015 [P] [US4] Each search round asks the gateway first, only at a local address, in `crates/live/src/upnp.rs`; tests in `crates/live/tests/upnp.rs` (FR-019; R19)
- [x] T016 [US4] A refused renewal adds in the same step, in `app/src/features/live/router.rs`: the same id is never deleted, 704 and 606 are forgotten, others closed later (FR-020; R20)
- [x] T017 [US4] In the same file: a router that stops answering is searched again in the live, and a recorded pinhole answered with 606 or 704 is forgotten (FR-020; R20, "Both taken in")
- [x] T018 [P] [US4] Each lookup server is sent the same bytes at 0 and 0.5 s and ends at 1.5 s, in `crates/live/src/stun.rs` (FR-021; R21)

## Phase 7: User Story 3 - Captures and recordings hold what they should (P2)

**Independent test**: one simulated case per requirement; a recording at 1440p and at 4K.

- [x] T019 [US3] Limits of the raw pictures waiting in `crates/record/src/pipeline.rs`: 1 s and 200 MB in a recording, 0.25 s and 200 MB in a live, never 0 (= no limit); the first fill does not count as lost (FR-016; R17)
- [x] T020 [US3] `clean_parts` in `crates/record/src/pipeline.rs` and `name.rs`, called at start and at each recording Start from `app/src/features/recording/io.rs` and `app/src/main.rs` (FR-017; R18)
- [x] T021 [P] [US3] The screenshots' cleanup takes only `.png.part`, by the file's own time, in `app/src/features/screenshot/io.rs`; an old `.mp4.part` in the same folder stays (FR-017; R18)
- [x] T022 [P] [US3] The automatic bitrate in `crates/record/src/bitrate.rs`, and the size estimate (FR-018; R23)
- [x] T023 [P] [US3] An input whose first usable time is over 200 ms old uses the arrival, in `crates/platform/src/windows/audio/packet.rs` (FR-012; R13)
- [x] T024 [P] [US3] Exclusive mode falls back for every error but a device that left, in `crates/platform/src/windows/audio/stream.rs` (FR-014; R15)
- [x] T025 [P] [US3] `Audio/Source/Virtual` and `Audio/Duplex` as inputs, a duplex linked by its serial, in `crates/platform/src/linux/pipewire.rs` and `crates/platform/tests/pipewire_connection.rs` (FR-013; R14)
- [ ] T026 [US3] One `ask` for folder and file in `crates/platform/src/linux/files.rs`, and "No file picker on this desktop" in the app sound sheets; files as listed in R16 (FR-015)
- [x] T027 [P] [US3] The last of several portal streams, with a warning in the log, in `crates/platform/src/screencast.rs` and `linux/screencast.rs` (FR-008; R9)
- [ ] T028 [US3] A capture option Windows refuses does not end the capture, in `crates/platform/src/windows/gpu_capture.rs`; a screen turns to duplication, and a window shows the 60 FPS notice; files as listed in R10 (FR-009)
- [ ] T029 [US3] Windows use our own capture before 11 24H2 too, in `app/src/features/screen_source/io/sessions.rs`; when it does not start, GStreamer's opens the same window; tests for the choice and for the way back (FR-010; R11)
- [x] T030 [P] [US3] Quitting waits at most 1 s for the clipboard, in `crates/platform/src/clipboard.rs` and `app/src/main.rs` (FR-022; R22)

## Phase 8: Checks and close

- [ ] T031 Linux checks of quickstart §2 over SSH: 10 PipeWire restarts, virtual and duplex inputs, **Browse…**, the clipboard on X11 and Wayland; clean up after (SC-001)
- [ ] T032 Windows checks of quickstart §3 without the maintainer: 4K60 with a slow encoder, lost frames against T002's build, the first frame's delay, the size at 2160p60 (SC-004). Worse than `main`: the limit and the spec change
- [ ] T033 **Foreground**, may come at any time: the 60 Hz measurement of R12 on the build of `main`, before any code of FR-011; the figures go to `measurements.md`
- [ ] T034 Only if T033 shows the fault: acquire before taking the frame in **Lowest latency**, in `app/src/render/{mod,gpu}.rs` (FR-011; R12). Otherwise mark FR-011 dropped in the spec
- [ ] T035 **Foreground**, one session: preview medians against `main` on Windows, also while recording (SC-006); T034's gain; a covered window by our own capture; the page in Chrome and Firefox
- [ ] T036 The Linux half of SC-006, over SSH
- [ ] T037 An agent that did not write the code compares it with the sources, everything assumed first, and gets no conclusions; faults are folded into their commits
- [ ] T038 `README.md`, `AGENTS.md` Status and `docs/roadmap.md`; what was never tried on a real system listed in `measurements.md` (FR-026); whole quickstart §1 on both systems (SC-005, SC-008)
- [ ] T039 Handoff, push and pull request, its text with what stays assumed; follow the CI. Merge only when the maintainer asks
- [ ] T040 After the merge: `main`'s run to its end, then the build folders by the disk rule of `AGENTS.md`

## Dependencies

- T001 and T002, then T003 to T005; after them the stories in any order. In order inside a story: T006 → T007; T008 → T009 → T010 (T006 before T009); T013 → T014; T016 → T017; T019 → T020; T028 → T029.
- T033 → T034 → T035. T031, T032, T035 and T036 need every code task they check. T037 to T040 in order, last.

## Parallel examples

- US1: T011, T012 and T013 touch different files. US4: T015, T016 and T018. US3: T021 to T025, T027 and T030.
- US2 and US5: none; they share files.

## Strategy

First delivery worth having: US5, US2 and US1 (T001 to T014). US4 and US3 follow. One pull request at the end, as the project's rules ask.
