# Handoff: Design System

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-220534-design-system` (pushed, pull request #22)

## State

T001 to T043 are done: every control of the app comes from `app/ui/elements/`, every value from `app/ui/theme.slint`, the viewer
page has the same names and values, the checks are strict, and the app in use and the preview were compared with the build before on both
systems. What is left: the maintainer's review and merge of #22, and the clean-up after it (T044).

## Done in the last session

- The independent review's faults, the toolbar's selects, and the **REC** tag in red (it had stayed orange, against FR-003).
- T036 to T039: [measurements.md](measurements.md).
- T042: README, AGENTS and the roadmap, with what #17, #19 and #22 can count on.

## Decisions

Taken by the agent, open to correction:

- Bubbles and notices stand 12 px from the video's edge (they stood 20): the mockup's distance, in line with the docks.
- The buttons of the docks' popovers have the panel size (40 px), as in the footers.
- The link of **Access** keeps its place in the row; the mockup's other layout stays out.
- The viewer page's sliding fill needed its position from `viewer/src/settings.ts`.
- The title bar's window buttons, the recording dot's blink, a bubble's drag and the audio list's grip stay by hand, each on the exceptions list
  of `app/tests/design_system.rs` with its reason.

Differences from the mockup, for contrast or for unchanged keys: research R2 and R8.

- The maintainer saw the app on 2026-12-30: the screens are not the mockup's yet. Decided: the toolbar's selects are fixed here; the arrangement
  of the screens goes to #17, listed there item by item.
- The toolbar's selects have a color of their own, `bar`, more opaque than the docks' `panel` (research R8).

## Open questions

None. The maintainer approved the look on 2026-12-30 (T040), with the menus widened to fit their texts (research R8). The two reds, one per
theme, are the mockup's.

## Next step

When the maintainer asks, merge #22 with squash, follow `main`'s run to its end, then T044: `../CapturaX-before` on both PCs, the clones on
`C:`, `scratch/`.

The first run of #22 failed on Windows by a crash in the recording's tests, code this branch does not change; the rerun passed. It is #23 in
the roadmap.

Disk `D:` of the Windows PC stalled for minutes under the builds and Windows logged retried reads and writes on it (`disk` event 153, on 2026-12-20, 21
and 29). Builds of this spec ran in clones on `C:`.
