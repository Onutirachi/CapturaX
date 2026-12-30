# Tasks: Crash in the Recording Tests

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [contracts/crash-record.md](contracts/crash-record.md),
[quickstart.md](quickstart.md)

**Tests**: the record is proven by a crash on purpose. A fix brings its own test (FR-008).

`search/` is this spec's folder of that name; "the temporary repository" is `capturax-crash-search`. US3's record comes first in time,
because the search needs it; its phase holds only what enters the project.

## Phase 1: Setup

- [X] T001 Create the public repository `capturax-crash-search`: the code of `main` in one commit, without `specs/`, `.specify/`, `.claude/` and the project's workflow; a first line in its README saying what it is and that it will be deleted; read-only rights for its workflows, no secrets

## Phase 2: Foundational (the record of a crash works)

- [X] T002 `search/crash_on_purpose.rs`, for `crates/record/tests/` of the temporary repository: a write to an invalid address in the streaming thread of a running pipeline, a check that fails, and a test that passes, each chosen by name
- [X] T003 `search/prove.yml`: the steps of [the contract](contracts/crash-record.md) as they will be in `ci.yml`, run with three crashes, one failed check and one pass, with a known text in the environment (quickstart 1)
- [X] T004 Run it and read each dump with `cdb`: the line of the crash 3 times of 3, no known text inside, no artifact for the other two, the time added (SC-003, SC-004, FR-011). Results in `research.md` R2 and R3; the assumed rows of `plan.md` updated

## Phase 3: User Story 1 - The cause of the crash is known (P1)

**Goal**: the diagnosis, or 1,500 runs without the crash.

**Independent Test**: follow the diagnosis from the dump to the faulty place.

- [X] T005 [US1] `search/search.ps1`: runs one test binary N times, goes on after any failure, writes a line per run (number, start, seconds, exit code, kind: passed, check failed, crashed) and keeps the output of the failed ones
- [X] T006 [US1] `search/search.yml`: one job builds the tests as the project's checks do and installs GStreamer 1.28.8 with `/TYPE=debug`; M machines run that binary N times with full dumps; an optional machine uses page heap (research R6); a last job adds up the lines
- [X] T007 [US1] The trial: 2 machines, 3 runs each, and page heap with 1 run. Six results counted; the symbols of GStreamer's plugins checked by a dump; memory with page heap. Results in `research.md` R4 and R6
- [X] T008 [US1] The search: 10 machines, 150 runs each, with the page heap machine beside. The count in `research.md` R5
- [X] T009 [US1] The diagnosis in `research.md` R8: the stack, the fault, whose it is, whether the app reaches it and in which use, and GStreamer's reports by the names found (R7). With no crash: the count and "not found" (FR-004)

## Phase 4: User Story 2 - A recording or live does not end by this crash (P1)

**Goal**: the fault does not end the app.

**Independent Test**: the case that crashed, with and without the fix.

- [X] T010 [US2] The gate: the diagnosis and the proposed fix shown to the maintainer; `spec.md`, `plan.md` and the tasks after this one updated. Nothing in `crates/` or `app/` changes before the approval. With no crash found, T010 to T012 are marked as not needed. Result: no crash found, nothing to approve
- [X] T011 [US2] The fix and its test, in the place the gate decided. Not needed: no crash found (T010)
- [X] T012 [US2] The runs of SC-002 in the temporary repository, with the fix. The count in `research.md` R8. Not needed: no crash found (T010)

## Phase 5: User Story 3 - The next crash in the checks explains itself (P2)

**Goal**: a crash in the project's checks leaves its record.

**Independent Test**: T004, on the same steps.

- [X] T013 [US3] The proven steps in `.github/workflows/ci.yml`, by [the contract](contracts/crash-record.md), and the reading of a record in `README.md`. Compared with `search/prove.yml`: the same steps

## Phase 6: Polish

- [X] T014 An agent that did not write the work compares it with the contract and the sources, everything assumed first, and gets no conclusions. Its findings: research R3 and the contract
- [X] T015 `AGENTS.md` Status and `docs/roadmap.md` #23, with what to do when a record appears if the cause was not found
- [X] T016 Handoff, push and pull request, its text with what stays assumed; follow the CI (SC-005). Merge only when the maintainer asks
- [ ] T017 After the merge: `main`'s run to its end, the temporary repository deleted by the maintainer or with their agreement, then the build folders by the disk rule of `AGENTS.md`

## Dependencies

- T001 → T002, T003 → T004 → everything else.
- US1: T005, T006 → T007 → T008 → T009. US2 needs US1: T010 → T011 → T012.
- US3 needs only T004. T014 to T017 need everything before them.

## Parallel examples

- T002 and T003, different files. T005 and T013 while T004's results are written.
- T013 while the machines run T008.

## Strategy

The first thing of value is the record (Phase 2 and T013): it stays useful even if the crash never returns. Then the search.
