# Handoff: Source Fixes

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-141010-source-fixes`

## State

The code of every requirement is written and corrected after the comparison with the sources (T037). Every check passes on both systems
(Windows 1865, Linux 1839, viewer 130, advisories ok). Nothing is pushed.

## Done in the last session

- T001 to T034, T036 and T037, each with its figures in [measurements.md](measurements.md); of T035, all but the sound and the 4K at 144 FPS.
- README, AGENTS.md Status and the FR-026 list (T038); the roadmap says done only with the pull request.

## Decisions

In the spec's Clarifications and the plan's "Design decisions". Taken while building, to tell the maintainer in the pull request:

- FR-020 (T017): a router found in a new search that is neither at the same address nor the default gateway changes nothing (research R20).
- FR-010 (T029): a window through GStreamer's second way counts as limited to 60 FPS on every Windows, since that capture always is.
- T019: a test of the live counts the pictures left out while the encoder starts on a busy PC, instead of wanting none.

## Open questions

None.

## Next step

The rest of T035, foreground, waits for the maintainer's go (about 3 min, no sound): `scratch/sf/hz/new.exe` against `main.exe`, alternated, on the AOC at
144 Hz: the card with its sound muted (`wait_ms` of the `[audio]` line, SC-006) and `--test-video 3840x2160@144` (`ready_ms`, `gap_ms`, `pres`). Then mark T035
and T038, and T039 (push, pull request).
Tools, in `scratch/sf/` (not in git): `win.sh <name>` and `lin.sh <name>` run every check on each system; `../CapturaX-main` on both PCs has
`main`'s release build to compare with.
