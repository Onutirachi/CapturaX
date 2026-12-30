# Research: Design System

States: **source** (opened in this work), **measured** (test and result), **assumed** (neither yet).
Slint is 1.18.1 (`Cargo.lock`). Firefox is read at commit `8afc9fca075bc49997797979259f4752d5fb6672`.

## R1. Where the values live

- **Decision**: `app/ui/theme.slint` stays the one source, completed with the missing names. Colors stay in `Palettes`;
  corners, spacings, sizes, text styles, opacities and durations are properties of the `Theme` global.
- **Others**: Slint's own widgets do the same: `FluentPalette` and `FluentFontSettings` are globals with one property per
  value, chosen by theme (**source**: slint v1.18.1, `internal/compiler/widgets/fluent/styling.slint`: `export global
  FluentPalette`, `out property <brush> background: dark-color-scheme ? #1C1C1C : #FAFAFA;`). Firefox keeps JSON and
  generates each platform's file with Style Dictionary (**source**: `toolkit/themes/shared/design-system/docs/
  README.design-tokens.stories.md`: "The CSS design token files in that folder come from the JSON files").
- **Why ours differs from Firefox**: two consumers and about 90 values. A generator adds a build step and a third file; a
  test that compares the two (R6) gives the same guarantee.

## R2. The mockup's contrast

**Measured** on 2026-12-29 with the WCAG formula of `app/tests/contrast.rs`, over the mockup's `tokens.json`. The approved
colors pass at rest, with these exceptions, all in states the mockup does not draw together:

| Pair | Ratio | Minimum | Decision |
|---|---|---|---|
| Dark, chosen orange text on `top` + soft orange (a menu's chosen item) | 4.03 | 4.5 | menus stay on `raised`, as today: 4.59. The mockup puts them on `top` |
| Dark, the same with the hover or press tint | 2.80 to 4.07 | 4.5 | a chosen option takes no hover or press tint: it is already chosen |
| Dark, white on the new red with the light hover or press tint | 4.20, 3.91 | 4.5 | hover and press darken it: `bad-fill-hover` `#c2332b` 5.52, `bad-fill-press` `#ad2b24` 6.67; in the light theme `#9c211b` 7.93 and `#861a15` 9.67 |
| Dark, red text on `top` + soft red | 4.09 | 4.5 | soft red only on `raised`: 4.69 |
| Dark, example text in a field under the pointer | 3.76 | 4.5 | it takes `text-muted` then: 5.02 |

Today's white on red in the dark theme is 2.96, so the fault the mockup named is real. A toggled dock tool keeps its tints:
its icon needs 3:1 and has 3.16 (dark) and 3.05 (light) pressed. Every pair goes into `PAIRS` of `contrast.rs`.

## R3. How the check reads the interface

- **Decision**: a test in `app/tests/design_system.rs` that walks Slint's own syntax tree, with `i-slint-compiler`
  `=1.18.1` as a dev-dependency.
- **Measured**: a trial program with `parser::parse_file` read `main.slint` and the 32 component files and found, by element and property:
  37 corner, 134 spacing, 5 text size, 19 opacity, 102 height and 8 color literals; 50 `TouchArea`, 16 `FocusScope` and 4
  `TextInput`. That is more than the spec's count (23, 117, 3), which was a text search: it missed the numbers inside
  expressions such as `a ? 12px : 0`. The tree is what counts from here on.
- **Others**: Firefox checks its CSS on the parsed tree too, by property, each with the kinds of token it takes, and
  suggests the right one (**source**: `tools/lint/stylelint/stylelint-plugin-mozilla/rules/use-design-tokens.mjs`:
  `root.walkDecls(decl => {`, "should use … design token"; `config.mjs`: `tokenTypes: ["border-radius"]`, `allow: ["0"]`).
- **Cost**: the crate is already compiled, through `slint-build`. Its README says "This crate should **not be used directly**" and that
  it "can only be used with `version = "=x.y.z"`" (**source**). So the pin moves with each Slint update; a mismatch fails
  to build the tests, never the app. License GPL-3.0-only among its options (**source**: its `Cargo.toml`).
- **Alternative**: a text scan, as `app/tests/i18n.rs` does. Rejected: it cannot tell which element a line belongs to.

## R4. Exceptions

