# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 to T020 of phase 5. Tests now: Windows 1551
passed, Linux 1532, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T020: `Hub::reopen_lost` (`app/src/services/sources.rs`) is the try's last step: it opens a device
  only while `Hub::is_lost`, with all its taps. One lost to No signal is left to `retry_signal`, which
  the router already asks for after each such error, so the two never answer for the same loss.
- `reopen_lost` is not used yet: an `expect(dead_code)` on it makes clippy fail until T021 removes it,
  as the one of `Backoff` in `core/mod.rs`.
- Rule 7's test runs 500 fixed pseudo-random sequences of 40 events; it fails without the "still lost"
  check.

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

T021 (the Reconnection records in `device_source`, with their timer), then T022. It uses `Backoff`,
`Hub::reopen_lost` and `Failure` (a record starts only when `played`, and counts from `at`); T018 and
T019 in the history say how. Read [contracts/reconnection.md](contracts/reconnection.md) and
"Reconnection" in [data-model.md](data-model.md) first.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
