# Handoff: Source Fixes

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-141010-source-fixes`

## State

Built and checked on both systems (Windows 1865 tests, Linux 1839, viewer 130, advisories ok). The pull request is open.

## Done in the last session

- T001 to T039; figures and what was never tried in [measurements.md](measurements.md).

## Decisions

In the spec's Clarifications and the plan's "Design decisions". Taken while building, to tell the maintainer in the pull request:

- FR-020 (T017): a router found in a new search that is neither at the same address nor the default gateway changes nothing (research R20).
- FR-010 (T029): a window through GStreamer's second way counts as limited to 60 FPS on every Windows, since that capture always is.
- T019: a test of the live counts the pictures left out while the encoder starts on a busy PC, instead of wanting none.

## Open questions

None.

## Next step

The maintainer's review of the pull request; merge only when they ask. Then T040: `main`'s run to its end, the build folders by the disk rule, the
worktree `../CapturaX-main` on both PCs and `scratch/sf/`.
Tools, in `scratch/sf/` (not in git): `win.sh <name>` and `lin.sh <name>` run every check on each system; `../CapturaX-main` on both PCs has
`main`'s release build to compare with.
