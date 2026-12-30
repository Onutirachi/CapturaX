# Contract: Checks

All run with `cargo test` on both systems. Each failure names the file, the line, the value and what to use.

## `app/tests/design_system.rs`

Reads `app/ui/main.slint`, `components/` and `elements/` as a syntax tree. `theme.slint` is the source; `previews/` is only compiled.

| Rule | Where | Fails on |
|---|---|---|
| Colors | everywhere | a color literal, a named color other than `transparent`, or a color made by `rgb()`, `rgba()`, `hsv()` or `oklch()` |
| Corners | everywhere | a number other than 0 in a `*radius*` property, unless it derives from the element's own size (`self.height / 2`) |
| Text | everywhere | a number in `font-size` |
| Spacing | everywhere | a number other than 0 in `padding*` or `spacing`, or in a property a component declares with `pad`, `padding`, `spacing`, `gap` or `margin` in its name |
| Opacity, duration | everywhere | a number other than 0 or 1; a literal time in `animate` or a `Timer` |
| Heights | `components/`, `main.slint` | a number in the `height` or `min-height` of an element |
| Hand-made controls | `components/`, `main.slint` | `TextInput`, `FocusScope`, or a `TouchArea` with a `clicked` handler |
| On the page | `elements/` | an exported element that `previews/elements.slint` does not use |
| Not moved yet | the list, until T033 | more left than its count, or fewer: the count only goes down |
| Pages compile | `previews/` | an error in any page |
| Exceptions | the list | an entry with no reason, or that matches nothing |

Each rule has a test with a planted fault (SC-003).

## `app/tests/viewer_tokens.rs`

- Every named value of `viewer/style.css` has the app's name and value, in the light block and in both dark blocks.
- Below them, no color literal and no number in `border-radius`, `font-size`, `padding`, `gap`; the page's own exceptions on a list with
  the same rules.

## `app/tests/contrast.rs`

`PAIRS` holds every pair of [research R2](../research.md) and those of the new colors.
