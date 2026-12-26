# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 to T025 of phase 5. Tests now: Windows 1578
passed, Linux 1559, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T025: the hold of the last frame and the tries with no limit already came from T020 to T022; new tests
  prove 10 minutes of it in the recording and in the live.
- The recording's "Source missing for" now counts from the failure, not from its report, which on
  Windows can come 1 s later: `Change::Missing` and `Event::SourceMissing` carry the moment.

Before that: [handoff-history.md](handoff-history.md).

## Decisions

- The maintainer's decisions are in the spec's Clarifications.
- The agent's, open to correction, are in the plan's "Design decisions". The ones a user could notice:
  the audio follows the same 60 s as the picture; a device found in use stops the preview's tries, not
  a recording's.
- The `refresh.svg` icon of Reconnecting is the agent's choice, open to correction (T024).
- The maintainer asked about the third stream of one key: tab handover does not change. The limit is
  the server's, against programs that reuse a key; 2 because a handover overlaps for a moment.
- The uncommitted `docs/roadmap.md` hunks (UI review: #10e's mockup, #18, #19) are not part of this
  spec: never stage them here.

## Open questions

None. Not proven yet: modern standby, which no PC here has (plan step 10).

## Next step

T026 (SC-001's test), in the tests of `app/src/core/route.rs`: simulated device and time, 3 s of failure,
5 of 5, back within 6 s in the preview, a recording and a live; then 10 minutes: back in the recording
within 6 s, the preview failed at 60 s. `TryRun` there already runs the real preview and device source
logic; it needs the recording and the live too, and a hub that opens the simulated device.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
