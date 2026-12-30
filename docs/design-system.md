# CapturaX design system

The values and the elements every screen is made of. Read this before drawing anything in `app/ui/` or
`viewer/`.

- **Values**: `app/ui/theme.slint` (`Theme` and the two `Palettes`), the only place where a color, a corner, a
  spacing, a height, a text size, an opacity or a duration is written. The viewer page has the same names and
  values at the top of `viewer/style.css`.
- **Elements**: `app/ui/elements/`, one file per kind. Panels, docks and menus in `app/ui/components/` are made
  of them.
- **The page**: `app/ui/previews/elements.slint` shows every element, variant and state in both themes:

  ```sh
  slint-viewer --component ElementsDark app/ui/previews/elements.slint
  slint-viewer --component ElementsLight --screenshot light.png app/ui/previews/elements.slint
  ```

- **The checks** (`cargo test`): `design_system` (nothing written by hand, no control drawn outside the elements,
  every element on the page, every preview page compiles) and `contrast`.

## Which element

| Need | Element |
|---|---|
| An action | `Button`. `main`: what the area exists for, once per area. `secondary`: the others. `quiet`: repeated in a list, or beside another. `stop`: only to end a recording or a live. `tool`: in a dock or the toolbar, `active` while what it turns on is on |
| On or off, at once | `Toggle` |
| One of two or three short choices | `Segmented` |
| One of more, or of long ones | `Select`, which opens a `Menu` |
| An amount seen or heard while it changes | `Slider`, alone or in a `Popover` |
| A text or a number to type | `TextField` |
| A setting: its name and its control | `Row`, with the control as its child |
| One of a list of devices, inputs or apps | `ListItem` |
| A screen or a window, by its picture | `SourceCard` |
| Changing what is shown below | `Tabs`, never `Segmented` |
| The parts of a panel | `Category`, `ColumnHeads`, `PanelFooter` |
| A problem, or a result, that stays while it is true | `Alert`, where it matters |
| Something that just happened | `Notice`, over the window |
| Nothing to show, or it did not work | `StateMessage`, `compact` inside a panel |
| What a control does, when its icon does not say | its `tooltip` |
| A control that cannot change now | `locked` with its reason (`locked-tip`), its value still read; `enabled: false` when it does nothing at all |

An element holds its own keys, focus ring and tooltip. A panel gives it values and answers its callbacks; it
never draws a `TouchArea` or a `FocusScope` of its own.

## What each color means

| Color | Meaning |
|---|---|
| `accent` (full orange) | the main action, once per area, and the filled part of a slider |
| `accent-soft` (soft orange) | chosen or on, and a row under the pointer |
| `accent-mark` | the icon, mark or knob of what is chosen or on, and the focus ring. Never text: the light theme's falls below 4.5:1 |
| `selected-text` | the text of what is chosen |
| `bad-fill` (red fill) | recording, live and stop. Nothing else is filled in red |
| `ok`, `warn`, `bad` | a result: it worked, it works with a reservation, it failed. Their `-soft` tones fill an alert or a state tag, on `raised` only |
| `text`, `text-muted`, `text-faint` | what is read first, what explains it, what is off or gone |
| `deep`, `base`, `raised`, `top` | the ground, from the window to a control: a control is one step above what it sits on |
| `panel`, `bar` | over the video: the docks; the toolbar's selects, more opaque for their small text |
| `hover`, `press` | laid over a surface under the pointer. What is chosen takes neither |
| `brand` | the logo's X and a bubble's pin |

Text keeps 4.5:1 and an icon 3:1 on every ground it is used on, in both themes. A new pair goes into
`PAIRS` in `app/tests/contrast.rs`.

## Measures

- Spacing is 2, 4, 6, 8, 12, 16 or 24 px. A drawing that needs another one is probably wrong, not the scale.
- An inner corner is the outer one less the padding between them: a dock of 24 with 8 around its buttons gives
  16.
- A control is 32 px high inside a notice or an alert, 40 in a panel, 48 in a dock or the toolbar.
- A row is at least 56 px, 64 with a second line. A text that wraps makes it taller; nothing is cut.
- A color changes in 160 ms, a thing moves in 220 ms, a dock comes and goes in 300 ms.

## Adding an element

1. Look for one that already does it: a new variant of an element is better than a new element.
2. Write it in `app/ui/elements/<name>.slint`, with named values only, its keys, its focus ring, its tooltip and
   its accessible role, name and state. Give it `pose`, so the page can draw it under the pointer or in focus.
3. Add its section to `app/ui/previews/elements.slint`, with every variant and state.
4. Look at the page in both themes, then add it to the table above.

A new value goes into `Theme` with a comment on when to use it, only when no value there serves.

## Adding an exception

Some measures belong to one place: the app's logo, a drawing, what follows the operating system. Add an entry to
`EXCEPTIONS` in `app/tests/design_system.rs` with the file, the component, the element, the property and the reason. An entry with no
reason, or that no longer matches anything, fails the check.
