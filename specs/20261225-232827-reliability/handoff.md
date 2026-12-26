# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 6 are done (T001 to T031; T014 was dropped): a lost video device and, on Windows, a reset
audio device come back by themselves. Phase 7 (encoders) has T032 and T033. Tests now: Windows 1610 passed,
Linux 1583, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T033: an encoder has 10 s to open, then 1 s to give a key frame (`encoders::check`). Each is checked on
  its own thread; one that never opens is left out and its thread abandoned. How and why: research R6.
- The encoders are checked in turn, so each stuck one delays the table by up to 10 s; the panel shows
  H.264 Software meanwhile.
- Tested with simulated encoders (opens in 3 s, never opens, encodes in 2 s) and this PC's real ones
  (same table as before). No stuck driver was provoked, and the panel was not watched in the app.

Before that: [handoff-history.md](handoff-history.md).

## Decisions

- The maintainer's decisions are in the spec's Clarifications.
- The agent's, open to correction, are in the plan's "Design decisions". The ones a user could notice:
  the audio follows the same 60 s as the picture; a device found in use stops the preview's tries, not
  a recording's.
- The `refresh.svg` icon of Reconnecting is the agent's choice, open to correction (T024).
- The maintainer asked about the third stream of one key: tab handover does not change. The limit is
  the server's, against programs that reuse a key; 2 because a handover overlaps for a moment.
- AMD, Intel and `d3d12*` encoders post no error of their own (research R6, "Limit found"): left as it is
  (the maintainer, 2026-12-26), with the general error and no **Try again**.
- The uncommitted `docs/roadmap.md` hunks (UI review: #10e's mockup, #18, #19) are not part of this
  spec: never stage them here.

## Open questions

None.

Not proven yet: modern standby, which no PC here has (plan step 10).

## Open checks

- T028 on a real device: on `Voicemeeter VAIO3 Input` the new code opened in `Exclusive` (48 kHz, 2 ms),
  48000 frames/s for 3 s, no error; the maintainer heard the tone clean.
- T028 on a hardware output: not done. The G533 answers `InUse` in shared mode too, so another program
  holds it (probably Voicemeeter, not proven). Needs an output nobody holds, with the maintainer's go:
  `cargo run -p capturax-platform --example audio_session -- --output-only --exclusive-out --output <id>`.

## Next step

T034 (only a failure that repeats leaves the encoder out; **Try again** skips a passing one once).

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
