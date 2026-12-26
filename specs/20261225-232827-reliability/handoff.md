# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 6 are done (T001 to T031; T014 was dropped): a lost video device and, on Windows, a reset
audio device come back by themselves. Phase 7 (encoders) is done (T032 to T034) and
so is Phase 8 (T035, T036). Phase 9 (the live's server) has T037 to T040. Tests now: Windows 1635 passed, Linux 1609, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T040: past 112 of 128 connections only a valid key (`k=`, any route) is served, `503` for the others;
  past 96 a request has 1 s, also one already awaited; at 128 the connection waiting the longest closes
  without an answer. "Waiting" includes one that sent only a part of its request, and one kept open
  between requests; a password held 2 s is in progress.
- The closed one gives its place at once (`Phase::Closed` in `Connections`, `server.rs`); its thread ends
  right after. A client past its 64 gets `429` first, so it never costs another one its connection.
- Six new tests, one of them in place of the old 128 test; each of seven broken variants fails at
  least one (FR-027). 12 repeats of the crate's tests: none failed.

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

T041 (SC-006 against a running server) in `crates/live/tests/server.rs`: the table full, wrong
passwords past the limit and places nearly gone; a viewer from another network plays within 5 s and one
already watching sees no gap. Quickstart and rule 5 of `contracts/server-limits.md`. Mind: the page's
own files and `/api/status` are asked without a key, so past 112 a viewer who has none yet gets `503`
until places free up (idle ones within 1 s); the test should start such a viewer from the page.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
