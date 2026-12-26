# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 5 are done (T001 to T026; T014 was dropped): a lost video device comes back by itself. Tests
now: Windows 1580 passed, Linux 1561, none failed (one
Linux test failed in a first run, see Open questions); fmt, clippy (both systems) and the Windows
release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T026: SC-001 holds. `ReturnRun` and `Return` in `app/src/core/route.rs` run the real router, source hub,
  preview, device source, recording and live over a simulated device and clock; no app code changed
  besides making the device source's executor functions generic over the hub's backend.
- 5 of 5 after 3 s, for all three together and each alone, also when the device works again just
  after a try (the longest wait: 5.8 s with an opening of 0.8 s). A device slower than 1 s to its
  first frame would pass 6 s in that worst case.
- Six forced defects (steps, 60 s limit, moment of the failure, the hub's try, its taps, the
  preview's turn): each made the tests fail.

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

- `openings_are_renewed_and_a_lost_pinhole_made_again` (`app/src/features/live/router.rs`, from #17, not
  touched here) failed once on Linux in T026's checks and passed in the 31 runs after: it sleeps
  250 ms of real time and expects a 100 ms renewal by then. FR-026 names four other tests. The agent
  recommends taking it into this spec (wait for the renewal, not for a time); the maintainer decides.

Not proven yet: modern standby, which no PC here has (plan step 10).

## Next step

Phase 6, Windows audio: T027, `AudioError::Reset` in `crates/platform/src/audio.rs` and
`windows/audio/stream.rs` (research R3), with the tests of its mapping. Then T028 to T031.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
