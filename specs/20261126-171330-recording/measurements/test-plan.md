# Test plan for the maintainer: recording, after the batch (T057–T067)

Everything below was built and committed without the maintainer (one commit per task; a finding is
folded into its task's commit). Each check says what to do, what to look at, and what the agent
already measured. Use a **release build** (`cargo build --release`, then
`target\release\capturax.exe`). Write the result next to each check (pass, or what was wrong);
the agent records it in acceptance.md.

## Windows, one sitting (about 30 min, ezcap + PS5 on, a second device such as the C920 plugged)

### W1. Quality, a device the preview does not use (T057, T059; check 12, US4 #1)

1. Preview the ezcap. Record panel → Source → Devices: pick the **C920**.
2. Quality: Source reads "HD Pro Webcam C920" without the Preview tag.
3. Open **Mode**: the same menu as the toolbar's (Automatic and Modes groups, tags). Pick
   1280 × 720. Close and reopen the panel: it stays. Source → Devices: the C920's line shows
   1280 × 720.
4. **Color range**: click Limited, then Auto.
5. Start, record 5 s, Stop. The file is 1280 × 720 (`gst-discoverer-1.0 <file>` or VLC's
   codec info).

Look at: the Mode select's look (the toolbar's dropdown look, 48 px, inside a 58 px row), the
segmented control, alignment of the rows. Measured: the rules by tests only.

### W2. Quality, the preview's device (check 12, US4 #2, #6)

1. Pick the ezcap (Preview tag). Quality: Source with **Preview**; Mode and Color range show the
   preview's values with a lock; hover each lock or the Mode select: "In use by the preview".
2. Start. Every Quality control is locked with "Locked while recording" (hover); the Bitrate
   field and switch are dimmed. Stop.

### W3. Quality, a screen (T058, check 12, US4 #3)

1. Source → Screens: pick the 27G2G4 (144 Hz). Quality shows **Resolution** "Native (1080p)"
   (then 720p) and **FPS** "Native (144)", 120, 60, 30.
2. Pick 720p and 60. Start, 5 s, Stop: the file is 1280 × 720 at 60 fps.
3. Put both back to Native.

### W4. Codec and Bitrate (T059, check 12, US4 #4, #5)

1. Codec: H.264, HEVC, AV1, each tagged **NVIDIA** (the tag shows in the select too).
2. With Automatic on, the line reads "≈ 5.6 GB per hour" for 1080p60 with System and the card
   (it changes when an audio source is added or removed, or with the codec: HEVC lower).
3. Switch Automatic off: the field takes the automatic value (12); type 8, Enter: "≈ 3.8 GB per
   hour" (with Mix, System and the card). Type 400: it shows 150. Type "abc": it goes back.
4. Switch Automatic on again.

Measured: the estimate against the long block's file, +4.2 % (SC-005, check 13: pass).

### W5. Software encoder (check 14, SC-010)

1. Quit CapturaX from the **tray menu → Quit** (with Keep in tray on, closing the window leaves it
   running and a new start only wakes it, without the variable). In PowerShell: `$env:CAPTURAX_ENCODER='software'; target\release\capturax.exe`.
2. Codec lists only **H.264** tagged **Software**. Record the ezcap 1080p30 (Mode 1920 × 1080
   at 30 if it offers it, else 60) for 1 min. The file plays smoothly. Quit and start normally.

Measured: x264 encodes 1080p30 in real time (900 of 900 frames, none dropped).

### W6. Recording screenshot and shared keys (T062, T063; check 15, US5 #5, #6)

1. Settings → Hotkeys: a **Recording screenshot** row with no key. Click it and press
   Ctrl+Shift+F8: accepted (no "Already used by" any more). Screenshot keeps Ctrl+Shift+F8.
2. Not recording: press Ctrl+Shift+F8 → one PNG (the preview's), and a notice "Not recording".
3. Recording a **screen at 720p** (W3): press Ctrl+Shift+F8 → two PNGs: the preview's at the
   ezcap's size and the recording's at 1280 × 720, two notices, two flashes and sounds; the
   clipboard holds the second. Stop.
4. Clear the Recording screenshot key.

Look at: the recording PNG's colors against the file (a full-range card must not look dark).

### W7. Tray and taskbar (T064, T065; check 16 and check 2's tray and badge, US5 #1–#4)

1. Settings → Keep in tray on. Tray menu: Open, **Record**, Quit.
2. Close the window to the tray. Tray → Record: the window shows with the Record panel open.
3. Start. The tray icon gets a red dot at its bottom right; the menu reads **Stop recording**.
   Minimize the window: the taskbar button has a small red dot (hover the taskbar: the tooltip
   is the app's). Tray → Stop recording: the recording ends, icon and badge go back.
4. Switch the language to Português: the tray reads Gravar / Parar gravação.

Look at: the dot's size and color on the tray icon at your scale, and on the taskbar badge.

### W8. Disk full and low space (check 17, edge cases)

Needs a small drive: a USB stick, or a VHD (Disk Management → Create VHD, 1.5 GB, fixed, format
NTFS) as the Recordings folder.

1. Folder on the small drive with more than 1 GB free: Start, record until it fills: the
   recording stops by itself, "Recording saved … · Disk full", the file plays.
2. Start again (now below 1 GB free): refused, notice "Less than 1 GB free in …" with
   **Settings**.
3. Put the folder back.

### W9. Small window, themes, languages (check 18)

At 640 × 360 (drag the window small), both themes, English and Português: the Record panel's
three categories, the Quality rows (they scroll), the Add sheets, the Hotkeys category with the
new row. Every text translated (new ones: Nativa/Nativo, Bitrate em Mbps, ≈ X GB por hora, Em uso
no preview, Captura da gravação, Não está gravando, Gravar, Parar gravação).

### W10. Encoder failure (T060)

Cannot be forced by hand; covered by tests (the failed encoder leaves the table, Codec shows the
next one or loses the format, nothing records, the notice "The encoder failed to start" with
**Try again**). Nothing to do unless an encoder fails for real.

## The Linux block (after the ezcap moves to the CachyOS PC; the agent runs it over SSH)

The maintainer moves the card (opening both cases) and turns the PC on; the agent then runs, with
the maintainer only looking at the screen and listening where noted:

- T033's Linux half: checks 1–4 with the ezcap, SC-003's sync run (the PC's own HDMI is then
  free: the sync video from another source, or skipped as decided then).
- T042's GUI run (Screen or window tab, the portal's picker; steps in the handoff).
- T045: check 8 (the portal, KDE's indicator stop).
- T056: checks 9–11 in the app (System and an app's own track, the C920's microphone; the
  platform part passed, see acceptance.md) and SC-001's long block on CachyOS.
- T061, T066, T068 Linux halves: Quality (W1–W5), the tray icon and its menu (no taskbar badge
  on Linux, by design), the edge cases and screenshots at 640 × 360 for the maintainer to look at.
- KDE: the Record shortcut had no trigger from the GlobalShortcuts portal (T040's note): set it in
  System Settings → Shortcuts if still so.

Then T069: the acceptance summary and the pull request.
