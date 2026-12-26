# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 to T021 of phase 5. Tests now: Windows 1562
passed, Linux 1543, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T021: `device_source` keeps one `Reconnection` per device; its tick gives `Command::Reopen`, which
  asks `Hub::reopen_lost`. The try ends with the session's events, or with `NotReopened` when the hub
  has no session of the device. `Note::DeviceRemoved`, told by the preview, ends the record.
- Until T022 and T023, a recording or a live already gets its device back by itself. The preview
  does not: a record it alone waits for makes tries that open nothing.
- Two `expect(dead_code)` make clippy fail until they are removed: `Backoff::try_again` (T022) and
  `Event::PreviewLeft` (T023, told when the preview leaves `Reconnecting` without playing).
- Each new test was run once with its rule broken and failed.
- No signal and Blocked during the tries were not in the data model: now they are.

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

T022 (the order of one try): the tick tells a note instead of `Command::Reopen`; `route.rs` gives it to
the preview, then to `device_source`, whose event gives `Reopen`. **Try again** while reconnecting uses
`Backoff::try_again` and the same note. Then T023, which also needs a note for the 60 s: today
`try_due` only drops `preview_until`. Read [contracts/reconnection.md](contracts/reconnection.md) first.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
