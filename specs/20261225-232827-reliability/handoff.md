# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped). Tests now: Windows 1533
passed, Linux 1514, none failed; fmt, clippy (both systems) and the release build (Windows) are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T017: `sixty_seconds_of_late_frames_are_all_in_the_file` (`crates/record/tests/pipeline.rs`): 3600
  frames, 0 repeated, 0 lost, read back from the file. `push_arriving` gives a frame its own arrival on
  simulated time.
- One frame in 30 is held back, the others are on time. With every frame late the test also passed
  without the tolerance, as the feeder learns a constant delay; as it is, without the tolerance it
  gives 7 repeated and 7 lost.

Before that: [handoff-history.md](handoff-history.md).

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

None. Not proven yet: modern standby, which no PC here has (plan step 10).

## Next step

T018 and T019 (they can go side by side), which start phase 5, the MVP: a lost device comes back. Read
[contracts/reconnection.md](contracts/reconnection.md) and "Reconnection" in
[data-model.md](data-model.md) first.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
