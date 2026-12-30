# Feature Specification: Design System

**Feature Branch**: `feat/20261229-220534-design-system`

**Created**: 2026-12-29

**Status**: Scope answered by the maintainer (2026-12-29); the look is validated as it is built

**Input**: User description: "Design system (see docs/roadmap.md #10e and its mockup): tokens (colors, corners,
spacing, sizes), one reusable element per kind (buttons, text fields, selects, switches, segmented controls), a
page showing every element in both themes, and a test that fails on a one-off element. The existing panels move to
it; the fixes of #17 come after and use it."

## Context

Each new panel brought its own pieces. The same button, field or row exists several times, with heights, corners
and shades that differ for no reason, and every new screen adds another. The next specs with an interface
(#22 Screen readers, #17 UI review, #14, #16) would each have to touch every copy.

The [design system mockup](https://claude.ai/artifact/8vqBei9MTUV1fKnaVRsz2e) (private to the maintainer, approved on
2026-12-22, in Portuguese) is the reference for every value, measure and state. What this spec takes from it is
written here, so the work does not depend on the link. Where the two disagree, this spec wins.

Counted on 2026-12-29 in the app's interface, without the theme file and the preview pages: 23 corners, 117 spacings
and 3 text sizes written by hand, and 4 text fields written apart. The mockup also counted five different
opacities for "disabled" and five control heights.

## Clarifications

### Session 2026-12-29

- Q: Which elements? → A: Every kind the mockup found duplicated, not only the five named in the request.
- Q: The new scrolling and the long names that slide? → A: They stay in #17.
- Q: The viewer page? → A: Here, with a check that compares its values with the app's.
- The maintainer validates the look against the mockup while it is built, not only at the end.

### Session 2026-12-30

- Q: The app does not look like the mockup's screens. What enters here? → A: The toolbar's selects, which the mockup describes in the
  `Select` element. The rest goes to #17, item by item.

### What stays out

These appear in the mockup and stay in #17, since they change what a screen contains, not what an element is:

- the panels' larger size in a big window (up to 920 × 640; today at most 760 × 520);
- **Color range** and **Color standard** leaving the toolbar;
- the approved text changes, and the live's names (**Transmissão**, **Transmitir**);
- notices above an open panel, tooltips left on screen after a panel closes, and the other behavior items;
- the Log category;
- the arrangement of the sample screens (found 2026-12-30, comparing them with the app): the footers' and popovers' buttons with text,
  the **Access** rows, the icons that change, and the smaller differences listed in #17;
- the new scrolling (a bar always visible while there is more, fades at the edges, a smooth wheel) and the long names that
  slide to be read. The areas that scroll and the long names keep today's behavior.

The right dock and the info bubbles of the viewer page stay in #19, the viewer's choice of quality in #18, and the
controls found by a screen reader in #22 (the elements keep the names and roles they have today).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The same control looks and works the same everywhere (Priority: P1)

Someone uses Settings, Record, Stream, the toolbar and the docks. Every button, field, select, switch and segmented
control has the same height, corners, colors and keys wherever it appears. Full orange marks only the main action;
soft orange marks what is chosen or on.

**Why this priority**: it is what the person using the app sees, and the reason the panels have to move.

**Independent Test**: go through every panel, menu and dock in both themes and both languages, comparing each control
with the elements page, and use each one by mouse and by keyboard.

**Acceptance Scenarios**:

1. **Given** the three panels, **When** controls of the same kind are compared, **Then** they have the same height,
   corners, fill, text and states.
2. **Given** a panel with a main action, **When** it is open, **Then** only that action, and the filled part of a
   volume, use full orange; chosen options and switches that are on use soft orange.
3. **Given** a recording or a live running, **When** its red button or tag shows in the dark theme, **Then** its white
   text and icons reach the contrast minimum.
4. **Given** any control reached by keyboard, **When** the keys of its kind are pressed, **Then** it does what it does
   today, in every place it appears.
5. **Given** the settings saved by the current version, **When** the new one opens, **Then** every option shows and
   changes the same setting as before.

---

### User Story 2 - A new screen is built from existing pieces (Priority: P1)

A contributor or an agent building a screen finds, in one place, the named values and the element for each need, with
the rule for when to use it, and does not write a control of their own.

**Why this priority**: without it the copies come back with the next spec.

**Independent Test**: build a sample settings row and a footer with only the named values and the elements.

**Acceptance Scenarios**:

1. **Given** the rules, **When** a contributor needs a control, **Then** they find one element for it, its variants and
   when to use each.
2. **Given** one named value is changed, **When** the app is built, **Then** every element that uses it changes.

---

### User Story 3 - A one-off is caught before it is merged (Priority: P2)

Someone writes a color, a corner or a control by hand in a panel. The checks fail and say the file, the line and what
to use instead.

**Why this priority**: it keeps the result over time, but is worth nothing before the elements exist.

**Independent Test**: put one of each kind of one-off in a panel and run the checks.

**Acceptance Scenarios**:

1. **Given** a hand-written color, corner, spacing, text size or control height outside the design system, **When** the
   checks run, **Then** they fail with its file and line.
2. **Given** a control drawn by hand in a panel (its own text input, its own clickable box), **When** the checks run,
   **Then** they fail.
3. **Given** a measure that belongs to one drawing only (the watermark, the progress ring), **When** it is on the list
   of exceptions with its reason, **Then** the checks pass.
4. **Given** an exception whose case no longer exists, **When** the checks run, **Then** they fail, so the list only
   holds what is in use.

---

### User Story 4 - Every element seen on one page (Priority: P2)

The maintainer opens one page and sees every element, in each variant and state, in the dark and the light theme, to
judge a change without opening every panel.

**Why this priority**: it is how the maintainer approves the look, now and in later specs.

**Independent Test**: open the page and compare it with the mockup.

**Acceptance Scenarios**:

1. **Given** the page, **When** it is opened, **Then** both themes show side by side, or by a switch on the page, with
   every element, variant and state.
2. **Given** a new element without an entry on the page, **When** the checks run, **Then** they fail.
3. **Given** the app someone downloads, **When** it runs, **Then** the page is not part of it.

### Edge Cases

- The smallest window (640 × 360) with taller rows: every control stays reachable by scrolling, none is cut.
- Portuguese texts longer than the English ones: no control changes height or leaves its row.
- Screen scales of 125 %, 150 % and 200 %: edges and 1 px and 2 px lines stay sharp.
- A control that is both locked and has a value (during a recording or a live): the value stays readable, with the lock
  and its reason.
- A field with an error inside a row: the message shows without covering the next row.
- Motion turned off in the system: whatever moves changes at once, as far as the app already knows that setting.
- A theme change while a panel, a menu or a notice is open: every element changes together.

## Requirements *(mandatory)*

### Functional Requirements

**Named values**

- **FR-001**: Colors, corners, spacings, control and row heights, icon sizes, text styles, opacities and durations MUST
  each exist once, by name, with a note on when to use them, in both themes where they differ.
- **FR-002**: The values MUST be the mockup's:

  | Kind | Values |
  |---|---|
  | Corners | tag 4, inner 8, control 12, surface 16, dock 24 px |
  | Spacing | 2, 4, 6, 8, 12, 16, 24 px |
  | Controls | small 32 (inside notices), panel 40, dock and toolbar 48 px |
  | Rows | 56 px, 64 px with a second line |
  | Icons | 16, 20, 24, 48 px |
  | Text | 12, 14, 15, 18 px |
  | Opacity | disabled 0.45, locked 0.7 |
  | Durations | color 160 ms, movement 220 ms, docks 300 ms |

- **FR-003**: Each color MUST have one meaning: full orange for the main action (one per area) and the filled part of a
  volume or light slider; soft orange for chosen or on; the new red fill for recording, live and stop; green, yellow and red
  tones for results. In the light theme the chosen option's text is the normal text color.
- **FR-004**: Every text MUST reach a contrast of 4.5:1 and every control icon 3:1 in both themes, the red fill
  included, checked by the existing contrast test extended to the new colors.

**Elements**

- **FR-005**: There MUST be one element for each kind, replacing the copies:

  | Element | Replaces |
  |---|---|
  | Button (main, secondary, quiet, stop; with or without text; three sizes) | the action, icon and add buttons, and the one drawn in the Audio menu's notice |
  | Text field (icon, unit, inner button, error) | the settings row's, bitrate, password and program file fields |
  | Select | already one; takes the named values. In the toolbar each one floats by itself over the video, with no bar around them |
  | Switch | already one; soft orange when on |
  | Segmented control | already one; soft orange, and the chosen fill slides to the new option |

- **FR-006**: The other kinds written more than once MUST also become one element each:

  | Element | Replaces |
  |---|---|
  | Row (name on the left, any control on the right) | the switch, select, button, segmented, field, quality, endpoint, hotkey, folder, password and quality source rows, and the Stream panel's own Source row |
  | List item | the device, sheet and switch items |
  | Source card | the source and cast cards |
  | Popover | the opening and closing written twice, for Record and Stream and for the volume and the ambient light |
  | Slider | the volume's and the dock's, with their keys |
  | Alert (fixed, inside a panel or a menu) | the live link's card, the Audio menu's notice, the folder and hotkey warnings |
  | Notice (floating) | the settings and event notices |
  | State message (large over the video, compact in lists) | itself and the empty texts written by hand, with the same words as today |
  | Panel footer | the Record, Stream and audio sheet footers |
  | Column heads | the settings' and the audio list's |
  | Category, tabs, tag, tooltip, info bubble, dock, menu, progress ring | already one each in the app; they take the named values |

- **FR-007**: Each element MUST have every state its kind can take (normal, pointer over, pressed, keyboard focus, chosen
  or on, disabled, locked, error), and hold its own keys and tooltip behavior, so a panel does not write them again.
- **FR-008**: The title bar's window buttons MUST stay apart, since they follow the operating system.
- **FR-009**: Scrolling and long names MUST behave as today; #17 changes them, on these elements.

**Moving the interface**

- **FR-010**: Settings, Record, Stream, the menus, the docks, the toolbar and the notices MUST use the elements, and the
  replaced copies MUST be removed.
- **FR-011**: The move MUST NOT change any setting, option, text, shortcut or the order in which the keyboard goes
  through the controls.
- **FR-012**: The viewer page MUST take the same named values and the same measures for the elements it shares with the app
  (button, password field, switch, segmented control, select, slider, popover, panel, tooltip, progress ring, messages),
  keeping today's features, texts and behavior. An automated check MUST fail when a value of the page differs from the
  app's, or when a color, corner, spacing or text size is written by hand in the page.

**Page and checks**

- **FR-013**: A development page MUST show every element, variant and state in both themes, built from the same elements
  the app uses, and MUST NOT ship with the app.
- **FR-014**: An automated check, run with the others on both systems, MUST fail on a color, corner, spacing, text size
  or control height written by hand, and on a control drawn outside the elements, naming the file and the line.
- **FR-015**: Exceptions MUST be on one list, each with its reason; one no longer needed MUST make the check fail.
- **FR-016**: The check MUST fail when an element is missing from the page of FR-013.
- **FR-017**: The rules (which element for which need, what each color means) MUST be written in the repository, in
  English, and the agent guide MUST point to them.

### Key Entities

- **Named value**: a name, its value per theme, and when to use it.
- **Element**: a kind of control or surface, with its variants, states, keys and rule of use.
- **Exception**: a hand-written measure that is allowed, with its place and reason.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: No hand-written color, corner, spacing, text size or control height outside the design system and its list of
  exceptions (today, counted on the syntax tree: 37 corners, 134 spacings, 5 text sizes, 102 heights, 8 colors).
- **SC-002**: One element per kind in FR-005 and FR-006; none of the replaced copies left.
- **SC-003**: One planted fault of each kind in FR-014, FR-015 and FR-016 makes the checks fail, naming its place; the same
  checks pass once it is removed.
- **SC-004**: All color pairs in use reach the minimums of FR-004 in both themes.
- **SC-005**: Every control of the three panels, menus, docks and toolbar works by mouse and by keyboard as in the previous
  version, on Windows and Linux.
- **SC-006**: Every panel is usable at 640 × 360 and in a large window, in both themes and both languages, with no text or
  control cut.
- **SC-007**: The preview is not slower: its latency and lost frames, with a panel closed and with one open and in use, are
  no worse than the previous version's beyond the variation between two runs of that version, on both systems.
- **SC-008**: The maintainer approves the elements page, the panels and the viewer page in both themes.
- **SC-009**: The viewer page plays, asks for the password and changes its settings as in the previous version, in Chrome and
  Firefox and at a phone's width, and shows the app's colors and measures in both themes.

## Assumptions

- The mockup's approval of 2026-12-22 covers the look: no new mockup is needed, except for something it does not draw.
- The mockup's colors were measured in the plan: they pass at rest, and five pairs under the pointer or on a menu were
  corrected ([research R2](research.md)).
- Sliding and fading parts of the interface are assumed cheap enough for the preview. If SC-007 shows otherwise, the
  movement is dropped and the value changes at once.
- This spec does not touch the capture or preview path; SC-007 is the constitution's check that the interface adds
  nothing to it.
- The app's font, icons and logo stay as they are.
- Depends on #10b (done). #22 and #17 come after and use the elements.
