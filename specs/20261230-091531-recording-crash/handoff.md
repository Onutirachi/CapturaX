# Handoff: Crash in the Recording Tests

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261230-091531-recording-crash` (local)

## State

The spec is approved (2026-12-30). The plan is next. No code yet.

## Decisions

- The maintainer chose 1,500 runs without a crash as the end of the search, in a temporary public repository in their GitHub account.
- One run of the test file takes 34 to 50 s on GitHub's Windows machines (4 runs read, mean 42 s): about 1 h 45 on 10 machines.

## Open questions

None.

## Next step

`/speckit-plan`: how the repeated runs are split, how a crash's record is kept and read, and what the free plan's limits are.
