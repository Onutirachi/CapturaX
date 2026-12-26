# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 and T019 of phase 5. Tests now: Windows 1547
passed, Linux 1528, none failed; fmt and clippy (both systems) are clean; release build: see Next step.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T018: `Backoff` (`app/src/core/backoff.rs`): the owner asks `next_try` and `gives_up_at` for its
  timer, then calls `start_due` or `try_again`, and `try_failed` when a try ends. Steps count from the
  start of the try before; one that takes longer than its step is followed at once. Nothing uses it yet: an
  `expect(dead_code)` in `core/mod.rs` makes clippy fail until T021 removes it.
- T019: `SessionEvent::Error` carries `Failure { error, at, played }`; T021 starts a record only when
  `played`, from `at`. The monitor keeps the devices reported removed (`monitor::DEPARTED`), and the
  Windows error thread waits for that, 1 s at most, then reads the list as before.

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

T020 (`Hub`: reopen a device only if it is still lost, with all its taps), then T021 and T022. Read
[contracts/reconnection.md](contracts/reconnection.md) and "Reconnection" in
[data-model.md](data-model.md) first.

The release build on Windows was not run after T019: the maintainer's `capturax.exe` had a live with a
viewer. Run it with T020.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
