# Handoff: Source Fixes

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-141010-source-fixes`

## State

The spec is approved (maintainer, 2026-12-29). The plan is approved, its five answers in the spec. The tasks are written, 40. No code. Nothing is pushed.

## Done in the last session

- #10d's T058 closed (first commit); spec, research, plan.
- Five faults reproduced (research R0). The spec corrected where the sources proved it wrong: FR-002, 003, 009, 010, 018, 021, 022 and the assumptions.

## Decisions

In the spec's Clarifications and the plan's "Design decisions". Assumed values: the plan's "Proof".

## Open questions

None.

## Next step

`/speckit-analyze`, then T001 of [tasks.md](tasks.md) (`/speckit-implement`) once the maintainer says go.
Tools: `scratch/sf-repro.patch` (tests that show four faults), `scratch/sf-player-503.mjs` (the page after a 503).
