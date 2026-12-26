# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 6 are done (T001 to T031; T014 was dropped): a lost video device and, on Windows, a reset
audio device come back by themselves. Phase 7 (encoders) is done (T032 to T034) and
so are Phase 8 (T035, T036) and Phase 9 (the live's server) with T037 to T041. Tests now: Windows 1636 passed, Linux 1610, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T041: `a_viewer_joins_and_another_sees_no_gap_during_an_attack` (`crates/live/tests/server.rs`), on a
  running server: 4,200 addresses seen, wrong passwords past the limit and going on, 126 connections that
  never finish their request, 64 of them reopened all along. A friend with no key plays in about 3.1 s
  (1 s refused, 2 s of late password); the viewer already watching gets every chunk in order, with no
  wait over about 0.1 s.
- Not in it: IPv6 networks (a PC has one IPv6 loopback address; the `clients.rs` and `server.rs` unit
  tests cover the /64) and a full table of wrong passwords (`viewers.rs` unit tests).
- 12 repeats beside the whole check: none failed. Four broken variants each fail (FR-027): a full table that
  refuses, 5 s kept when crowded, no late answer, a connection in use closed as if waiting.
- The attack's sockets are reset when dropped: closed the usual way they used up the ports of Windows
  and failed other tests.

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

Phase 10 (US5): T042, `blocked_cameras()` in `crates/platform/src/camera.rs` and `linux/camera.rs`
(research R10), tested on a folder of sample files.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
