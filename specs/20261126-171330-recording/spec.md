# Feature Specification: Recording

**Feature Branch**: `feat/20261126-171330-recording`

**Created**: 2026-11-26

**Status**: Approved

**Input**: User description: "Recording (see docs/roadmap.md #9): covers F5, F15-F17, F20-F27 from
docs/product.md, plus F48 (Record in the tray), F50 (recording hotkey and recording screenshot key;
several hotkeys may share a key) and F51 (recording status). Visual decisions from the Record panel
mockup https://claude.ai/artifact/NdevepDg2WBkKjucFG5stX (maintainer, 2026-11-26), and the
decisions taken in the conversation of 2026-11-26 (see docs/roadmap.md #9 and docs/product.md F5,
F25, F50)."

## Context

This spec records what the user chooses to an MP4 file: a device, a screen or a window, with the
sound of the computer per app and of any audio input. It merges what the roadmap had split into
three specs (#7 screen and window capture, #8 output audio, #9 recording; maintainer, 2026-11-26):
screens, windows and output audio are sources of the Record panel, so building them before it
needed temporary rules that the panel would undo. The live (spec #10) reuses the capture, the audio
and the encoding built here, and adds its own Stream panel beside this one.

The Record panel opens inside the main window, on the settings panel's skeleton: a column with
**Record** and three categories (**Source**, **Audio**, **Quality**), the chosen category on the
right, and **Start** at the bottom right. Its look was decided on the mockup page (link above). When
the main window is not visible the panel will open as a compact window of its own; that comes in
spec #14, and until then the panel always opens in the main window.

The preview stays a device preview: screens and windows never show in it, except through **View in
preview** while recording (product.md, section A).

## Clarifications

### Session 2026-11-26

Decisions taken with the maintainer before the spec, from five drawings and the mockup page:

- Q: Screens and windows in the preview's device menu until recording exists? → A: No. Specs #7
  and #8 merge into this one; screens and windows are sources of the Record panel only.
- Q: How are screens and windows chosen on Linux? → A: Through the system's picker, on Wayland and
  on X11 alike, so every Linux works the same; on Windows the app lists them.
- Q: A window minimized while recording? → A: The recording keeps its last frame. **View in
  preview** (and, in spec #10, the live's viewers) shows "Window minimized"; the panel does not.
- Q: The recorded window is closed? → A: The recording ends.
- Q: The recorded device is unplugged or the recorded screen disappears? → A: The recording keeps
  the last frame and resumes by itself when the source comes back (FR-013a).
- Q: Recording in a resolution other than the device's mode? → A: A device records in its own mode,
  one at a time; a device the preview uses records in the preview's mode and color range, both
  locked in the panel (lock icon, tooltip "In use by the preview"), and the preview's Mode and
  Color range are locked while it records. Screens and windows choose resolution and FPS, native
  or lower.
- Q: Quality presets? → A: Replaced by Mode (or Resolution and FPS), Color range, Codec and Bitrate
  (automatic or Mbps) with a size per hour estimate.
- Q: Codec? → A: A **Codec** field (H.264, HEVC, AV1, only what the computer can encode).
- Q (2026-12-01): Show which GPU encodes (NVENC and the like)? → A: One item per format with a tag
  naming the encoder the app picked (NVIDIA, AMD, Intel, Software); no choice of GPU.
- Q: Audio tracks? → A: Track 1 the mix, track 2 System, then one track per source in list order;
  no checkboxes on screen. Track numbers shown after all, in a **Track** column with a fixed
  **Mix** row (maintainer, 2026-12-04, FR-016).
- Q: Audio list? → A: **System** first, not removable, with a switch, its volume and an icon button
  (the old app's apps icon) for **Choose apps**; then the added sources; **+ Add device** and
  **+ Add app** side by side always under the last one (maintainer, 2026-12-04, replacing one
  **+ Add** menu). Each volume shows its %.
- Q: Choose apps? → A: One list, each app tagged **Playing**, **Open** or **Closed** on the right;
  an app with its own source also tagged **Own track**, its switch disabled.
- Q: Screenshots while recording? → A: Three screenshot keys: preview (Ctrl+Shift+F8, as today),
  recording (unset), live (unset, spec #10). The same key may be given to several hotkeys and then
  does all of them.
- Q: The panel's icon? → A: A filled dot, the same icon as the dock's Record button, in the theme's
  text color.
- Q (2026-12-01): Linux where the system has no screen sharing picker (KDE on X11)? → A: The
  **Screen or window** tab says screen capture is not available on this desktop; devices still
  record. No list of its own on X11 for now; added later if a need shows (maintainer).
- Q (2026-12-01): A recorded window's title bar? → A: Left out by default, as OBS's window
  capture; a **Title bar** switch on the Windows tab (Windows) records the whole window instead
  (maintainer).
- Q (2026-12-01): Windows' own system sounds? → A: In no track: Windows cannot capture them per
  app, as in the old app; not worth more effort (maintainer).
- Q (2026-12-01, after probe P1): Settings' display numbers are not available to apps (on the
  maintainer's 5 monitors no system order matches them), so how are screens named? → A: By the
  monitor's model alone ("27G2G4"); "Screen N" only when two screens share a model or one has
  none, N counting left to right on the desktop (maintainer).
- Q (2026-12-01, after probe P6): the file while recording and after Stop? → A: Recorded as a
  plainly fragmented MP4 (it plays after a kill in VLC, the Windows player and a browser); at
  Stop it is copied, without re-encoding, into a plain MP4 that replaces it (seeking works
  everywhere), and "Recording saved" shows when the copy is done (maintainer).
- Q (2026-12-03, after T041's check): a window's sound? → A: Whoever records one window wants
  that window's sound: choosing a window turns System off and replaces the added sources with the
  window's app (an App source). The user may add more sources while the window stays chosen, but
  that list is not saved: choosing another window resets it to that window's app again, and
  choosing a screen or a device brings back the list as it was before the window (maintainer).
- Q (2026-12-03, after T041's check: Start on a minimized Explorer window hung in "starting" with
  the panel locked): a window minimized at **Start**? → A: The recording starts at the window's
  restored size with black frames until the window is restored, then goes on normally. And any
  start that gives no first frame within 5 s fails with the "Recording not started" notice
  instead of hanging (maintainer).
- Q (2026-12-04, T042): on Linux, after a restart with a saved screen sharing permission, what
  does **Screen or window** show? → A: The first time the tab shows in a run, the app restores the
  saved source by its permission (no picker where it is still valid) to show its card with its
  image; where the permission is no longer valid the system's picker shows, and cancelling it
  leaves the tab on **Choose**. The image is kept until the app closes (maintainer).
- Q (2026-12-04, before T043): the panel closes when recording begins, so where are **View in
  preview** and **Stop** reached? → A: Also from a popover beside the dock's Record button, opened
  by resting the pointer on it as the volume and ambient light popovers, with the same buttons as
  the panel's footer: start when idle, View in preview and Stop while recording. The footer and
  the popover use icon buttons, not text: play to start, an eye to view (a crossed eye to go back)
  and stop (maintainer; mockup https://claude.ai/artifact/SYUhrk6M26sXEBXhtp7NtM).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Record the capture card (Priority: P1)

A user playing on the console through the preview wants to record the session. They click the
Record button on the right dock, see the Record panel with the card already chosen and the card's
audio in the list (added once with **Add device**, then kept), and press **Start**. The panel closes by
itself once recording begins, and they keep playing; the preview is exactly as fast as before.
Later they press Ctrl+Shift+F10, the recording stops, and a notice offers to show the file in
Videos/CapturaX. Next time, with everything set up, Ctrl+Shift+F10 alone starts and stops it.

**Why this priority**: recording the console is the main scenario's second step (product.md
Vision), and every later story adds to this path.

**Independent Test**: record the ezcap at 1080p60 for 10 minutes while playing, then compare the
preview statistics with a run without recording, and play the file.

**Acceptance Scenarios**:

1. **Given** the preview shows the ezcap, **When** the user opens the Record panel, **Then** it
   opens on **Source**, **Devices** tab, with the ezcap chosen (orange check) and tagged
   **Preview**, and the Audio list holds **System** and the sources the user added before (none
   at first; nothing is added by itself, FR-018).
2. **Given** the panel is ready, **When** the user presses **Start**, **Then** recording begins
   within 1 s and the panel closes by itself; opened again, **Start** has become **Stop** (red),
   and the footer shows a red dot, the time and the file size, updated every second.
3. **Given** recording runs, **When** the panel is closed, **Then** recording continues; the
   dock's Record button shows the recording state and the recording info bubble shows the time and
   the size.
4. **Given** recording runs, **When** the user presses Ctrl+Shift+F10 (or **Stop**), **Then** the
   recording ends within 2 s, the file is made into a plain MP4 and a notice says "Recording
   saved" with **Show**, which opens the
   file manager on it.
5. **Given** recording runs, **When** the computer loses power or the app is killed, **Then** the
   file plays up to about the last second (F22).
6. **Given** a card that sends full-range video, **When** it is recorded, **Then** the file shows
   the same levels as the preview: no crushed blacks or washed-out image (F23).
7. **Given** recording runs from the preview's device, **When** the user opens the toolbar's Mode
   or Color range, **Then** they are locked, with the tooltip "In use by the recording".

---

### User Story 2 - Record a screen or a window (Priority: P1)

A user without a capture card wants to record a game in a window, or their second monitor. In the
**Screens** or **Windows** tab they see each one as a card with a preview image and pick one; the
recording shows only that screen or window, with the cursor and without a border drawn on it.
While recording, **View in preview** lets them check what is being recorded.

**Why this priority**: screens and windows are the only source for users without a capture card,
many of whom only want to record or stream a screen (product.md, section G).

**Independent Test**: record a browser window while covering, resizing, minimizing and closing it;
record a whole screen; check the files and **View in preview**.

**Acceptance Scenarios**:

1. **Given** the panel on Windows, **When** the user opens **Screens**, **Then** each screen is a
   card with a preview image, the monitor's model as its name (for example "27G2G4"), its
   resolution, refresh rate and aspect tag; **Windows** lists the open windows with their app
   icon, title, size and preview image, a minimized one with its app icon in place of the image.
2. **Given** a screen or window is chosen, **When** recording runs, **Then** the file shows it at
   the chosen resolution and FPS, with the mouse cursor, and no border or highlight is drawn on the
   real screen.
3. **Given** a window is recorded, **When** another window covers it, **Then** the file still shows
   the recorded window whole.
4. **Given** a window is recorded, **When** it is resized, **Then** the file keeps its size and
   fits the window inside it, keeping its aspect, with black bars where needed.
5. **Given** a window is recorded, **When** it is minimized, **Then** the file keeps its last frame
   until it is restored; **View in preview** shows "Window minimized".
6. **Given** a window is recorded, **When** it is closed, **Then** the recording ends and the
   "Recording saved" notice says the window was closed.
7. **Given** recording runs from a screen or window, **When** the user presses **View in
   preview**, **Then** the preview shows the recording's source until the user presses it again
   (**Back to preview**) or stops recording; then the preview's device shows again.
8. **Given** the panel on Linux, **When** the user opens **Screen or window** and
   presses **Choose**, **Then** the system's picker opens; the choice shows as a card with its
   image and **Change**; cancelling keeps the previous source. Where the system has no picker
   (KDE on X11), the tab says "Screen capture is not available on this desktop" and "Record a
   device instead".
9. **Given** the Windows tab, **When** the user turns **Title bar** on and records a window,
   **Then** the file shows the whole window with its title bar and frame; off (the default), only
   its content.

---

### User Story 3 - Record the computer's sound per app (Priority: P2)

A user records a game and wants the game's sound and their microphone, but not Discord. The
**Audio** category lists **System** (on) and the card's audio, which they added
before; they switch Discord off in **Choose apps** (remembered from then on) and add their
microphone with **Add device**. In the file, track 1 has everything mixed, track 2 the system sound,
track 3 the card and track 4 the microphone, each named.

**Why this priority**: sound makes a recording usable, but a device with the card's audio added as
an input (story 1) already records without it.

**Independent Test**: play music in Spotify, talk in Discord and speak into the microphone while
recording; open the file in an editor and check each track.

**Acceptance Scenarios**:

1. **Given** the Audio category, **When** it opens, **Then** **System** is the first row, with its
   switch, the apps icon button, its volume in % and, once an app is switched off, the line
   "Except Discord"; it has no remove button.
2. **Given** the list, **When** the user presses **Add device** or **Add app**, **Then** a sheet
   over the panel lists the audio inputs or the apps; each one clicked joins the list above the
   buttons, with its volume and a remove button, and the sheet stays open until **Done**. An app
   added this way leaves System. An app not listed is added by its executable name or path.
3. **Given** the user presses the apps icon, **When** **Choose apps** opens, **Then** it lists the
   apps with a tag **Playing**, **Open** or **Closed** on the right and a switch; every app is on
   until the user switches it off (no app is left out by default); an app with its own source shows **Own track** and a disabled switch; a field accepts an
   executable name or path, and **Browse…** picks the executable in a system dialog.
4. **Given** recording runs, **When** the user moves a volume, **Then** the change is heard in the
   file within 200 ms; everything else in the panel is locked.
5. **Given** a finished file, **When** it is opened in a video editor, **Then** track 1 is the mix,
   track 2 System (when on), and the others follow the list, each named after its source; a player
   plays track 1.
6. **Given** an excluded app plays sound, **When** recording runs, **Then** its sound is in no track.
7. **Given** sources in the Audio list, **When** the user chooses another source (a device or a
   screen) or restarts the app, **Then** the list is unchanged: audio sources are not tied to the
   video source, and none is added by itself.
8. **Given** System on and an input in the list, **When** the user chooses a window (Windows),
   **Then** System is off and the list holds only the window's app; the user may add an input to
   it; **When** the user then chooses another window, **Then** the list holds only that window's
   app; **When** the user chooses a screen or a device, or restarts the app, **Then** System is on
   again with the input, as before the first window.

---

### User Story 4 - Choose the quality (Priority: P2)

A user wants smaller files. In **Quality** they see the source, its mode, the color range, the codec
and the bitrate, switch the bitrate from automatic to 8 Mbps and see the estimate drop to about
3.8 GB per hour.

**Why this priority**: the automatic values give a good file without touching anything; choosing
is a refinement.

**Independent Test**: record 10 minutes of a game with automatic bitrate and with a manual one;
compare the sizes with the estimate.

**Acceptance Scenarios**:

1. **Given** a device source the preview does not use, **When** **Quality** opens, **Then**
   **Mode** offers the device's modes as the toolbar's Mode menu does (Automatic and Modes groups,
   tags), and **Color range** offers Auto, Full and Limited.
2. **Given** the preview's device is the source, **When** **Quality** opens, **Then** the source
   shows the **Preview** tag, and Mode and Color range show the preview's values with a lock icon
   and the tooltip "In use by the preview".
3. **Given** a screen or window source, **When** **Quality** opens, **Then** **Resolution** offers
   Native and the standard heights below it, and **FPS** Native and 120, 60, 30 below it.
4. **Given** **Codec**, **When** it opens, **Then** it lists only the codecs the computer can encode
   (H.264, HEVC, AV1), H.264 by default.
5. **Given** **Bitrate** on Automatic, **When** the mode or codec changes, **Then** the value and the
   "≈ X GB per hour" estimate follow; switching Automatic off lets the user type Mbps.
6. **Given** recording runs, **When** the user looks at Quality, **Then** everything is locked with
   the tooltip "Locked while recording".

---

### User Story 5 - Status outside the window and the keys (Priority: P3)

A user records with the window closed to the tray. The tray icon shows the recording; on Windows
the taskbar button shows a small red badge while the window is open. The tray menu's **Record**
opens the panel. They set a key for the recording screenshot, or give Ctrl+Shift+F8 to both
screenshot keys and get two PNGs with one press.

**Why this priority**: useful once recordings are long or run in the background; the panel already
shows the status.

**Independent Test**: record with the window in the tray and minimized; set shared keys and press
them with a game focused.

**Acceptance Scenarios**:

1. **Given** recording runs, **When** the user looks at the tray icon, **Then** it shows the
   recording state, and goes back to idle when it stops.
2. **Given** recording runs and the window is open or minimized, **When** the user looks at the
   taskbar, **Then** its button shows a recording badge (Windows; on Linux where the desktop
   supports it).
3. **Given** the tray menu, **When** the user picks **Record**, **Then** the main window shows with
   the Record panel open.
4. **Given** Ctrl+Shift+F10 and the app not recording, **When** pressed with any app focused,
   **Then** a recording starts with the saved choices, the window left as it is (in the tray,
   minimized or behind), with the start sound; pressed again it stops, with the stop sound. When
   the start is refused or fails, the window is still left as it is: a notice says why, with a
   button to where it is fixed (FR-035b).
5. **Given** a key is set for **Recording screenshot**, **When** pressed while recording, **Then** a
   PNG of the recorded frame is saved and copied as the preview screenshot is (spec #5); while not
   recording it is refused with a notice.
6. **Given** Ctrl+Shift+F8 is set on both screenshot keys, **When** pressed while recording,
   **Then** two PNGs are saved, one per notice; when not recording, only the preview's.

---

### Edge Cases

- The recorded device is unplugged, or the recorded screen disappears (a monitor turned off, which
  on the maintainer's DisplayPort monitors drops it from the system): the recording keeps its last
  frame and continues by itself when the source comes back (FR-013a).
- The disk fills up or the folder becomes unwritable: the recording stops, the file is kept valid
  up to that point, and a notice says why. Below 1 GB free at **Start**, Start is refused with a
  notice and its **Settings** button (FR-035b).
- The recordings folder does not exist: it is created; if that fails, Start is refused with a
  notice naming the folder and its **Settings** button (FR-035b).
- The app is quit (tray **Quit**, or a system shutdown) while recording: the file is finished
  first; on a shutdown the crash safety of F22 covers what is left.
- The window is closed to the tray while recording: recording continues.
- The chosen window is minimized at **Start**: the recording starts at its restored size, black
  until it is restored (FR-013); a start that gives no frame within 5 s fails (FR-028).
- The preview is hidden while recording its device: the device stays open for the recording and the
  "Preview hidden" state adds "Recording continues" (spec #6 FR-008).
- The preview switches to another device while recording the first: the recorded device stays open
  for the recording; the preview opens the new one, if the system allows both at once.
- The recorded device is the preview's and the user changes the preview's mode: impossible, the
  Mode and Color range selects are locked while it records.
- Two sources the same device in recording and live (spec #10): captured once (F26); spec #10
  covers it.
- No hardware encoder (or the chosen one fails to start): H.264 in software, and the Codec list
  shows only H.264; a failure at Start shows a notice with **Try again** and nothing records.
- The recorded screen holds the CapturaX window: the recording shows it, as any screen recording.
- An HDR screen: recorded in SDR with normal-looking colors.
- A protected window (DRM video): whatever the system gives, usually black.
- An input in the audio list is disconnected while recording: its track goes silent and the
  recording continues; it plays again if it returns.
- An app with its own source is not running: its track is silent.
- The Linux system picker is cancelled: nothing changes. The system ends the sharing while
  recording (its indicator's stop): the recording ends, as for a closed window.
- 8 sources reached: **Add device** and **Add app** are disabled with the tooltip "Up to 8
  sources".
- The computer has no audio input: **Add device** is disabled with the tooltip "No inputs"
  (maintainer, 2026-12-02). Every input already in the list: the sheet shows them all, each
  tagged **In the list** (maintainer, 2026-12-04).
- The window is 640 × 360: the panel uses the compact layout of the settings panel (icons only in
  the column) and stays usable.

## Requirements *(mandatory)*

### Functional Requirements

**Record panel (F25, F27)**

- **FR-001**: The right dock's Record button (preview extras: preview, screenshot, record, stream)
  MUST appear, with the record icon (a filled dot in the theme's text color), tooltip "Record",
  with the Record key in it when one is set ("Record (Ctrl+Shift+F10)", as the screenshot button). A
  click opens or closes the Record panel; while recording it shows the toggled state in red and its
  click still opens the panel.
- **FR-001a**: Resting the pointer 300 ms on the Record button MUST open a popover beside it, to
  its left, with the footer's buttons (FR-003) in the same states: start when idle (disabled while
  starting), **View in preview** or **Back to preview** (hidden for the preview's device) and
  **Stop** while recording. It stays while the pointer is on the button, the popover or the gap
  between them, and closes 400 ms after it leaves them; a right press on the button opens it at
  once; on touch, holding the button 500 ms opens it and a tap outside closes it. The button's
  tooltip hides while it is open. It does not open while a panel is open, closes when one opens
  or the chrome hides, and takes no keyboard focus (the keyboard has the panel and the Record
  key). Its start acts as the Record key (FR-035, FR-035b): it starts with the saved choices, a
  refused start shows its notice, and on Linux a screen source that needs the portal opens the
  panel (maintainer, 2026-12-04).
- **FR-002**: The Record panel MUST open over the video area like the settings panel (same size,
  surface, backdrop, column, close control, Esc and click-outside behavior, compact layout), with
  the dot icon and "Record" at the top of the column and three categories: **Source** (icon
  `video`), **Audio** (`volume`), **Quality** (`adjustments_horizontal`). It opens on the last
  category used. Opening it does not open any device or capture.
- **FR-003**: The panel's footer MUST hold, at the right, **Start** (the primary button) when idle;
  while the recording starts (its source opening, the first frame awaited) it is grayed and not
  clickable, its tooltip **Starting…** (maintainer, 2026-12-04); and while recording a red dot,
  the elapsed time (HH:MM:SS) and the file size on the left, **View in preview** and **Stop**
  (red) on the right. The buttons are 44 px icon buttons with the name as tooltip (and accessible
  label), the same as in the Record button's popover (FR-001a): **Start** the `player_play` icon
  on the accent, **View in preview** an eye (`eye`), **Back to preview** a crossed eye
  (`eye_off`) toggled with the soft orange fill, **Stop** `player_stop` on red; **Start** and
  **Stop** name the Record key in their tooltips when one is set ("Start (Ctrl+Shift+F10)")
  (maintainer, 2026-12-04). The panel MUST close by itself when a recording
  begins (the pipeline started); a refused or failed Start leaves it open with its notice
  (maintainer, 2026-12-02).
- **FR-004**: While recording, every choice in the panel MUST be locked (a lock icon beside
  selects and segmented controls, tooltip "Locked while recording"; switches, cards, rows and
  buttons disabled), except the volumes (F27).
- **FR-005**: The Record panel and the settings panel MUST NOT be open at the same time: opening one
  closes the other.

**Source (F5, F26)**

- **FR-006**: **Source** MUST have the tabs **Devices**, **Screens**, **Windows** on Windows, and
  **Devices**, **Screen or window** on Linux, in the settings panel's tab style (no icons).
- **FR-007**: **Devices** MUST list the video devices as rows (name; under it the mode it will
  record in and its tags, as the toolbar's device menu; the **Preview** tag on the preview's
  device), the chosen one with an orange check on the right. Default: the preview's device. No
  devices: "No devices" with the line "Connect a video device" (the preview's texts), never an
  empty list.
- **FR-008**: **Screens** (Windows) MUST show each screen as a card in a three-column grid: a
  preview image in the screen's aspect, the monitor's model as its name ("27G2G4"; when two screens share a
  model or one has none, "Screen N" for those, N counting the screens left to right, then top to
  bottom, by their place on the desktop), and under it the resolution, the
  refresh rate tag and the aspect tag. **Windows** MUST show the windows a user sees in the
  taskbar (titled, visible, not CapturaX's, not tool windows) the same way, with the app icon
  before the title and the size under it; a minimized one shows its app icon in place of the image;
  with no window, "No windows". The chosen card has the soft orange fill and an orange check badge.
- **FR-009**: The preview images MUST be still images taken while the panel shows that tab,
  refreshed about every 2 s, arriving within about 1 s; the lists update while open (windows within
  about 2 s, screens within about 3 s), cards keeping their places. Nothing is captured while the
  tab is not shown.
- **FR-010**: **Screen or window** (Linux) MUST show **Choose**, which opens the system's screen
  sharing picker; after a choice it shows a card with its image, its name or kind and **Change**.
  The app keeps the permission the picker can grant, so the same source is not asked for again at
  every recording where the system allows it; with a saved permission the tab restores that source
  for its card the first time it shows in a run (Clarifications, 2026-12-04). A click on the card
  makes it the source again after a device was chosen. Where the system has no screen sharing picker (KDE
  on X11), the tab MUST show "Screen capture is not available on this desktop" with the line
  "Record a device instead" as its next action, and no button (constitution II and IV degraded
  behavior; maintainer, 2026-12-01).
- **FR-011**: A screen or window MUST be recorded with the mouse cursor and without the system
  drawing a border or highlight on it (the sharing icon some Linux desktops show in their panel is
  the system's and stays). A window is recorded alone even when covered or partly off screen.
- **FR-011a**: A window MUST be recorded without its title bar and frame (its content), unless
  the **Title bar** switch on the **Windows** tab (Windows only, off by default, remembered) is
  on; then the whole window is recorded (maintainer, 2026-12-01).
- **FR-012**: The file's video size is fixed when recording starts. A source whose size changes
  while recording (a resized window, a screen's resolution change) MUST be fitted inside it,
  keeping its aspect, with black bars.
- **FR-013**: A minimized recorded window MUST keep its last frame in the file until restored; one
  minimized at **Start** records at its restored size, black until it is restored (maintainer,
  2026-12-03). A closed recorded window MUST end the recording; the saved notice says "Window
  closed".
- **FR-013a**: A recorded device that disconnects, or a recorded screen that disappears, MUST NOT
  end the recording: the file keeps the last frame (its audio sources keep recording) and the
  source's frames resume by themselves when it comes back, as the preview reconnects a device
  (spec #3 FR-014). **View in preview** shows the source's disconnected state meanwhile. The saved
  notice says how long the source was missing ("Source missing for 2 min 10 s") (maintainer,
  2026-11-26).
- **FR-014**: The source choice, per kind, MUST be remembered across restarts: the device by its
  identity, a screen by its monitor; a window is not remembered (a new choice each time), and the
  tab falls back to the device.
- **FR-015**: **View in preview** (in the footer and the Record button's popover, FR-001a) MUST show the recording's source in the preview (the video area,
  with its bubbles and ambient light) until pressed again (**Back to preview**) or until recording
  stops; then the preview shows its own device again within its normal opening time. It is hidden
  when the recording's source is the preview's device. While viewing a minimized window the video
  area shows the "Window minimized" state; the toolbar names the viewed source and its selects are
  disabled.

**Audio (F15–F17)**

- **FR-016**: **Audio** MUST list, under the column heads **Source** and **Volume**: **System**
  first (not removable), its icon, its line "Except <apps>" or "Off" (none while it is on and no app is
  switched off), the apps icon button (tooltip "Choose
  apps"), its volume slider with the value in %, and its switch; then each added source (its icon,
  its name, its kind "Input" or "App" under it), its volume with % and a remove button; then
  **+ Add device** and **+ Add app** side by side, always under the last source. Icons: System the
  Tabler `squares` icon; an input the microphone icon (no tile); an app its executable's icon, or
  when it has none a gray tile with its name's first letter (maintainer, 2026-12-04).
  A **Track** column at the left gives each row its track in the file (FR-021): first a fixed
  **Mix** row (track 1, the Tabler `stack-2` icon, the line "All sources together", no volume and
  no switch), then System (2, or "–" while off: it is no track), then the sources in list order.
  Each added source has a grip at its left: dragged (the app's grab hand, preview extras FR-015)
  it moves the source in the list and so its track; Alt+Up and Alt+Down move the focused one;
  Mix and System stay first; locked while recording (FR-004) (maintainer, 2026-12-04, mockup
  "CapturaX Adicionar Fontes").
- **FR-017**: **Add device** and **Add app** MUST each open a sheet over the panel, laid out as
  **Choose apps** (FR-020), with **Done** to close it (maintainer, 2026-12-04, mockup "CapturaX
  Adicionar Fontes"). **Add device**: the heading "Add device", the line "The computer's audio
  inputs. Each records on its own track.", then every audio input of the computer by name with
  its icon; one in the list shows a check, and clicking it again takes it out of the list
  (maintainer, 2026-12-04); nothing is added by itself. **Add app**: the heading "Add app", the line "The app's sound records on its
  own track and leaves System.", then the apps as in **Choose apps** (playing, open, then closed
  ones seen playing before, each with its icon and its tag **Playing**, **Open** or **Closed**);
  one in the list shows a check and a second click takes it out (no **Own track** tag here: it is
  Choose apps' tag); a field takes an
  executable name or path ("Executable or path, e.g. game.exe") with **Browse…** (a system dialog
  picking an executable) and **Add**. A click adds the row's source at the end of the list at
  100 % and the sheet stays open. The sheet keeps the panel's round corners. At most 8 sources counting System; at 8 both buttons are
  disabled with the tooltip "Up to 8 sources" (an open sheet shows "Up to 8 sources counting
  System." and adds nothing); **Add device** is disabled with the tooltip "No inputs" when the
  computer has none. Both are locked while recording (FR-004).
- **FR-018**: The Audio list MUST NOT follow the video source: choosing a device or a screen adds
  nothing by itself (a device's paired audio included; the user adds the card's audio as an
  input), and the sources the user added stay when the source changes and across restarts
  (maintainer, 2026-12-02). A window is the exception (FR-018a).
- **FR-018a**: Choosing a window (Windows) MUST turn System off and make the window's app the only
  added source (an App source, by the window's app key), whether or not it plays sound now. The
  list stays editable (sources added, removed, System switched on), but nothing of it is saved
  while a window is chosen: choosing another window starts again from that window's app alone, and
  choosing a device or a screen, or restarting the app (a window is never saved, FR-014), brings
  back the saved list as it was before the first window (maintainer, 2026-12-03).
- **FR-019**: **System** MUST capture the sound of every app except the excluded ones, the apps
  that have a source of their own, and CapturaX itself. No app is excluded by default: the user
  switches apps off in **Choose apps** and the choice is remembered (maintainer, 2026-12-04). Each output has
  its own exclusions (spec #10 adds the live's).
- **FR-020**: **Choose apps** MUST open over the panel: a heading "Apps in system audio" with the
  line "Apps switched off stay out of the recording", then one list of apps, each with its icon,
  its name, on the right its tags (**Own track** when it has a source of its own; **Playing**,
  **Open** or **Closed**) and a switch (on: in System); an app with its own source has its switch
  off and disabled. Order: playing, open, closed. **Closed** apps are the ones seen playing before,
  remembered across restarts. A field takes an executable name or path to add an app by hand, with
  **Browse…** to pick the executable in a system dialog; the app joins the list switched off. **Done**
  closes it.
- **FR-021**: The file MUST have one audio track per source: track 1 the mix of all sources at
  their volumes, track 2 System when on, then the others in the list's order; each track named
  after its source ("Mix", "System", the input's or app's name). The Audio list shows each
  track's number (FR-016).
- **FR-022**: Volumes MUST go from 0 to 100 % (default 100 %; System 100 %) and apply to the file
  within 200 ms, also while recording. A source's track and its share of the mix both follow its
  volume.

**Quality (F21, F23)**

- **FR-023**: **Quality** MUST show, as setting rows: **Source** (its name; the **Preview** tag when
  it is the preview's device); then for a device **Mode** (the toolbar's mode menu: Automatic and
  Modes groups with their tags; the same select and menu as the toolbar's Mode, same component and
  look, not the mockup's approximation, maintainer 2026-12-01) and **Color range** (Auto, Full,
  Limited, segmented), or for a
  screen or window **Resolution** (Native (Np), then 1440p, 1080p, 720p below native) and **FPS**
  (Native (N), then 120, 60, 30 below native); then **Codec** and **Bitrate**.
- **FR-024**: A device the preview uses MUST record in the preview's mode and color range: Mode and
  Color range show them with a lock icon and the tooltip "In use by the preview". While it
  records, the toolbar's Mode and Color range are locked with the tooltip "In use by the
  recording". A device the preview does not use opens for the recording in the mode chosen here
  (remembered per device, default as the preview's default mode, spec #3 FR-008).
- **FR-025**: **Codec** MUST list H.264, HEVC and AV1, one item per format, only those the computer
  can encode in hardware, H.264 by default; with no hardware encoder only H.264, encoded in
  software (constitution III). The app picks the encoder for each format by itself (the GPU's
  hardware encoder first; with several GPUs, the plan defines the order), and each item and the
  select show a tag naming it: **NVIDIA**, **AMD**, **Intel** or **Software** (maintainer,
  2026-12-01: shows that HEVC is NVIDIA's NVENC without one item per GPU). Audio is AAC (F20).
- **FR-026**: **Bitrate** MUST offer a Mbps field and an **Automatic** switch (on by default).
  Automatic picks a value from the resolution, frame rate and codec (the plan sets the table; about
  12 Mbps for 1080p60 H.264). The row's line shows "≈ X GB per hour" for the video and audio,
  updated at once.
- **FR-027**: The recording MUST show the same colors as the preview: the color range in use
  (inferred when Auto) is applied, so a full-range card records without crushed blacks (F23), and so is the color matrix
  the device declares (BT.601 or BT.709), so the hues do not shift.

**Recording (F20, F22, F24)**

- **FR-028**: **Start** MUST begin a recording to `CapturaX <YYYY-MM-DD HH-MM-SS>.mp4` (local time;
  a number added if the name exists) in the recordings folder, within 1 s; Ctrl+Shift+F10 or
  **Stop** ends it within 2 s. The file is then copied, without re-encoding and with its track
  titles, into a plain MP4 that replaces it (written next to it as a hidden `.part` file, then
  renamed), and the "Recording saved" notice shows when that is done; a new recording may start
  meanwhile. When the copy cannot be made (less free space than the file's size, an error) or the
  app quits during it, the recorded file stays as it is (it plays) and the notice still shows.
  A start whose first frame does not come out of the encoder within 5 s MUST fail: nothing is
  kept, the panel unlocks and the "Recording not started" notice shows (maintainer, 2026-12-03).
- **FR-029**: The file MUST stay playable up to about the last second after a crash or power loss
  (F22), and play in the common players (track 1).
- **FR-030**: Audio and video MUST stay on one clock (constitution III): no drift over a long
  recording.
- **FR-031**: Recording MUST NOT add latency or dropped frames to the preview (constitution I),
  measured by SC-001.
- **FR-032**: When recording ends, a notice (spec #3's balloon, or a system notification when the
  app is not focused) MUST say "Recording saved" with the file's name, the reason when it ended by
  itself ("Window closed", "Disk full", "Folder not writable", "Sharing stopped"), and **Show**, which opens the file
  manager on the file.
- **FR-033**: The settings' **Folders** category MUST gain a **Recordings** row beside
  **Screenshots**, the same row (Change, Open, Reset), default the user's Videos folder as the system
  defines it, plus `CapturaX` (roadmap #9).
- **FR-034**: An info bubble for the recording (F42) MUST join the bubbles while recording: an
  orange **REC** tag (the accent fill with its ink, the mode tags' shape) and what its display
  shows, chosen from its menu like the other bubbles' displays (preview extras FR-016a, FR-017):
  **Time** (`HH:MM:SS`), **Size** (`812 MB`, `1.4 GB`), **Time and size** (`00:12:34 · 1.4 GB`,
  the default) or **REC only** (the tag alone, the elapsed time kept as its accessible label;
  maintainer, 2026-12-03), saved as `overlay.recording`; with the bubbles' pin, corner, drag and order
  (spec #6), default bottom right after the others, pinned (maintainer, 2026-12-02).

**Hotkeys and status (F48, F50, F51)**

- **FR-035**: The Hotkeys category MUST gain **Record** (default Ctrl+Shift+F10) and **Recording
  screenshot** (no key by default). Record, when not recording, starts a recording as **Start**
  does, with the saved choices (source, audio, quality, folder), leaving the window as it is
  (maintainer, 2026-12-03); when the start is refused (folder, free space, no source, no encoder)
  or fails before recording, the window is still left as it is and the notice says why (FR-035b);
  on Linux with a screen source and no valid restore token
  (the portal must ask), it shows the panel instead of starting. While starting it cancels; while
  recording it stops; while finishing it does nothing. The tray's **Record** (FR-037) still only
  opens the panel.
- **FR-035b**: A refused or failed Start, from **Start** or from the hotkey, MUST show its notice
  with a button to where the user fixes it, and MUST NOT open the Record panel by itself
  (maintainer, 2026-12-03):

  | Why | Button | What it does |
  |---|---|---|
  | The folder cannot be created; less than 1 GB free; the file cannot be written or the disk is full at the start | **Settings** | Shows the main window with the settings panel on **Folders** (the **Recordings** row) |
  | No source to record | **Choose source** | Shows the main window with the Record panel on its source category |
  | The encoder failed to start | **Try again** | Starts again as the hotkey does, with the saved choices; the failed encoder is already left out for the run (research R4), so the next one in the table is used |
  | No encoder; another error | none | — |

  The notice goes where every event notice goes (spec #3, FR-032): the app's balloon while the
  window has focus, else a system notification with the same text and button, whose button also
  brings the window back. Where the button leads, what failed is lit: **Settings** lights the
  **Recordings** row, **Choose source** the whole **Devices** list (no row is at fault: the chosen
  device is gone). The light is the rows' hover tint, without the accent bar; it fades in just after the panel
  shows (450 ms, then 400 ms), and it stays until
  the pointer passes over the row (over the list for the devices) or the panel closes (maintainer,
  2026-12-03, from the mockup's option D). The screenshot notice's **Settings** (spec #5 FR-008)
  lights the **Screenshots** row the same way.
- **FR-035a**: A recording MUST play a start sound when it begins (`Started`) and a stop sound when
  it ends (leaving `Recording` for any reason), whatever started or stopped it, through spec #5's
  sound player (the preview audio's output); the sounds are the maintainer's (maintainer,
  2026-12-03). CapturaX is never in System (FR-019), so they are not recorded.
- **FR-036**: The same key MUST be allowed on several hotkeys; pressing it does all of them. Where the
  desktop owns the keys (Wayland), each hotkey has its own: KDE runs one action per key and asks to
  reassign a taken one, and CapturaX proposes a shared key for its first hotkey only (maintainer,
  2026-12-16). The
  recording screenshot saves a PNG of the next recorded frame at the recording's resolution, to
  the screenshots folder and the clipboard, with spec #5's notice, flash and sound; refused with a
  notice when not recording. When one key does both screenshots, each has its notice and the
  clipboard holds the last one.
- **FR-037**: The tray menu (F48) MUST gain **Record**, which shows the main window with the Record
  panel open; while recording it reads **Stop recording** and stops it.
- **FR-038**: The tray icon MUST show the recording state (idle or recording) and the taskbar button
  MUST show a recording badge while recording (Windows taskbar overlay icon; on Linux where the
  desktop supports a badge) (F51).

**General**

- **FR-039**: All new texts MUST be in English and Portuguese (Brazil); every new control works in
  both themes and down to 640 × 360.
- **FR-040**: Capture of screens, windows and per-app sound, and the encoders, MUST live behind the
  platform layer (constitution IV), so the Stream panel (spec #10) reuses them.
- **FR-041**: Every requirement MUST work on Windows 11 and on Linux (CachyOS, KDE Plasma on
  Wayland), except where it names one system. On X11 everything but screen and window capture
  works; screens and windows follow FR-010's degraded state where the desktop has no picker.

### Key Entities

- **Recording settings** (one set, saved): source kind and choice (device id, screen monitor, Linux
  permission), per-device recording mode and range, screen resolution and FPS, codec, bitrate
  (automatic or Mbps), audio list (System on/off and volume, sources with kind, id and volume),
  exclusions, last category.
- **Capture source**: a device, a screen (monitor identity, number, model, resolution, refresh
  rate) or a window (app, icon, title, size, minimized), or on Linux what the system's picker
  returned.
- **Audio source**: System, an audio input, or an app; volume; its track number from its place.
- **Known app**: name, executable, icon, state (playing, open, closed); remembered once seen.
- **Recording**: file path, start time, elapsed time, size, state (idle, recording, finishing,
  then the copy into a plain MP4), end
  reason.

## Success Criteria *(mandatory)*

### Measurable Outcomes

Latency budget (constitution I): recording must not slow the preview. **What**: the preview's frame
ready → presented time and dropped frames (spec #3 FR-018) with a recording running against the
same run without it, and the glass-to-glass delay of spec #3 SC-001 once with a recording running.
**How**: 5 minutes of each run, the ezcap with the PS5 at 1080p60, recording that device at 1080p60
H.264 automatic bitrate with System and the card's audio, windowed and fullscreen, on both systems; and
on Windows the same while recording a screen at 1440p or 1080p60. The runs are scripted by the agent
and batched into as few sessions as possible, since they hold the PC (maintainer, 2026-12-04).

- **SC-001**: With recording running, the preview's median frame ready → presented time grows by
  at most 0.5 ms and its p95 by at most 1 ms, no frame is dropped that is not dropped without
  recording, and the glass-to-glass median stays within spec #3's SC-001 and SC-002 limits.
- **SC-002**: A 30-minute recording of the ezcap at 1080p60, and of a 1080p screen at 60 FPS
  playing a 60 fps video, has at least 99.5% of the expected frames, on both systems.
- **SC-003**: Audio and video stay within ±20 ms of each other at the start and after 60 minutes
  (a flash with a beep, recorded from the card).
- **SC-004**: In 10 of 10 tries, a recording whose process is killed plays up to within 2 s of the
  kill in VLC, the system's own player and a browser; a stopped recording ends within 2 s, its
  plain MP4 is ready within 2 s plus the time to copy the file once, and it plays and seeks
  (sound kept) in VLC, the system's own player and a browser (H.264).
- **SC-005**: With automatic bitrate, the size after 10 minutes of game footage (a game, or a
  gameplay video played on the PS5) is within ±15% of the estimate.
- **SC-006**: In 10 tries each: an excluded app is in no track; an app with its own source is only
  in its track and the mix; a volume change is heard in the file within 200 ms; each track carries
  its source's name.
- **SC-007**: In 10 tries each on Windows: no border on a recorded screen or window, the cursor
  always there, a covered window recorded whole, a resized window fitted without distortion, a
  minimized one holding its last frame, a closed one ending the recording with its notice within
  2 s.
- **SC-008**: The Source tab shows its cards in under 0.5 s and every preview image within 1 s,
  with 5 screens and 20 windows open.
- **SC-009**: A full-range test image recorded from a card matches the preview's levels (black at
  black, white at white) in the file.
- **SC-010**: With hardware encoding forced off, recording works in software H.264 at 1080p30.
- **SC-011**: The maintainer accepts the feature on Windows 11 and on CachyOS (KDE Plasma Wayland;
  Plasma 6.8 has no X11 session) against User Stories 1 to 5 (manual acceptance, constitution VII).

## Assumptions

- The panel's look is the mockup page's (link above), on the settings panel's components; small
  visual issues found later go to roadmap #17 (UI review) (maintainer, 2026-11-26).
- Specs #7 and #8 are merged here (roadmap, 2026-11-26). The compact Record window (F25 outside the
  main window) is spec #14; until then Record always opens in the main window.
- Recording is one at a time. The Stream panel (spec #10) adds a second output with its own source
  and audio; a device or screen used by both is captured once (F26).
- A recording's start and stop sounds (FR-035a) play as spec #5's capture sound does.
- Per-app capture on Windows can leave out only one app per capture stream; how System leaves out
  several apps (Discord, apps with their own source, CapturaX) is the plan's first research item.
- Windows 11 is the Windows target, as in earlier specs; recording without the capture border relies
  on it.
- File names follow spec #5's pattern; the recordings folder is portable like the screenshots
  folder (constitution VI).
- The info bubble for the recording is defined here; the live's bubble is spec #10's.

## Out of Scope

- The Stream panel, live streaming and the live screenshot key (spec #10).
- The compact Record window and `--record` (spec #14).
- Regions of a screen, several sources at once, webcam overlays (constitution II).
- Pausing a recording, splitting files, a replay buffer (product.md Future ideas).
- Editing, trimming or converting recordings.
- macOS.
