# Handoff: Design System

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261229-220534-design-system` (local, not pushed)

## State

T001 to T034 are done: every control of the app comes from `app/ui/elements/`, every value from `app/ui/theme.slint`, the viewer page has
the same names and values, and the checks are strict. What is left is proof, approval and the pull request (T035 to T044).

## Done in the last session

- All the elements, their page and [the rules](../../docs/design-system.md); then the panels, the window and the viewer page; the old components
  and names removed.
- T035 on Windows: [measurements.md](measurements.md). The Linux half and the independent review (T041) were started.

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

The maintainer's approval of the look (T040): the pictures are in `scratch/design-system/`.

## Next step

1. T037 and T039 on Linux, over SSH.
2. T036 and T038 with the maintainer's go: one foreground session on Windows.

Disk `D:` of the Windows PC stalled for minutes under the builds and Windows logged retried reads and writes on it (`disk` event 153, on 2026-12-20, 21
and 29). Builds of this spec ran in clones on `C:`.
