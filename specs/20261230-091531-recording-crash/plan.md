# Implementation Plan: Crash in the Recording Tests

**Branch**: `feat/20261230-091531-recording-crash` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

## Summary

First, the checks learn to keep a record of a crash (Windows' own `LocalDumps`), proven in a temporary public repository with a
crash made on purpose. Then that repository runs the recording's test file 1,500 times, on 10 machines, with full records and
GStreamer's symbols. A crash gives the diagnosis; the fix is planned from it and approved before any code of the app changes. With no
crash, the spec closes with the record in the project's checks.

## Technical Context

**Language/Version**: GitHub Actions workflows and PowerShell; Rust 1.99 for the tests and a possible fix

**Primary Dependencies**: none new in the app. `actions/upload-artifact` and `actions/download-artifact` in the workflows

**Storage**: N/A

**Testing**: a crash on purpose in the temporary repository; the existing `cargo test --workspace`

**Target Platform**: Windows (GitHub's `windows-latest`); Linux only if the fault is in shared code

**Project Type**: desktop app (Rust workspace); this work is in its checks until the cause is known

**Performance Goals**: at most 1 minute more for a run of the checks with no crash (SC-004)

**Constraints**: nothing tried in the project's repository; no secret in a record; 10 of the account's 20 machines, so the
project's own checks still run

**Scale/Scope**: one workflow file changed; 1,500 runs of about 42 s

## Proof

*GATE: filled before the plan is presented; what is assumed is listed in the summary for approval.*

| What | Ours | Proof | If it is false |
|---|---|---|---|
| Windows keeps a dump of any program that crashes | `LocalDumps` | source: Microsoft, R2; four projects do it | no record; seen in quickstart 1 before anything else |
| It works for our tests, with GStreamer loaded | crash on purpose inside a pipeline | **assumed** (error mode, R2) | the error mode is cleared before the tests, as pnpm does |
| A mini dump gives line and threads, no environment | `DumpType` 1 | measured with `cdb`, R3; WER's own: **assumed** | another type is chosen, or the environment is cleaned as Ruby does |
| GStreamer's symbols can be had | `/TYPE=debug` | source: download page, R4; for every plugin: **assumed** | function names only where exported |
| 10 machines for 2 hours, at no cost | public repository | source: GitHub, R5 | fewer machines, more hours |
| 1,500 runs show 1 in 300 | 99.3% | calculated, R5; runs independent: **assumed** | the true chance is smaller |
| The crash can come back on today's machines | same image name and GStreamer | **assumed** | the search ends with no cause (FR-004) |
| Page heap shows hidden faults | one extra machine | source: Microsoft, R6; that it fits: **assumed** | that part is dropped |
| No known report in GStreamer fits | stay on 1.28.8 | source: release notes and issue titles, R7; weak without a stack | found again with the dump's names |

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Result |
|---|---|
| I. Preview latency | Not touched. If the fix reaches the preview's path, the plan's update brings the budget |
| II. Simple | No option, no text for the user |
| III. One pipeline | A way around in GStreamer's use is allowed only by FR-006 |
| IV. Windows and Linux | The record is Windows only, where the crash was (spec, Out of Scope). A fix in shared code is accepted on both |
| V. Private | Records only of the project's own tests, never of users. No secret inside (R3) |
| VI. Self-contained | Nothing new ships with the app, unless FR-006 asks for another GStreamer version |
| VII. Tested | FR-008; the record itself is proven by a crash on purpose |

Passes, before and after the design.

## Order of the work

1. **Record** in the temporary repository: the contract's steps, quickstart 1.
2. **Search** there: the trial, then the 1,500 runs and the page heap machine together.
3. **Diagnosis** in `research.md`: the stack, the fault, whose it is, whether the app reaches it, GStreamer's reports by the names found.
4. **Gate**: the maintainer gets the diagnosis and the proposed fix. The spec and this plan are updated; nothing in `crates/`
   or `app/` changes before the approval. Skipped when nothing was found.
5. **Fix**, its test, and the runs of SC-002 in the temporary repository.
6. **Record in the project**: the proven steps go into `ci.yml`, whatever the search gave.
7. The temporary repository is deleted by the maintainer or with their agreement: the token here has no right to delete one.

## The temporary repository

- `capturax-crash-search`, public, in the maintainer's account: a copy of the code as it is on `main`, with only its own
  workflow, and a first line in the README saying what it is and that it will be deleted.
- No secrets, and read-only rights for its workflow.
- Its workflow and scripts are kept in this spec's folder, `search/`, so the result can be repeated.

## Project Structure

### Documentation (this feature)

```text
specs/20261230-091531-recording-crash/
├── spec.md
├── plan.md
├── research.md
├── quickstart.md
├── contracts/crash-record.md
├── search/              # the temporary repository's workflow and scripts
├── tasks.md             # /speckit-tasks
└── handoff.md
```

No `data-model.md`: there are no entities.

### Source Code (repository root)

```text
.github/workflows/ci.yml          # the record of a crash (contract)
README.md                         # how to read a record
crates/record/                    # only after the gate, if the fault is there
```

**Structure Decision**: the work stays in the checks and the spec's folder until the cause is known.
