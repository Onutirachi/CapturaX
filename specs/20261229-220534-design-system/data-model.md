# Data Model: Design System

No saved data changes. These are the names in `app/ui/theme.slint`.

## Colors (`Palettes`, dark / light)

Unchanged: `deep`, `base`, `raised`, `top`, `hover`, `press`, `text`, `text-muted`, `text-faint`, `accent`, `accent-hover`,
`accent-ink`, `ok`, `warn`, `bad`, `bad-ink`, `notice-button`, `notice-button-hover`, `notice-button-text`, `panel`, `scrim`,
`shadow`, `ground-black`, `on-black-text`, `on-black-muted`, `info-bubble`, `info-text` and the 14 `tag-*`.

| Name | Dark | Light | Use |
|---|---|---|---|
| `brand` | `#ff7304` | `#ff7304` | the logo's X and a bubble's pin only |
| `bar` | `#0e0f13e0` | `#f7f8facc` | the toolbar's selects over the video: `panel`, more opaque (research R8) |
| `accent-soft` | `#ff73042e` | `#f26a002e` (was `24`) | chosen or on; a row under the pointer |
| `accent-mark` | `#ff7304` | `#c24e00` | chosen icon, switch knob, check mark, focus ring; never text in the light theme |
| `selected-text` | `#ff7304` | `#1c1e25` | text of a chosen option |
| `ok-soft`, `warn-soft`, `bad-soft` | the tone + `1f` | the tone + `1f` | an alert's or a state tag's fill, on `raised` |
| `bad-fill` | `#d63c34` | `#b42a23` | recording, live, stop |
| `bad-fill-hover` | `#c2332b` | `#9c211b` | research R2 |
| `bad-fill-press` | `#ad2b24` | `#861a15` | research R2 |
| `info-rec` | `#f46a62` | `#f46a62` | the recording and live dot in a bubble |
| `media-well` | `#111216` | `#111216` | behind a thumbnail |
| `window-close`, `window-close-press` | `#c42b1c`, `#a32417` | same | the title bar's close button |

Removed: `accent-text` (split into `accent-mark` and `selected-text`), `notice-warn`, `notice-bad` (now `*-soft`).

## Measures (`Theme`)

| Group | Names |
|---|---|
| Corners | `radius-tag` 4, `radius-inner` 8, `radius-control` 12, `radius-surface` 16, `radius-dock` 24 px |
| Spacing | `space-2`, `space-4`, `space-6`, `space-8`, `space-12`, `space-16`, `space-24` |
| Controls | `control-small` 32, `control` 40, `control-dock` 48 px |
| Rows | `row` 56, `row-detail` 64, `footer` 72, `menu-item` 40, `menu-item-detail` 48, `menu-header` 30 px; `menu-max` 440, the width up to which a menu grows with its texts |
| Icons | `icon-s` 16, `icon-m` 20, `icon-l` 24, `icon-xl` 48 px |
| Text sizes | `text-s` 12, `text-m` 14, `text-row` 15, `text-l` 18 px |
| Opacity | `disabled` 0.45, `locked` 0.7 |
| Durations | `quick` 160, `move` 220, `chrome` 300, `delay-open` 300, `delay-close` 400, `delay-tip` 500, `delay-hold` 500, `delay-result` 1500, `delay-light` 450 ms |
| Lines | `hairline` 1, `focus-ring` 2 px |

Removed: `radius-s`, `radius-m`, `gap-s`, `gap-m`, `gap-l`, `gap-xl` and the `Rows` global.

A row or a control may grow when its text wraps; the heights above are the least.
