# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 5 are done (T001 to T026; T014 was dropped): a lost video device comes back by itself.
Phase 6 (Windows audio) has T027 to T029. Tests now: Windows 1599 passed, Linux 1572, none failed; fmt, clippy (both systems) and the Windows
release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T029: a preview side that is `Reset` shows Reconnecting and is tried at 1, 3, 8, 13 s... on the same
  device and in its mode, each side with its own times. In use ends the tries; after 60 s the input or
  the default output fails, and a chosen output gives way to the default. `Removed` ends them at once.
- The doubt about the service restart: a reopen told "invalidated" by a device that stays is now
  `Reset`, a try that failed, so it does not end the tries (research R3). A first open still gives `InUse`.
- `ui.rs` had to name the new state to compile, so the tag, the card and **Try again** of T031 are
  written, with T024's texts (pt-BR too). Nobody has seen them on screen yet.
- Proven by unit tests with simulated time only: no real service restart or sample rate change was run.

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

T030: `InputHub` (`app/src/features/inputs/logic/hub.rs`) uses `Backoff` with no limit in place of
`RETRY`. A record must outlive the capture's reopening until its samples come (each try is a new
capture), or every failed try would start again at 1 s. Then T031: only the look of the tag and card is
left to check.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
