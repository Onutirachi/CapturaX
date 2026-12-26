# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 5 are done (T001 to T026; T014 was dropped): a lost video device comes back by itself.
Phase 6 (Windows audio) has T027 and T028. Tests now: Windows 1587 passed, Linux 1561, none failed; fmt, clippy (both systems) and the Windows
release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T028: an exclusive output writes only when the device asks; 20 waits of 100 ms in a row without it
  are `Reset` (`Gone` when the endpoint left). A lost device is still told within 100 ms.
- The first period is now filled with silence before the start, as Microsoft's sample does
  (research R3): without it a device could wait for a write that never comes.
- Proven by unit tests, and opened on one real output (Open checks); no real stall was provoked.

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

## Open checks

- T028 on a real device: on `Voicemeeter VAIO3 Input` the new code opened in `Exclusive` (48 kHz, 2 ms),
  48000 frames/s for 3 s, no error; the maintainer heard the tone clean.
- T028 on a hardware output: not done. The G533 answers `InUse` in shared mode too, so another program
  holds it (probably Voicemeeter, not proven). Needs an output nobody holds, with the maintainer's go:
  `cargo run -p capturax-platform --example audio_session -- --output-only --exclusive-out --output <id>`.

## Next step

T029 to T031. For T029: while the audio service restarts, an open can also get "invalidated" from an
active endpoint, which reads as `InUse`; check that it does not end the tries too early.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
