# Handoff: Source Fixes

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-141010-source-fixes`

## State

The code of every requirement is written, one commit per task, except FR-011 (T034), which waits for T033's measurement. Nothing is
pushed. The checks of phase 8 (T031 on) are open.

## Done in the last session

- `/speckit-analyze`: nothing critical. T001 to T030, each with its tests; figures in [measurements.md](measurements.md).

## Decisions

In the spec's Clarifications and the plan's "Design decisions". Taken while building, to tell the maintainer in the pull request:

- FR-020 (T017): a router found in a new search that is neither at the same address nor the default gateway changes nothing (research R20).
- FR-010 (T029): a window through GStreamer's second way counts as limited to 60 FPS on every Windows, since that capture always is.
- T019: a test of the live counts the pictures left out while the encoder starts on a busy PC, instead of wanting none.

## Open questions

- T032: how many pictures a live loses while a hardware encoder starts (limit 0.25 s). Over about 0.75 s of start, the "encoder
  overloaded" notice would come for nothing.

## Next step

T031 (Linux, over SSH) and T032 (Windows, no window); then ask the maintainer for the foreground session of T033, before any code of FR-011.
Tools, in `scratch/sf/` (not in git): `win.sh <name>` and `lin.sh <name>` run every check on each system; `../CapturaX-main` on both PCs has
`main`'s release build to compare with.
