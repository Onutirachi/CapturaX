# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 6 are done (T001 to T031; T014 was dropped): a lost video device and, on Windows, a reset
audio device come back by themselves. Phase 7 (encoders) is done (T032 to T034) and
so are Phase 8 (T035, T036) and Phase 9 (the live's server) with T037 to T041. Phase 10 is done (T042 to T048): every fix is in. Tests now: Windows 1657 passed, Linux 1633, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T048: on Windows the tray icon and its menu run on a `tray` thread of their own, so an open menu no longer
  stops the app (research R11, "As built (T048)"). Dropping the tray closes an open menu and waits.
- Four new tests, with a simulated menu; each of four broken variants fails one (FR-027). Quickstart
  step 5 passed in the real app: [measurements.md](measurements.md), "Tray menu open (SC-007)".
  Script: `scratch/t048-menu.py`.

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

## Known limit

Two or more networks that keep more than 112 connections open all the time keep out a friend who has no key
yet: the page gets `503` (contracts/server-limits.md, by design). Who has a key still gets in. One network
cannot do it: its share is 64. Read from the code, not measured.

A camera that is allowed while another one plays is listed only once the preview waits for a device, or at the
next start (Linux, T043): nothing tells the app of it, and FR-023 does not ask for it.

## Open questions

None.

Not proven yet: modern standby, which no PC here has (plan step 10); reports about it differ
(research R11, "As built (T046)").

## Open checks

- T028 on a real device: on `Voicemeeter VAIO3 Input` the new code opened in `Exclusive` (48 kHz, 2 ms),
  48000 frames/s for 3 s, no error; the maintainer heard the tone clean.
- T028 on a hardware output: not done. The G533 answers `InUse` in shared mode too, so another program
  holds it (probably Voicemeeter, not proven). Needs an output nobody holds, with the maintainer's go:
  `cargo run -p capturax-platform --example audio_session -- --output-only --exclusive-out --output <id>`.

## Next step

Phase 11, the final checks on the Linux PC (T049 to T051), starting with T049: quickstart parts 1 and 2.
Part 1 passed there on T048's code; part 2 (under load, `r-load.sh`) is left. Then Phase 12 on Windows. Tell
the maintainer before any foreground check.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load), `t047-app.sh` (the app through a pause and two sleeps on the Linux
PC, about 70 s). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
