# Contract: Elements

One file each in `app/ui/elements/`. Every element: takes only named values; holds its own keys, focus ring and tooltip delay; keeps
the accessible role, name and state it has today; has an entry on the elements page. Behavior not named here is today's.

| Element | Variants and options | Replaces | Look that changes |
|---|---|---|---|
| `Button` | `kind`: main, secondary, quiet, stop, tool; `size`: small, panel, dock; icon, text or both; `active`; wheel, hold and right press | `ActionButton`, `IconButton`, `AddButton`, the Audio menu notice's button | 36 and 44 px become 40; corners by size; 0.35 becomes 0.45 |
| `TextField` | icon, unit, inner button, error with message, number or password input, locked with reason | the fields of `FieldRow`, `PasswordRow`, `ExecutableField`, and `MbpsField` | 40 px; every field can show an error |
| `Select` | plain, titled, icon only, grid; locked | itself | measures by name |
| `Toggle` | held; locked | itself | soft orange with an orange knob when on |
| `Segmented` | two or three options | itself | soft orange; the fill slides in 220 ms; text weight does not change |
| `Slider` | off | `Slider`, and the keys written in `VolumeControl` and `SliderButton` | none |
| `Row` | name, second line, warning, control as child, flagged, stacked when narrow; click on the row acts or not | `ToggleRow`, `SelectRow`, `ButtonRow`, `SegmentedRow`, `FieldRow`, `QualityRow`, `EndpointRow`, `HotkeyRow`, `FolderRow`, `PasswordRow`, `QualitySourceRow`, the Stream panel's Source row | 56 or 64 px (was 58); the line under it fades over 120 px at both ends |
| `ListItem` | icon, name, detail and tags, check mark or switch | `DeviceRow`, `SheetItem`, `SwitchItem` | chosen in soft orange |
| `SourceCard` | screen, window, what to stream | `SourceCard`, `CastCard` | corners |
| `Popover` | side; opens by rest, hold, right press or focus | the timers and areas of `PopoverButton` and `SliderButton` | 24 px corners |
| `Alert` | ok, warn, bad; optional button | the link card, the Audio menu's notice, the quality warning, the folder and hotkey warnings | soft fill by tone |
| `Notice` | settings, event | `SettingsNotice`, `EventNotice` | none |
| `StateMessage` | large, compact | itself, and the empty texts of the panels and cards | none in the words |
| `PanelFooter`, `ColumnHeads` | children | the three footers; the settings' and the audio list's heads | 72 px |
| `Category`, `Tabs`, `Tag`, `Tooltip`, `Dock`, `Menu`, `InfoBubble`, `ProgressRing`, `LockMark`, `FocusRing`, `Raised` | as today | themselves | category 40 px (was 44); menu item 40 px, 4 px apart, chosen in soft orange |

What belongs to one row only (recording a key, opening a folder) stays with the panel, as the control it puts in the `Row`.

`WindowButton` stays in the title bar: it follows the operating system.

## The viewer page

The classes of `viewer/style.css` take the same measures: button (action, password, close, dock), field, switch (16 px knob), segmented,
select and menu, slider, popover, panel, row, category, message, ring. No change in `viewer/src`, except where the segmented control's
sliding fill needs its position.

## Which one to use

- An action: `Button`. Main once per area; stop only to end a recording or a live.
- On or off, at once: `Toggle`. Two or three short choices: `Segmented`. More, or long: `Select`.
- Changing what is shown below: `Tabs`, never `Segmented`.
- A problem that stays: `Alert`. Something that just happened: `Notice`. Nothing to show: `StateMessage`.
