# Implementation Plan: Design System

**Branch**: `feat/20261229-220534-design-system` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/20261229-220534-design-system/spec.md`

## Summary

Complete the named values of `theme.slint`, build one element per kind in `app/ui/elements/`, move the app's interface and the viewer page to
them, and add two tests that fail on a value or a control made by hand. A page with every element, drawn to a picture without
opening a window, is how the maintainer validates the look at each step.

## Technical Context

**Language/Version**: Rust (workspace toolchain), Slint 1.18.1, TypeScript and CSS (viewer page)

**Primary Dependencies**: none new in the app. Tests only: `i-slint-compiler` `=1.18.1`, already built through `slint-build` (research R3)

**Storage**: N/A; no setting changes

**Testing**: `cargo test`, `node --test`, `slint-viewer --screenshot`

**Target Platform**: Windows and Linux; the viewer page in Chrome, Firefox and Safari

**Project Type**: desktop app with an embedded web page

**Performance Goals**: the preview no slower than `main` (SC-007)

**Constraints**: no change in settings, texts, shortcuts or keyboard order (FR-011); usable at 640 × 360

**Scale/Scope**: 32 component files (about 10,000 lines of Slint), `main.slint`, 868 lines of CSS

## Proof

| What | Ours | Proof | If it is false |
|---|---|---|---|
| Values as properties of a global | `Theme`, `Palettes` | source: Slint's own widgets (R1) | — |
| The mockup's colors reach the contrast | five pairs corrected | measured (R2) | — |
| Slint's parser reads our files | dev-dependency pinned | measured by a trial program (R3) | — |
| Exceptions that match nothing fail | one list | source: stylelint (R4) | — |
| A page drawn without a window | `slint-viewer --screenshot` | measured, 0.3 s (R5) | — |
| The picture matches the app | same renderer family | **measured** (T036, T037): the app looks as the pictures; `Raised` is known to differ (R5) | a difference shows only in the app; the foreground session (quickstart §3) finds it |
| The sliding fill costs the preview nothing | 220 ms animation | **measured** (R9, T038, T039) | the fill jumps, as today; found by SC-007 |
| Taller controls fit at 640 × 360 | 40 px controls, 56 px rows | **measured** (T035, T036) | more scrolling, or a compact row under a height; found by the pictures of each panel |

## Constitution Check

| Principle | Check |
|---|---|
| I. Preview latency | Pass. The preview path is not touched; budget: no worse than `main` by `ready_ms`, gaps and `repl`, panel closed and open, both systems (quickstart §4) |
| II. Simple by default | Pass. No option added; short texts kept; no decorative outline |
| III. One pipeline | Pass. Interface only |
| IV. Windows and Linux | Pass. Checked on both; no platform code |
| V. Private and safe | Pass. No new route on the live's server, no inline style on the page |
| VI. Portable | Pass. Nothing new ships |
| VII. Tested and readable | Pass. New rules as tests. The one dev-dependency is justified in R3 (purpose, license, upkeep) |

Checked again after the design: no change.

## Design decisions

1. **Order**: named values, then elements with their page, then each panel moved whole, then the viewer page, then the old pieces removed and the
   check made strict. The check exists from the start with a list of what is not moved yet; the list only shrinks.
2. **Validation as it is built**: after each group, the agent sends the pictures in both themes. The work goes on; a correction folds into its commit.
3. **Elements by folder** (R7): `elements/` may hold touch areas and keys; `components/` may not, except on the list.
4. **`Row` takes any control as its child**, so the twelve kinds of row become one; what is special stays in the control.
5. **One place for the tooltip delay**, used by every element, in place of the timer repeated in about ten files.
6. **Contrast before the mockup** (R2): menus keep `raised`; a chosen option has no hover tint; the red darkens under the pointer.
7. **Behavior before the mockup** (R8): the keys stay as they are.

## Project Structure

### Documentation (this feature)

```text
specs/20261229-220534-design-system/
├── spec.md  plan.md  research.md  data-model.md  quickstart.md  handoff.md
├── contracts/elements.md   # each element, what it replaces, when to use it
├── contracts/checks.md     # what the tests refuse
└── tasks.md                # next step (/speckit-tasks)
```

### Source Code (repository root)

```text
app/ui/
├── theme.slint             # every named value
├── elements/               # new: one file per element
├── components/             # panels, toolbar, layers, title bar, built from the elements
├── previews/elements.slint # new: the elements page (not shipped)
└── main.slint
app/src/ui.rs               # menu heights read from the theme
app/tests/
├── design_system.rs        # new
├── viewer_tokens.rs        # new
└── contrast.rs             # new pairs
viewer/style.css            # the app's names and values
docs/design-system.md       # new: the rules (FR-017), linked from AGENTS.md
```

**Structure Decision**: the existing layout, with `app/ui/elements/` added.

## Complexity Tracking

No violation.
