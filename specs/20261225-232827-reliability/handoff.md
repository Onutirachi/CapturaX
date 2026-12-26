# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 6 are done (T001 to T031; T014 was dropped): a lost video device and, on Windows, a reset
audio device come back by themselves. Phase 7 (encoders) is done (T032 to T034) and
T035 of the next one. Tests now: Windows 1614 passed, Linux 1588, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T035 (Linux): a PipeWire that does not answer at start is tried every 1 s, like one lost later. The
  thread ends only if its loop (or PipeWire's own client setup) cannot be made.
- New `AudioEvent::Connected(bool)`, sent only when it changes: false comes before the endpoints are
  `Removed`, true once the new server has answered, before `Listed` or `Added`. A healthy start sends none.
- The app does not show it yet (`AudioController` ignores it): that is T036.
- `--list-devices` without PipeWire says "PipeWire is not running" at once, not after its 10 s wait.
- `crates/platform/tests/pipewire_connection.rs` runs a private PipeWire with no devices: missing, started,
  killed, started again. It fails without the fix (FR-027). CI installs no server, so there only the
  missing one is tested. Not run in the app: that is quickstart rows 10 and 11.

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

T036 (the Unavailable state, from `Connected`). A side also reports `Failed` when the connection is lost,
after `Connected(false)`: the state must win over it, and the sound must come back by itself on
`Connected(true)` and the endpoints after it. Research R7.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
