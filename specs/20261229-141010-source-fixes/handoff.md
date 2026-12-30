# Handoff: Source Fixes

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-141010-source-fixes`

## State

Finished: T001 to T040 are done. Pull request #21 was merged on 2026-12-29 (`f449f26f`) and `main`'s own CI run is green.
Last whole checks before the push: Windows 1865 tests, Linux 1839, viewer 130, advisories ok.

## Done in the last session

- T040: `main`'s run followed to its end; the worktree `../CapturaX-main` and the test scripts (`scratch/sf/`) removed, the build
  folders cleaned and the release build of `main` made again, on both PCs.
- T001 to T039; figures and what was never tried in [measurements.md](measurements.md).

## Decisions

In the spec's Clarifications and the plan's "Design decisions". Taken while building:

- FR-020 (T017): a router found in a new search that is neither at the same address nor the default gateway changes nothing (research R20).
- FR-010 (T029): a window through GStreamer's second way counts as limited to 60 FPS on every Windows, since that capture always is.
- T019: a test of the live counts the pictures left out while the encoder starts on a busy PC, instead of wanting none.

## Open questions

None.

## Next step

None here. The next spec is roadmap #10e, `specs/20261229-220534-design-system/`.
