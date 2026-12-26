# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 to T022 of phase 5. Tests now: Windows 1567
passed, Linux 1548, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T022: a try that starts tells `Note::TryDevice`; `route.rs` gives it to the preview
  (`Event::TryDevice`), then to `device_source` (`Event::Reopen`, which gives `Command::Reopen` unless
  the record ended meanwhile). `Note::TryDeviceAgain` is **Try again** while reconnecting: the next
  try is now, by the same way.
- Until T023, the preview takes a try while it shows **Failed** for that device, so it already comes
  back by itself, but shows Opening and Failed at each try. Its **Try again** still opens at once by
  itself, as before.
- T023 removes two `expect(dead_code)` (clippy fails once their variants are used): `Note::TryDeviceAgain`
  (`core/mod.rs`) and `device_source`'s `Event::PreviewLeft`.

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

T023 (`Reconnecting` in `preview/logic/machine.rs`): entered from `Playing` on a `Failed` error. Its
**Try again** tells `Note::TryDeviceAgain`, and leaving it without playing tells `Event::PreviewLeft`
through a new note. `Event::TryDevice` there tests for **Failed** today: it must take `Reconnecting`,
stay in it while the try opens, and still take **Failed** after the 60 s for a recording's or a live's
device. The 60 s also need a note: today `try_due` only drops `preview_until`. Read
[contracts/reconnection.md](contracts/reconnection.md) and the data model's "Preview state" first.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
