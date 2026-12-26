# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 and 2 are done (T001 to T007): the four tests of FR-026 run on simulated time. Tests now:
Windows 1514 passed, Linux 1495, none failed; fmt, clippy and the release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- `Recorder::start_simulated` (`crates/record/src/pipeline.rs`) and `feeder::Time`, behind the feature
  `test-support`: every frame arrives a fixed delay after its capture, inputs wait when full. A tap has
  its own simulated time in `tap.rs`, under `cfg(test)`; an empty packet only moves its time.
- 50 of 50 runs under full load on Windows, and the four fail with sound moved 50 ms:
  [measurements.md](measurements.md).

Before that:

- The plan was approved, with the delay (not a refusal) past 20 wrong passwords a minute (FR-020).
- Both open questions answered (option A each) and recorded in the spec's Clarifications.
- [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
  [contracts/](contracts/) and [quickstart.md](quickstart.md). The sources the diagnosis cited from
  memory were opened, except the ones no decision here uses.
- Checked on the Linux PC: a blocked camera's name stays readable (research R10). Cleaned up after.

## Decisions

- The maintainer's decisions are in the spec's Clarifications.
- The agent's, open to correction, are in the plan's "Design decisions". The ones a user could notice:
  the audio follows the same 60 s as the picture; a device found in use stops the preview's tries, not
  a recording's.
- The maintainer asked about the third stream of one key: tab handover does not change. The limit is
  the server's, against programs that reuse a key; 2 because a handover overlaps for a moment.
- The uncommitted `docs/roadmap.md` hunks (UI review: #10e's mockup, #18, #19) are not part of this
  spec: never stage them here.

## Open questions

None. Not proven yet, each with its step in the plan: `mp4mux` with late video (step 3), and modern
standby, which no PC here has (step 10).

## Next step

Phase 3 (T008 to T011: panic hook, server start, encoder properties, locks). Then phase 4, whose T012
is a gate: if `mp4mux` fails it, the plan changes before the code. For T012 and T017, frames held back
by different times need more than `Time::Simulated`'s fixed delay: give each push its own arrival.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows), `r-linux.sh <log>`
(sends the branch's commits, tests and clippy on the Linux PC), `r-load.sh` (the runs under load).
