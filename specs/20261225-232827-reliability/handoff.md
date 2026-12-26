# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 4 are done (T001 to T017; T014 was dropped), and T018 to T023 of phase 5. Tests now: Windows 1575
passed, Linux 1556, none failed; fmt, clippy (both systems) and the Windows release build are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T023: `PreviewState::Reconnecting(id)`, entered when a session that played fails with `Failed`. It stays
  while a try opens the device. **Try again**, or picking the same device, tells `Note::TryDeviceAgain`;
  leaving it for anything but Playing tells `Note::PreviewLeftDevice`.
- The 60 s: `device_source` tells `Note::PreviewGaveUp` and the preview shows Failed.
- The preview takes tries only while Reconnecting, not in Failed as planned: it would have opened and
  failed every 5 s beside the recording. When the device plays again without it, `Note::DeviceBack`
  has it join, also from In use or Blocked.
- In the tray the tries end for the preview; the device opens again when the window is shown.
- Until T024, `view/ui.rs` shows Reconnecting with Failed's text.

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

T024 (what Reconnecting shows): its own arm in `state_message`'s match in `app/src/features/view/ui.rs`,
the texts of FR-025 in `app/ui/texts.slint` and `capturax.po`, **Try again** in `app/ui/main.slint`, and
`app/ui/previews/state-message-preview.slint`. The name already comes from `view/logic.rs`.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
