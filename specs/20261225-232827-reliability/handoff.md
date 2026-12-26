# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 3 are done (T001 to T011), and T012, T013, T015 and T016 of phase 4. Tests now: Windows 1532
passed, Linux 1513, none failed; fmt, clippy (both systems) and the release build (Windows) are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T016: Stop marks the end; the feeder ends the file by itself, at the first of: a frame captured
  after Stop, the slot of Stop's moment sent, or 100 ms. It never blocks. A live does not wait.
- The app let the video source go before the end of stream, so no late frame could come. Now
  `Note::RecordingStopping` lets only the sound's taps go, then Stop; the source goes once the file is
  finished (`RecordingReleasing`), so a device stays open for that moment more (research R4).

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

T017 (SC-003's test), which ends phase 4. Frames held back by different times need more than
`Time::Simulated`'s fixed delay: give each push its own arrival. A simulated Stop ends at the last frame
pushed, without waiting.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