- **Decision**: one list in the test, by file, element and property, with a reason; an entry that matches nothing fails.
- **Others**: stylelint has the same as `reportNeedlessDisables`: "Report `stylelint-disable` comments that don't actually
  match any lints" (**source**: stylelint 16.10.0, `docs/user-guide/options.md`). It keeps them as comments in the file; ours is
  one list, as `platform_boundary.rs` and the spec's FR-015 want.

## R5. The elements page

- **Decision**: `app/ui/previews/elements.slint`, opened with `slint-viewer`, as the five preview pages that exist.
  `app/build.rs` compiles only `ui/main.slint`, so it never ships (**source**: `app/build.rs`, `compile_with_config("ui/main.slint"`).
- **Others**: Firefox uses Storybook "to document our design system, reusable components" (**source**:
  `browser/components/storybook/docs/README.storybook.stories.md`).
- **Measured**: `slint-viewer --component <name> --screenshot <png> <file>` draws a page to a file in 0.3 s without opening a
  window. So the look is checked, and shown to the maintainer, without taking the screen.
- **Found**: in that picture the panels have no fill: `Raised` draws an image made in Rust, empty in the viewer. `Raised`
  draws a plain rectangle when the image is empty.
- The test of R3 also compiles every preview page (`compile_syntax_node`, **source**: `i-slint-compiler` `lib.rs:357`), since nothing checks
  them today.

## R6. The viewer page

- **Decision**: the values stay at the top of `viewer/style.css`, with the names of `theme.slint`. A test,
  `app/tests/viewer_tokens.rs`, compares every one with the app's in both themes, and refuses literals in the rules below
  them. It follows `app/tests/glow_values.rs`, which compares the page's ambient light with the app's in the same way.
- The dark values are written twice (the browser's choice and the viewer's); the test checks both blocks.
- No new file served: the live's server has a fixed list of routes (**source**: `crates/live/src/assets.rs`).

## R7. Structure

- **Decision**: elements go to `app/ui/elements/`, one file each; panels, toolbar and window parts stay in
  `app/ui/components/`. The folder is what tells the check where a `TouchArea`, a `FocusScope` or a `TextInput` may be.
- **Reason**: a rule by folder needs no list of files to maintain.

## R8. Differences from the mockup kept on purpose

- Slider: today's keys stay (arrows 5, Home, End). The mockup says 1 for the arrows and 5 for Page Up and Down; FR-011
  asks for no change in the keys.
- The toolbar's selects take `bar`, the docks' `panel` made more opaque (dark 88 %, light 80 %; `panel` is 72 and 77 %). **Measured** with
  R2's formula, over a white and a black video: on `panel` the title has 3.41 (2.82 under the pointer) in the dark theme and 4.24 under the
  pointer in the light one, below 4.5, and the red alert icon 2.18, below 3. On `bar` the lowest are 4.60 and 3.32.
- Menus on `raised` (R2). Drawn dot in the bubbles, notices above the panels, scrolling, long names: #17.
- A menu's item heights are written in Slint and again in Rust (`MenuRow::height`, `app/src/ui.rs`, "Must match"). Rust reads
  them from the `Theme` global instead, since they change here (36 to 40 px, 2 to 4 px between items).

- Menus had a fixed width (320 px from the toolbar and the panels): the code asked for the items' own width, but Slint leaves a conditional
  item out of its parent's size (**source**: `i-slint-compiler` 1.18.1, `passes/default_geometry.rs:212`, "we should ideally add runtime code to
  merge layout info of all elements that are repeated"). With this spec's check mark column the resolutions of the **Mode** menu were cut
  (maintainer, 2026-12-30). The item is now in a layout of its own, which counts it, and the menu grows up to `menu-max`; longer names end in
  an ellipsis as before. **Measured** with a list of eight modes and a scroll mark: cut at 320 px, whole now.

## R9. Motion

- The interface has no setting for reduced motion, and Slint 1.18.1 does not tell the system's (**measured**: no such name in
  `i-slint-core`, `i-slint-compiler` or the winit backend). Nothing is added; the viewer page follows its browser.
- **Measured**: the segmented control's sliding fill costs the preview nothing. Only it is redrawn, for 220 ms, on the UI's own
  thread. T038 and T039 (measurements.md): changed every second during the runs, on both systems, the video's medians are the same as
  before and no frame was replaced; the interface's own drawing peaks higher.
