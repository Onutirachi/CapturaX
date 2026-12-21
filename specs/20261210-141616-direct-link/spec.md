# Feature Specification: Direct Link Live

**Feature Branch**: `feat/20261210-141616-direct-link`

**Created**: 2026-12-10

**Status**: Draft

**Input**: User description: "Direct link live (see docs/roadmap.md #10): covers F28-F33, F38, F53,
the Stream panel (F25, F27), F48 (Live in the tray), F50 (stream hotkey and live screenshot key),
F51 (streaming status). Visual and behavior decisions from the Stream panel mockup
https://claude.ai/artifact/BLhH4GPkJmY7DbyKs1SspR (decisions D1-D14, maintainer, 2026-12-10) and
docs/product.md as updated on 2026-12-10 (F28 link only during a live, F32 count and limit only)."

## Context

This spec lets the user stream to friends by a link that the PC itself serves: no account, no
third-party platform, no server of ours in between. The live is private, for a few friends; it is
not a public broadcast, so there is no viewer list, no moderation and no blocking (product.md F32).

The PC encodes the live once and serves it to every viewer from one local server on one port. That
server is reachable on every path that works at the same time: the internet over IPv4 (when the
router forwards the port), the internet over IPv6 (when the PC has a public IPv6 address and the
router lets it in) and the local network. Choosing a link in the panel only chooses which address
to show and copy; it never limits who can reach the live (maintainer, 2026-12-10). The self-hosted
server (specs #11 and #12) will be a fourth way, optional, since it spends a paid server's resources.

The link exists only during a live: the server and the router's port open when the live starts and
close when it ends. Viewers who were watching see "Live ended" and their open page comes back by
itself if a new live starts within 30 minutes; reloading or opening the link with no live gives
the browser's own error. A page that waits "Offline" and starts by itself is the server's job
(spec #12), not the PC's (product.md F28, maintainer, 2026-12-10).

The Stream panel is the Record panel's twin (spec #9): the same skeleton, components and source and
audio choices, with its own categories **Source**, **Audio**, **Quality** and **Access**. Nothing
ties the two together (F25): to record and stream the same thing, the user picks the same source in
both, and a device or screen used by both is captured once (F26). Its look was decided on the mockup
page (link above). When the main window is not visible the panel will open as a compact window of
its own; that comes in spec #14, and until then the panel always opens in the main window.

The live reuses the capture, the per-app sound and the encoders built for recording (spec #9,
FR-040).

## Clarifications

### Session 2026-12-10

Decisions taken with the maintainer before the spec, on the mockup page (D1 to D14):

- Q: The panel's categories? → A: **Source**, **Audio**, **Quality** and **Access** (globe icon,
  last). It opens on the last category used; the first time on Source. An orange dot on a category
  marks a change not yet applied during a live (D1).
- Q: How are the links shown? → A: In **Access**, a **Link** row with a segmented control
  **IPv4 · IPv6 · Local network** (a fourth choice, **Server**, comes with spec #12, shown only when
  the user has set a server in the settings and it accepted them: the app ships with no server,
  product.md F36) and under it one
  field with the chosen link and **Copy**. No "works" tags: only problems and UPnP are tagged (D2).
- Q: Does the live run only on the chosen path? → A: No. It runs on every path that works, encoded
  once; the selector only chooses the link shown and copied in the panel and the dock's popover.
  Nothing is blocked or limited by path. Only the server (VPS) will be an optional path (D2,
  maintainer, 2026-12-10).
- Q: Network states on IPv4? → A: A green **UPnP** tag when the app opened the port through UPnP;
  no tag and no card when the port works without it (opened by hand). On a problem a red tag on the
  field and a short card under it: **CGNAT** with "CGNAT detected: IPv4 unavailable."; **Port
  closed** with "Port 8787 unavailable." (the router refused the port, or another program on the
  PC uses it); **No UPnP** with "UPnP unavailable." (no router answered). Copy is disabled on a
  link that cannot work (D2). A card shows the next action (constitution II) as one button only
  when the app has a place where the user fixes the problem: **Settings** on Port closed (the
  Port row lit) and on the red No UPnP (the Public address row lit); the CGNAT card has none, its
  next action being the selector above it (IPv6, Local network). In spec #12 the CGNAT card gains
  **Server**, only when a server is set and accepted (maintainer, 2026-12-10). Choices that
  cannot be used are hidden, not grayed (as IPv6 without a global address).
- Q: How is the public IPv4 known? → A: In order: the **Public address** set in the settings; else
  the router, through UPnP; else a STUN lookup to a well-known server, made only when the link is
  shown or a live starts (constitution 1.3.0, principle V, amended for this; maintainer,
  2026-12-10: a user must not have to find and type their own address). The user's server (spec
  #12) answers that lookup once it exists. When no router answers UPnP the app cannot tell whether the port is
  forwarded, so the link then shows a warning tag, not an error (D2, D14).
- Q: IPv6? → A: The app reads the PC's own addresses (no network traffic). Without a global IPv6
  address the IPv6 choice is not shown at all. With one, the app asks the router through UPnP to
  let IPv6 viewers in: done, the green **UPnP** tag; refused or unsupported, the link shows without
  a tag. Under the IPv6 link, always: "May not work: viewers need IPv6." (D2).
- Q: Where are the port and UPnP set? → A: In a new **Streaming** category of the settings (port,
  default 8787; **Open the port on the router (UPnP)**, on by default). The port is locked during a
  live. The server's address and password join that category in spec #12; no placeholder until then
  (D3).
- Q: What if the router does not answer UPnP but the port is forwarded by hand (the maintainer's
  network)? → A: A **Public address** field in the Streaming category: an IPv4 address or a host
  name such as a DuckDNS name; when set, the IPv4 link uses it. Without it the app finds the
  address by itself (the question above); the field is for a fixed name, since a home IPv4
  changes (maintainer, 2026-12-10).
- Q: Link when not live? → A: None. The PC's server and the router's port exist only during a live
  (D4, F28).
- Q: Password? → A: A **Password** row in Access with only a field: empty (the default) means
  no password; there is no switch and no description. Changing it during a live needs Apply; viewers
  already watching are asked for the new one (D5, F53; maintainer, 2026-12-10).
- Q: Audio? → A: The Record panel's list (System, **Add device**, **Add app**, **Choose apps**,
  order by the grip) without the Track column and the Mix row: a live has one track, the mix. No
  note about it on screen (D6).
- Q: Quality? → A: For a device, one **Resolution and FPS** select listing the device's own modes
  up to the mode it runs in (that mode first, named as in the preview's Mode menu, then the lower
  ones); for a screen or window, which
  have no such pairs, **Resolution** and **FPS** as separate selects, as in Record. Never above the
  source. No Codec field: a live is always H.264 (constitution). **Bitrate** automatic (about
  6 Mbps at 1080p60) or a Mbps field, with the line "≈ 6.1 Mbps/viewer" (D7).
- Q: Changes during a live? → A: Nothing in the panel locks. Changing Source, Audio (but not a
  volume), Quality or the password lights the category's dot and shows **Apply** in the footer;
  Apply restarts the live and viewers reconnect by themselves. Volumes apply at once (D8, F27).
- Q: What happens to the panel when the live starts? → A: It closes by itself, as Record does (D9).
- Q: Viewer list and blocking? → A: Neither. How many are watching shows only in the panel's footer
  (an eye and the number) and in the LIVE bubble; the viewer limit is in Access (D10, F32).
- Q: Dock and key? → A: A Live button (broadcast icon) after Record in the right dock, red while
  live. Its popover: idle, **Copy link** and **Go live**; live, **Copy link**, **View in preview**
  (hidden when the source is the preview's device, as in Record) and **Stop**. Ctrl+Shift+F9 goes
  live at once with the saved choices and stops a running live (D11).
- Q: The live's info bubble? → A: As the recording's: a red **LIVE** tag and, to choose, the time,
  the viewer count or both (the default), pinned bottom right (D12).
- Q: The viewer page's look? → A: The streamer chooses nothing: the page uses the video background,
  the watermark and the shadow the app uses at that moment, and the theme of the viewer's browser.
  Viewers have volume, mute, fullscreen (double click) and ambient light. The live starts muted
  (no "click for sound" over the video): clicking the crossed speaker turns the sound on. The
  password screen shows only the full CapturaX logo, a lock under it, the field and **Watch**,
  with no text (since 2026-12-15 the field has the placeholder "Password"). The ended screen says
  only "Live ended" (D13). Since 2026-12-14 the viewer may
  change the look for themselves (FR-026, FR-027).
- Q: Can the quality differ by path? → A: No. Every viewer, on every path (IPv4, IPv6, local network
  and, in spec #12, the server), gets the same encoded stream at the quality chosen in the panel. No
  path re-encodes it and nothing lowers its resolution or bitrate by itself; a slow viewer pauses
  and catches up instead. The old app re-encoded its peer-to-peer live in the browser with WebRTC's
  bandwidth adaptation (`maintain-framerate`), which made text unreadable on the server path while
  the IPv4 link was sharp (maintainer, 2026-12-10).
- Q: How long may viewers lag behind the card? → A: At most 1 s on the local network and on a
  typical home internet connection (Wi-Fi or mobile data). The page plays one continuous stream and
  keeps a short buffer at the live edge. Browsers that cannot play it (iPhones before iOS 17.1)
  get, by themselves, the same stream cut in segments, at most 5 s behind. A spike measured about
  0.5 s and about 4 s on an iPhone 12, over Wi-Fi and 5G, through the internet
  ([measurements/live-delay.md](measurements/live-delay.md); maintainer, 2026-12-10).

### Session 2026-12-11

- Q: Should the streamer hear when viewers come and go? → A: Yes. The app plays a sound when a
  viewer joins and another when a viewer leaves (made by the maintainer, distinct from the live's
  start and stop sounds). One sound per viewer, with no limit; when several come or go at once
  their sounds play one after another, as Discord does when people join a call (maintainer,
  2026-12-11). The viewers who reconnect after an Apply are not new viewers: no sound for them.
- Q: Can the toolbar's Mode and Color range change while the live uses the preview's device? →
  A: No. They lock as during a recording (recording FR-024), with the tooltip "In use by the
  live": the device's one session (FR-008) keeps its mode until the live releases it. With a
  recording and a live on the device, the recording's tooltip shows (maintainer, 2026-12-11).

### Session 2026-12-13

- Q: A viewer's page shows "Live ended" and the streamer goes live again: does the page come
  back? → A: Yes, only for a page that stayed open: it keeps "Live ended" and checks the link
  every 5 s for 30 minutes, and reloads itself when a live answers. Opening or reloading the link
  with no live still gives the browser's error; a page that waits for a live not yet started
  remains the server's job (spec #12) (maintainer, 2026-12-13, T043).
- Q: Is Quality a device mode? → A: No. It is the live's output, so every source has a
  **Resolution** and an **FPS** select, never the device's mode pairs. The preview's device: its
  size (`1920×1080`) and rate first with the **Preview** tag, then the lower ones; another device:
  every size and rate up to its largest mode, no tag, the device opened in the smallest mode that
  gives the choice; a screen or window: **Native (1080p)** and **Native (60)** first, as in Record
  (a screen has a native size, a capture card does not). The live never scales up: a saved choice
  above what the preview runs reads as the preview's until it runs higher again (maintainer,
  2026-12-13, T043).
- Q: The footer and the bubble's Time and viewers? → A: The time, a dot, the eye and the number
  (`00:12:34 · <eye> 2`), in both places (maintainer, 2026-12-13, T043).

### Session 2026-12-14

- Q: How does the viewer page look and what can the viewer change? → A: As the app (the approved
  mockup page): a left dock, 12 px from the edge, with **Fullscreen**, **Ambient light** (with its
  intensity), **Volume** and **Settings**, 48 px buttons with the app's hover and toggled look,
  the slider popovers opening on hover as the app's (300 ms in, 400 ms out; a click toggles; on
  touch a tap opens, a tap outside closes, a 500 ms hold toggles); it replaces the bottom bar and
  hides while the pointer is still. **Settings** opens the app's centered panel (at most 760 ×
  520, a scrim behind) with one category, **Video** (the `device_tv` icon), and the rows **Theme**
  (Automatic, Dark, Light), **Video background** (Theme, Black), **Video shadow** (Always, With
  ambient light, Off), **Watermark** and **Live look** with **Reset**; the compact panel (icons
  only, each label above its control) on a narrow screen. The app's look at the live's (re)start
  stays the default; what the viewer changes is kept in their browser and wins over it until
  **Reset** (maintainer, 2026-12-14; this replaces D13's "the streamer chooses nothing" for the
  viewer's own choices).
- Q: Fonts on the page? → A: Inter, as the app, served by the PC with the page (no outside
  request, constitution V) (maintainer, 2026-12-14).
- Q: The page's ambient light? → A: The app's: the 32 × 18 field eased toward each new frame with
  the app's time constant (150 ms), the app's blur, saturation and lift, updated every frame, and
  the intensity from the dock (maintainer, 2026-12-14: the page's light looked like a stretched
  video).
- Q: Screenshots and clips on the page? → A: Future ideas (docs/product.md), decided at the end of
  the product (maintainer, 2026-12-14).
- Q: Must T043's CachyOS part wait for the ezcap to be moved? → A: No. It runs now with a
  simulated capture device (v4l2loopback fed by a GStreamer test pattern at 1920x1080@60, a
  virtual PipeWire source as its audio) and a headless viewer on the local network; a short check
  with the real ezcap on CachyOS stays open and is done at the start of the long runs there
  (T076), which need the card on CachyOS anyway (maintainer, 2026-12-14).
- Q: Does the Stream panel's manual Mbps need Enter, as the Record panel's field? → A: No. What
  is typed is the choice as it is typed: outside a live it is saved at once; during a live it is a
  pending change as any other (the category's dot and Apply) and reaches the live with Apply,
  together with the other pending changes. Built with Apply (US4) (maintainer, 2026-12-14).
- Q: A 144 fps screen live shows only 48 new pictures a second (finding of T048): fix it how? →
  A: Our own Windows screen and window capture through Windows.Graphics.Capture, with the
  session's `MinUpdateInterval` set (half the frame period, at least 1 ms, as OBS and Apollo do)
  and each picture taken when it arrives, for the live and the recording alike; where Windows has
  no `MinUpdateInterval` (before Windows 11 24H2), a whole screen uses DXGI desktop duplication and
  a window keeps the 60 a second cap. GStreamer's `d3d12screencapturesrc` caps WGC at 48 on a
  144 Hz screen and has no property for it (maintainer, 2026-12-14).

### Session 2026-12-21

- Q: On Linux a minimized window in the live never shows "Window minimized" (finding of T052): fix
  it? → A: No. The portal tells the app nothing of a window's state, and KWin goes on casting a
  minimized window's content, so viewers see the window itself. "Window minimized" is Windows';
  on Linux what a minimized window sends is the system's (maintainer, 2026-12-21).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Go live with the capture card and share the link (Priority: P1)

The user plays a console through the capture card and wants friends to watch. They open the Stream
panel from the dock, keep the preview's device as the source and its audio, go to **Access**, copy
the IPv4 link and send it. They press the play button: the panel closes, the dock's Live button
turns red and the LIVE bubble shows the time and how many watch. A friend opens the link in a
browser: the game plays, muted, until they click the speaker. When the user stops, the friend sees
"Live ended".

**Why this priority**: streaming the console to friends is the main scenario's last step and the
reason this spec exists; everything else refines it.

**Independent Test**: go live with the ezcap at 1080p60 for 10 minutes with the port forwarded by
hand (the maintainer's network: no router answers UPnP), watch from a phone on mobile data (IPv4)
and from a PC on the local network at the same time, then stop. Scenario 2's UPnP part is checked
on the test router (SC-007).

**Acceptance Scenarios**:

1. **Given** the Stream panel never opened, **When** the user opens it, **Then** it opens on
   **Source** with the preview's device chosen and its paired audio in the Audio list.
2. **Given** the router opened the port through UPnP, **When** the user opens **Access**, **Then**
   IPv4 is chosen, the field shows `http://<public IPv4>:8787` with the green **UPnP** tag, and
   **Copy** puts that link on the clipboard.
3. **Given** the panel is idle, **When** the user presses the play button, **Then** the live starts
   within 2 s, the panel closes, the dock's Live button turns red and the LIVE bubble appears.
4. **Given** a live is running, **When** a friend opens the link, **Then** the video plays within
   5 s, muted, with the crossed speaker in the controls; clicking it turns the sound on.
5. **Given** two friends watch, one over the internet and one on the local network, **When** the
   user looks at the footer or the bubble, **Then** both show 2.
6. **Given** a friend is watching, **When** the user stops the live, **Then** the friend's page
   shows "Live ended" within 3 s, and reloading the page gives the browser's error.

---

### User Story 2 - Stream a screen or a window (Priority: P2)

A user without a capture card streams a game window, or a whole screen, with the game's sound and
their microphone, leaving Discord out. They choose the window in **Source** (or the system's picker
on Linux), add the microphone in **Audio** and go live.

**Why this priority**: the only way to stream for users without a card; it reuses the Record panel's
sources, so it costs little once User Story 1 works.

**Independent Test**: stream a browser window playing a video, with System on (Discord excluded) and
a microphone, while minimizing and restoring it, then close it.

**Acceptance Scenarios**:

1. **Given** Windows, **When** the user opens **Source**, **Then** **Devices**, **Screens** and
   **Windows** show as in the Record panel; on Linux **Devices** and **Screen or window** with the
   system's picker.
2. **Given** a window is the source, **When** it is minimized on Windows, **Then** viewers see
   "Window minimized" over its last frame until it is restored (on Linux they see what the system
   sends: KWin goes on casting the window); when it is closed, the live ends with its notice.
3. **Given** System is on with Discord switched off, **When** a viewer listens, **Then** they hear
   the game and the microphone and never Discord.

---

### User Story 3 - Reach friends whatever the network (Priority: P2)

The user's network may forward the port by itself, need the port opened by hand, sit behind CGNAT,
offer IPv6, or be a local network only. The panel shows which links work and why the others do not,
in a word and a short card, and lets the user protect the live with a password and a viewer limit.

**Why this priority**: without it the link silently fails for many home connections (CGNAT is common
in Brazil); a password keeps a link that leaks private.

**Independent Test**: on the maintainer's network, go live with UPnP on and off in the settings, with
the port used by another program, with a password set, and with a viewer limit of 1 and two viewers.

**Acceptance Scenarios**:

1. **Given** the router's internet address is a shared (CGNAT) address, **When** the user opens
   Access, **Then** IPv4 shows the **CGNAT** tag, the card "CGNAT detected: IPv4 unavailable." and
   Copy disabled.
2. **Given** no router answers UPnP and no Public address is set, **When** the user opens Access,
   **Then** IPv4 shows the address the lookup found with the amber **No UPnP** tag and no card, and a
   friend can watch through it when the port is forwarded by hand (the maintainer's network).
3. **Given** another program listens on port 8787, **When** the user goes live, **Then** IPv4 shows
   the **Port closed** tag and "Port 8787 unavailable."; the live does not start and its notice says
   why, with **Settings** leading to the port.
4. **Given** the PC has no global IPv6 address, **When** the user opens Access, **Then** the selector
   shows only **IPv4 · Local network**.
5. **Given** a password is set, **When** a viewer opens the link, **Then** the page shows the
   logo, the lock, the field and **Watch**, and nothing plays until the right password is given; a
   wrong one clears the field.
6. **Given** a viewer limit of 1 and one viewer watching, **When** a second opens the link, **Then**
   their page says "Live full" and nothing plays.

---

### User Story 4 - Change the live while it runs (Priority: P2)

During a live the user switches from the card to a screen, adds a microphone or lowers the bitrate,
then presses **Apply**. Viewers see a short pause and the live comes back with the new choices,
without reloading the page.

**Why this priority**: switching what friends see without ending the live and resending the link is
the reason the Stream panel does not lock (F27).

**Independent Test**: during a live with two viewers, change the source, the audio list and the
bitrate, apply, and check that both pages resume by themselves.

**Acceptance Scenarios**:

1. **Given** a live is running, **When** the user changes the source, **Then** Source shows the
   orange dot and the footer shows **Apply**; the live keeps its old choices until Apply.
2. **Given** pending changes, **When** the user presses Apply, **Then** the live restarts with them,
   the dots and Apply disappear, and every viewer's page plays again within 5 s without reloading.
3. **Given** a live is running, **When** the user moves a volume, **Then** viewers hear the change
   within 1 s, with no Apply.
4. **Given** a live is running, **When** the user opens the settings' **Streaming** category,
   **Then** the port is locked with a lock icon and the tooltip "Locked during a live".

---

### User Story 5 - Status, keys and the dock outside the panel (Priority: P3)

The user plays in fullscreen and starts the live with Ctrl+Shift+F9 without opening the panel,
copies the link from the dock's popover, sees the live in the tray icon and the taskbar, and saves a
screenshot of what viewers see with the live screenshot key.

**Why this priority**: comfort once the live works; the panel already covers every action.

**Independent Test**: with the window in the tray, go live and stop with the key; with the window
shown, use the popover; give the live screenshot key the preview's key and press it during a live.

**Acceptance Scenarios**:

1. **Given** no live, **When** the user presses Ctrl+Shift+F9, **Then** the live starts with the
   saved choices and the window is left as it is; pressed again, the live stops.
2. **Given** the pointer rests on the dock's Live button, **When** the popover opens, **Then** it
   shows Copy link and Go live when idle, and Copy link, View in preview (unless the source is the
   preview's device) and Stop during a live.
3. **Given** a live and a recording run, **When** the user looks at the tray icon and the taskbar
   button, **Then** both show the "recording and streaming" state.
4. **Given** the live screenshot key shares Ctrl+Shift+F8 with the preview's, **When** the user
   presses it during a live, **Then** two PNGs are saved: the preview's and the live's at the live's
   resolution (not under Wayland, where the desktop gives each hotkey its own key: FR-031).

---

### Edge Cases

- The live's source is a device that is unplugged: the live keeps the last frame and resumes by
  itself when it comes back (as recording FR-013a); a recorded screen that disappears, the same.
- The router's UPnP mapping fails after the live started, or the public IPv4 changes during a live:
  Access updates its tag and card; viewers on that path lose the live, the others keep it.
- The app quits or crashes during a live: the router's port mapping is removed on quit; after a
  crash it is removed at the next start (mappings are made with a lease so the router drops them
  anyway).
- The Windows firewall blocks incoming connections: the internet and local links do not work and
  the app cannot tell from inside; Windows may ask the user the first time. The firewall setup
  action is spec #13.
- The viewer's browser cannot play the stream (very old browser): the page says so in one short
  line.
- A viewer's connection is too slow for the bitrate: their page pauses and catches up; the live and
  the other viewers are not affected.
- The upload is too small for every viewer: each viewer is a full copy of the stream; the bitrate
  line shows the cost per viewer and the limit caps it.
- A password typed wrong many times in a row: the server slows the answers to that address.
- The same device is the source of the preview, the recording and the live: it is opened once, in
  the preview's mode.
- Recording and live run with different sources at the same time: both work (F26).
- The live starts while the Stream panel has pending invalid choices (a window that closed): the
  start is refused with the notice **Choose source**.
- The PC sleeps during a live: the live ends with its notice when the PC wakes, shown again in the app
  if its window had no focus (FR-033).
- Several viewers open the link at once (a link posted in a group): one join sound each, one after
  another; a leave in the middle takes its turn.
- Apply with no change actually different (changed and changed back): Apply hides; no restart.

## Requirements *(mandatory)*

### Functional Requirements

**Stream panel (F25, F27)**

- **FR-001**: The right dock MUST gain a Live button after Record, with the broadcast icon and the
  tooltip "Live", with the Live key in it when one is set ("Live (Ctrl+Shift+F9)"). A click opens
  or closes the Stream panel; while live it shows the toggled state in red and its click still opens
  the panel.
- **FR-002**: Resting the pointer on the Live button MUST open a popover as the Record button's
  does (recording FR-001a: timings, touch, keyboard, when it does not open) with 44 px icon buttons:
  idle, **Copy link** (`link` icon) and **Go live** (`player_play` on the accent; disabled while
  starting); live, **Copy link**, **View in preview** or **Back to preview** (hidden when the source
  is the preview's device) and **Stop** (`player_stop` on red). Copy link copies the link chosen in
  Access (FR-012) and its tooltip turns into "Link copied" for 1.5 s. Asking for the link shows it,
  so when its address is not known yet the popover runs Access's check first (FR-013, the lookup
  included) and copies when it ends; it is disabled, with the card's text as its tooltip, when the
  chosen link cannot be copied (FR-013). Go live acts as the Live key (FR-034).
- **FR-003**: The Stream panel MUST open over the video area like the Record panel (same size,
  surface, backdrop, column, close control, Esc and click-outside behavior, compact layout), with
  the broadcast icon and "Stream" at the top of the column and four categories: **Source** (`video`),
  **Audio** (`volume`), **Quality** (`adjustments_horizontal`) and **Access** (a globe). It opens on
  the last category used; the first time on Source. Opening it opens no device and no capture.
  Only one of the settings, Record and Stream panels is open at a time.
- **FR-004**: The footer MUST hold, at the right, **Go live** (44 px, `player_play` on the accent,
  tooltip "Go live" with the key) when idle, grayed with the tooltip **Starting…** while starting.
  During a live: on the left a red **LIVE** tag, the elapsed time (HH:MM:SS), a dot and an eye
  with the number of viewers (`00:12:34 · <eye> 2`, as the bubble's Time and viewers); on the right **Apply** (text button with an icon, only with pending changes,
  tooltip "Restarts the live; viewers reconnect by themselves"), **Copy link**, **View in preview**
  or **Back to preview** (hidden for the preview's device) and **Stop** (red, tooltip with the key).
- **FR-005**: The panel MUST close by itself when a live begins (the server serves the first
  frame); a refused or failed start leaves it open with its notice (FR-033).
- **FR-006**: During a live nothing in the panel MUST lock. A change to Source, to Audio (other than
  a volume), to Quality or to the password MUST NOT reach the live until **Apply**: it shows an
  orange dot on its category and Apply in the footer. A change undone before Apply removes them.
  **Apply** restarts the live with the pending choices; the viewers' pages resume by themselves.
  Closing the panel keeps pending changes until Apply or the end of the live, when they become the
  saved choices.

**Source (F26)**

- **FR-007**: **Source** MUST offer what the Record panel's offers (recording FR-006 to FR-013a):
  the tabs **Devices**, **Screens**, **Windows** on Windows and **Devices**, **Screen or window**
  (the system's picker) on Linux, the same rows and cards, a window without its frame and with the
  cursor, a minimized window keeping its last frame (viewers see "Window minimized"; on Windows: on
  Linux the portal gives no window state and the live shows what the system sends), a closed
  window ending the live, a device or screen that disappears keeping the last frame and resuming.
  Its choice is the live's own, remembered across restarts like Record's (recording FR-014).
- **FR-008**: A source used by the preview, the recording and the live at once MUST be captured
  once; a device the preview uses runs in the preview's mode, and while the live uses it the
  toolbar's Mode and Color range lock with the tooltip "In use by the live". On Linux a screen or window comes
  from the system's picker, which cannot tell that two picks are the same screen, so the
  recording's and the live's are separate casts (plan research R12, 2026-12-10).

**Audio**

- **FR-009**: **Audio** MUST be the Record panel's list (recording FR-016 to FR-020, FR-022): System
  with its switch, Choose apps and volume, then the added sources with their volume, grip and remove
  button, **+ Add device** and **+ Add app**, up to 8 sources, choosing a window making its app the
  only app source; without the Track column and the Mix row. The live has one audio track, the mix
  of all sources at their volumes. The list and exclusions are the live's own, saved apart from
  Record's.

**Quality (F29, F31)**

- **FR-010**: **Quality** MUST show, as setting rows: **Source** (its name; the **Preview** tag when
  it is the preview's device); **Resolution** and **FPS**, the live's output, for every source:
  the preview's device: its size (`1920×1080`) and its rate (`60`) first, each with the **Preview**
  tag, then 1440p, 1080p, 720p, 480p and 120, 60, 30 below them; another device: its largest
  mode's size and rate first with no tag, then the same lists below them, the live opening the
  device in the smallest of its modes at least as tall and as fast as the choice (else its
  largest); a screen or window: **Native (Np)** and **Native (N)** first, then the same lists
  below them. A saved choice above the source reads as the first item; the live never scales up
  and keeps the source's aspect; then **Bitrate**: a Mbps field and an **Automatic** switch (on by
  default; about 6 Mbps for 1080p60, the plan sets the table; the field needs no Enter, its value
  is the choice as typed, applied as the other choices) with the line "≈ X Mbps/viewer" (video
  plus audio), updated at once. The live never scales above its source.
- **FR-011**: The live's video MUST be H.264 and its audio AAC, playable in current Chrome, Edge,
  Firefox and Safari, on iPhone and Android too (F29). There is no codec choice. The encoder is
  chosen as for recording (hardware first, software H.264 as the fallback, recording FR-025).

**Access (F30, F32, F53)**

- **FR-012**: **Access** MUST show, in order: a **Link** row with a segmented control **IPv4 ·
  IPv6 · Local network** (IPv6 shown only per FR-015) and under it one field with the chosen link
  (`http://<address>:<port>`, IPv6 in brackets), its tag (FR-013, FR-015) and **Copy** (tooltip
  "Copy", then "Link copied" for 1.5 s); the card of a problem under the field (FR-013); under the
  IPv6 link the line "May not work: viewers need IPv6."; **Viewer limit** (Unlimited, 1, 2, 3, 5,
  10; default Unlimited); **Password** (a password field only, empty by default; empty means the
  live has no password; no switch, no description). The choice of link is remembered; it only changes what is shown
  and copied (here and in the popover), never which viewers can reach the live.
- **FR-013**: The IPv4 field MUST show the **Public address** set in the settings (FR-030) when one
  is set, with no tag and no card (the user vouches for it; the app still opens the port through
  UPnP when it can). Without one, it MUST show the public IPv4 address read from the router through
  UPnP, or when no router answers, the address a STUN lookup returns (constitution V), and its
  state, checked when Access opens and when a live starts, and kept up to date during a live:

  | State | Tag on the field | Card under it | Card's button | Copy |
  |---|---|---|---|---|
  | A Public address is set | none | none | — | on |
  | The app opened the port through UPnP | **UPnP** (green; tooltip "Port 8787 opened on the router through UPnP") | none | — | on |
  | The port works without the app (UPnP off or already forwarded) and the address is known | none | none | — | on |
  | The router's internet address is a shared or private one (CGNAT) | **CGNAT** (red) | "CGNAT detected: IPv4 unavailable." | none (the selector above is the next action; **Server** in spec #12, only with a server set and accepted) | off |
  | The router refused the port, or another program on the PC uses it | **Port closed** (red) | "Port 8787 unavailable." | **Settings** (Streaming, the Port row lit) | off |
  | No router answered UPnP; the STUN lookup gave the address | **No UPnP** (amber; tooltip "Manual forwarding of port 8787 required") | none | — | on |
  | No router answered UPnP and the lookup failed | **No UPnP** (red); the field reads "IPv4 unknown" | "UPnP unavailable." | **Settings** (Streaming, the Public address row lit) | off |

  A card has at most one button, in the notices' action style (never the primary style of Go
  live); since a card shows only when Copy is off, it is then the row's only action. A row lit by
  it stays lit until the pointer passes over it or the panel closes, as FR-033's.

  The port number in texts is the configured one. The lookup is one STUN request to a well-known
  server (the plan picks it and a fallback), sending nothing else, made only when the link is
  shown (Access shown, or Copy link in the popover, FR-002) or a live starts, and only when
  neither the settings nor the router give the address; no other outside service is asked
  (constitution V). Without UPnP, CGNAT cannot be told apart, so the amber tag covers it too.
  During a live, a renewal the router refuses turns the link to **Port closed** (IPv4) or drops
  the IPv6 **UPnP** tag.
- **FR-014**: The **Local network** field MUST show the PC's address on its local network (the
  interface with the default route), with no tag.
- **FR-015**: The IPv6 choice MUST be shown only when the PC has a global IPv6 address, read from
  its own interfaces (stable, not temporary, when both exist). During a live the app asks the router
  through UPnP to let inbound IPv6 connections to the port in; when the router does, the field shows
  the green **UPnP** tag (tooltip "IPv6 inbound opened on the router through UPnP"), else no tag. When
  the IPv6 choice disappears while chosen, IPv4 is chosen.
- **FR-016**: The live MUST be reachable on every path that works at once (internet IPv4, internet
  IPv6, local network), from one encoding and one server. Every router opening the app made (IPv4
  port, IPv6 inbound) MUST be removed within 2 s of the live's end and when the app quits, and MUST be
  made with a lease so the router drops it by itself after a crash.
- **FR-017**: The viewer limit MUST be enforced at connection: a viewer over the limit gets the page
  saying "Live full" and no media. Viewers on the PC's own local network count like the others.
  A change during a live applies at once: a raised limit lets new viewers in, a lowered one removes
  nobody already watching. The page saying "Live full" tries again every 5 s and plays by itself
  when there is a place.
- **FR-018**: With a password set (the field not empty), the viewer page MUST ask for it before playing (F53) and the
  server MUST NOT send any media before it is accepted. A wrong password clears the field and shakes
  it; repeated wrong tries from one address are answered more and more slowly. Changing or setting
  the password during a live applies at **Apply**; viewers then watching are asked for it again.
  The password is saved with the settings. The viewer's browser keeps the accepted password for
  that link's address and the page uses it by itself the next time; once it is refused, the page
  forgets it and asks (maintainer, 2026-12-15).

**Live and server (F28, F33)**

- **FR-019**: **Go live** MUST start the live within 2 s: the server listening on the configured
  port and the first frame served. The router openings (FR-016) are made in parallel and never
  delay the start (a router that does not answer UPnP takes 2 s to give up); each is recorded for
  the crash cleanup as soon as it is made. The server and the openings exist only during a live
  (F28).
- **FR-020**: When a live ends, viewers watching MUST see "Live ended" within 3 s; a request after
  the end gets no answer from the PC (the browser's own error). A page showing "Live ended" MUST
  ask `/api/status` every 5 s for 30 minutes and reload itself when it answers `live` or
  `minimized` (a new live on the same link); after 30 minutes it stops asking.
- **FR-021**: The server MUST be read-only toward the PC (F33, constitution V): only fixed routes
  (the viewer page, its assets, the stream, its status and the password check), no file access
  derived from a URL, no route that changes anything in the app, limits on connections per address
  and in total and on request rate, restrictive security headers, and no listing or information
  beyond the live itself. The plan defines how the password check fits "GET only" or justifies the
  exception.
- **FR-022**: The live's audio and video MUST stay on one clock (constitution III); the viewer page
  plays them in sync.
- **FR-023**: The live MUST NOT add latency or dropped frames to the preview (constitution I),
  measured by SC-001.
- **FR-024**: A viewer whose connection cannot keep up MUST NOT slow the live or the other viewers:
  their page pauses and catches up to the live edge.
- **FR-024a**: Every viewer on every path MUST get the same encoded stream, at the resolution, frame
  rate and bitrate chosen in Quality: encoded once by the app, never re-encoded per path or per
  viewer, and never lowered by an automatic bandwidth adaptation. Spec #12's server path MUST keep
  this (maintainer, 2026-12-10).
- **FR-024b**: The page MUST play the live as one continuous stream, keeping a short buffer at the
  live edge (SC-004). In a browser that cannot play the continuous stream, it MUST fall back by itself
  to the same muxed stream delivered in segments (FR-024a), with no choice or message for the viewer.
- **FR-024c**: A page nobody sees or hears MUST stop receiving the live (maintainer, 2026-12-15):
  once its tab has been in the background for 30 s with the sound off, and its video is not in
  picture-in-picture. It plays again by itself, at the live edge and without a reload, as soon as the
  tab is back in front. With the sound on, a tab in the background goes on as it is. A page stopped this way is
  still a viewer: the count, its place in the viewer limit (FR-017) and the viewer sounds (FR-025a)
  do not change when it stops or comes back. A page waiting at "Live full" stops asking for a place
  the same way. Firefox does not tell a page about its picture-in-picture: there, a muted one stops
  after the 30 s.
- **FR-025**: Each viewer counts from the moment media flows to them until they leave (close the page,
  lose the connection, or the live ends); a page stopped in the
  background (FR-024c) has not left. The number in the footer and the bubble updates within 2 s.
- **FR-025a**: During a live, the app MUST play the viewer join sound once for each viewer added to
  the count (FR-025) and the viewer leave sound once for each viewer removed (both made by the
  maintainer), on the output of the live's other sounds (FR-035). Sounds that come together play
  one after another, never on top of each other and never dropped, until the live ends. From an
  Apply until 10 s after the live resumes, changes of the count play no sound (the viewers are
  reconnecting); afterwards, sounds follow the count from where it stands.

**Viewer page (F38)**

- **FR-026**: The viewer page MUST show the video with the app's look around it at the moment the
  live (re)starts as its default: the video background (F56), the watermark (F57) and the shadow
  (F58), in the viewer's browser theme (light or dark) and language (Portuguese or English, else
  English), in Inter served with the page. The viewer MAY change the theme (Automatic, Dark,
  Light), the video background, the shadow and the watermark in the page's **Settings**; their
  choices are kept in their browser (`localStorage`) and win over the default until **Reset**. The
  streamer chooses nothing for the viewer.
- **FR-027**: The page MUST look and behave as the app (the approved mockup page): a left dock
  (12 px from the edge, centered, 48 px buttons with the app's hover, press and toggled looks)
  holding **Fullscreen** (also by double click; on an iPhone, which has no element fullscreen, the
  video's own, which the page leaves by itself whenever it hides the video, as at "Live ended"), **Ambient light** with its intensity, **Volume**
  with mute (where the browser cannot set the volume, as on an iPhone, the button only mutes, with
  no popover), and **Settings**; the two sliders in the app's popover beside the dock (as tall as the
  button, opening after 300 ms of hover and closing 400 ms after the pointer leaves the button and
  the popover; a click toggles the light or the sound; on touch a tap opens it, a tap outside
  closes it, a 500 ms hold toggles); the dock hides while the pointer is still (a touch shows it),
  after 2 s, sliding off the left edge and back as the app's dock (300 ms, ease-out, no fade).
  **Settings** opens the app's centered panel (at most 760 × 520, 24 px from the edges, a scrim
  behind, a click on it or Esc closes) with its title, one category **Video** (`device_tv`) and the
  rows **Theme** (a select), **Video background** and **Video shadow** (segmented), **Watermark** (a
  switch) and **Live look** (**Reset**), with the app's row hover; on a screen narrower than 800 px or
  lower than 520 px, as in the app, the compact panel (8 px from the edges, the category as an
  icon), and narrower than 640 px each label above its control; no row is cut or scrolls sideways,
  down to 320 px wide.
  The ambient light MUST be the app's (F9; preview extras FR-002): the 32 × 18 field eased toward
  each frame (τ 150 ms), blurred, saturated and lifted as the app's, with the dock's intensity;
  its choice and intensity are kept in the browser, on at full intensity until the viewer chooses
  otherwise. A popover's value shows the slider's value also while off (the light's intensity) and
  **Muted** while the sound is muted, as the app's. The live MUST start muted; clicking the
  crossed speaker (or the volume) turns the sound on. No "click for sound" message over the video.
- **FR-028**: The page's screens MUST be: the password screen (the full CapturaX logo, a lock under
  it, the password field with the placeholder "Password" and **Watch**, no other text); playing; "Window minimized" over the last frame
  (FR-007); "Live full" (FR-017); "Open in another tab" (FR-028a); reconnecting during an Apply (a spinner over the last frame); and
  "Live ended" (FR-020).
- **FR-028a**: One tab per browser plays a live (maintainer, 2026-12-15). A tab that starts watching
  takes over: the tab that was playing the same link in that browser stops, lets go of its media, and
  shows "Open in another tab" with the button **Watch here**,
  which takes the live back the same way. A tab waiting at the password screen takes nothing over
  until its password is accepted; the password the browser kept (FR-018) is used without asking.
  A browser's tabs are one viewer: the hand-over changes neither the count nor the viewer limit's
  places, and plays no viewer sound (FR-025a). A stopped tab never starts again by itself, not even
  when a new live begins (FR-020). Other browsers, private windows, other devices and the live's
  other links (IPv4, IPv6, local network) are apart: the page cannot see them.
- **FR-029**: The page MUST resume by itself after an Apply or a short network loss, without reload.

**Settings, keys and status (F48, F50, F51)**

- **FR-030**: The settings MUST gain a **Streaming** category with **Port** (a number field,
  1024 to 65535, default 8787; locked with a lock icon and the tooltip "Locked during a live" while a
  live runs), **Open the port on the router (UPnP)** (a switch, on by default; off, the app makes
  no UPnP request; a change during a live applies from the next one) and **Public address** (a text field, empty by default, placeholder "IP or name,
  e.g. me.duckdns.org"): an IPv4 address or a host name the user's router answers on, such as a
  DuckDNS name; when set, the IPv4 link uses it (FR-013). Typing a value that is neither an IPv4
  address nor a host name shows the field in red and keeps the last valid value.
- **FR-031**: The Hotkeys category MUST gain **Live** (default Ctrl+Shift+F9) and **Live
  screenshot** (no key by default), sharing keys as spec #9 allows (recording FR-036: not where the
  desktop owns the keys).
- **FR-032**: The Live key MUST, when not live, start a live as **Go live** does with the saved
  choices, leaving the window as it is (on Linux with a screen source needing the portal, it shows
  the panel instead); while starting it cancels; during a live it stops it.
- **FR-033**: A refused or failed start, from the panel, the popover or the key, MUST show its
  notice with a button to where it is fixed, as recording FR-035b: the port in use or refused
  "Port 8787 unavailable." with **Settings** (the Streaming category's Port row lit); no source
  "No source to stream" with **Choose source** (the Stream panel on Source); the encoder failed
  "The encoder failed to start" with **Try again**; another error "Live not started: <reason>",
  no button. A live that ends by itself MUST show "Live ended" with the reason: "Window closed",
  "Source error", "Encoder failure", "Sharing stopped" or "The PC went to sleep". When the window has no
  focus at that moment, the system notification is easy to miss: the same notice MUST also show in the
  app, once, when the window next gets focus, unless another live was started meanwhile (maintainer,
  2026-12-17).
- **FR-034**: Go live in the popover and the Live key MUST behave the same (FR-032, FR-033).
- **FR-035**: A live MUST play its own start sound when it begins and its own stop sound when it
  ends (made by the maintainer, distinct from the recording's), whatever started or stopped it,
  as recording FR-035a.
- **FR-036**: The live screenshot MUST save a PNG of the next frame sent to viewers, at the live's
  resolution, to the screenshots folder and the clipboard, with spec #5's notice, flash and sound;
  refused with the notice "Not live" when no live runs.
- **FR-037**: The tray menu MUST gain **Live**, which shows the main window with the Stream panel
  open; during a live it reads **Stop live** and stops it. The tray icon MUST show idle, recording,
  streaming or both, and on Windows the taskbar button MUST show the same icon: a red dot for a
  recording and a blue one for a live at the bottom right; when both run, the live's behind the
  recording's, half a dot to its left; each cut out of what is under it by a thin gap (F51; maintainer, 2026-12-16: it replaces the
  recording's overlay badge, and blue reads better than the accent orange on the orange X).
- **FR-038**: An info bubble for the live (F42) MUST join the bubbles during a live: a red **LIVE**
  tag and its display chosen from its menu like the recording's (recording FR-034): **Time**,
  **Viewers** (an eye and the number), **Time and viewers** (the default; the time, a dot, the
  eye and the number) or **LIVE only**; with the
  bubbles' pin, corner, drag and order, default bottom right after the others, pinned.

**General**

- **FR-039**: The live's choices (source, audio, quality, access, last category, chosen link) MUST be
  saved across restarts, apart from the Record panel's.
- **FR-040**: All new texts MUST be in English and Portuguese (Brazil), in the app and on the viewer
  page; every new control works in both themes and down to 640 × 360.
- **FR-041**: Network setup (UPnP, the router's address, the PC's addresses) MUST live behind the
  platform layer where it calls the system (constitution IV).
- **FR-042**: Every requirement MUST work on Windows 11 and on Linux (CachyOS, KDE Plasma on
  Wayland), except where it names one system.
- **FR-043**: On Windows a screen or window source MUST deliver every picture the screen shows, up
  to its refresh rate (144 new pictures a second on a 144 Hz screen at 144 fps), in the live and
  in the recording (recording spec's screen and window sources): our own Windows.Graphics.Capture
  source with `MinUpdateInterval` set and pictures taken as they arrive; before Windows 11 24H2, a
  whole screen through DXGI desktop duplication and a window capped at 60 a second.

### Key Entities

- **Live settings** (one set, saved): source kind and choice, audio list (System and its exclusions,
  sources with volumes), resolution and FPS (or the device's mode), bitrate (automatic or Mbps),
  chosen link (IPv4, IPv6, local network), viewer limit, password (empty for none), last
  category.
- **Streaming settings** (settings panel): port, UPnP on/off, public address (IPv4 or host name, empty for none).
- **Live**: state (idle, starting, live, applying, ending), start time, viewer count, pending
  changes, the links and their states.
- **Link**: path (IPv4, IPv6, local network), address, port, state and tag (UPnP, none, CGNAT,
  port closed, no UPnP), router opening and its lease.
- **Viewer connection**: address, start time, password accepted or not; counted, never listed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

Latency budget (constitution I): the live must not slow the preview. **What**: the preview's frame
ready → presented time and dropped frames (spec #3 FR-018) with a live running against the same run
without it, and the glass-to-glass delay of spec #3 SC-001 once with a live running. **How**: 5
minutes of each run, the ezcap with the PS5 at 1080p60, streaming that device at 1080p60 with
automatic bitrate to two viewers (one on the local network, one over the internet), windowed and
fullscreen, on both systems; scripted by the agent and batched into as few sessions as possible.

- **SC-001**: With a live running, the preview's median frame ready → presented time grows by at
  most 0.5 ms and its p95 by at most 1 ms, no frame is dropped that is not dropped without the live,
  and the glass-to-glass median stays within spec #3's SC-001 and SC-002 limits.
- **SC-002**: A 30-minute live of the ezcap at 1080p60 with automatic bitrate, watched by 3 viewers
  on the local network, plays without a pause longer than 1 s and with at least 99% of the frames on
  each viewer, on both systems.
- **SC-003**: Audio and video on the viewer page stay within ±45 ms of each other at the start and
  after 30 minutes (a flash with a beep from the card).
- **SC-004**: A viewer's page plays within 5 s of opening the link, and the delay from the card to
  the viewer's screen is at most 1 s on the local network and over the internet (Wi-Fi and mobile
  data), and at most 5 s on the fallback (FR-024b). A spike measured about 0.5 s and about 4 s
  ([measurements/live-delay.md](measurements/live-delay.md)).
- **SC-005**: After Apply, every viewer's page plays again within 5 s without a reload; after Stop,
  every viewer sees "Live ended" within 3 s; in 10 of 10 tries.
- **SC-006**: With a password set, a capture of the viewer's traffic shows no media byte before the
  right password, in 10 of 10 tries; a wrong password never plays.
- **SC-007**: The IPv4 address and tag are right within 5 s of opening Access, on the maintainer's
  network (no UPnP, port forwarded by hand: the address found by lookup, amber tag; UPnP off in
  the settings; port taken by another program). With UPnP (on a test router the automated tests
  run on the PC, since no network with a UPnP router is available for the acceptance; maintainer,
  2026-12-10), every router opening is made at Go live and gone within 2 s of the live's end and
  after the app quits, in 10 of 10 tries.
- **SC-008**: A scripted probe of the server (other methods, unknown routes, path traversal, long and
  malformed requests, many connections from one address) gets refusals only, reads no file, changes
  nothing in the app, and leaves the live and the preview unaffected.
- **SC-009**: The page plays the live in current Chrome, Edge and Firefox on Windows and Linux,
  Safari on iPhone and Chrome on Android, with sound after the speaker is clicked.
- **SC-010**: A recording and a live of the same device run together for 10 minutes, the device
  opened once, each meeting its own criteria (recording SC-002, this SC-002).
- **SC-011**: The maintainer accepts the feature on Windows 11 and on CachyOS (KDE Plasma Wayland)
  against User Stories 1 to 5 (manual acceptance, constitution VII).

## Assumptions

- The panel's look is the mockup page's (link above), on the Record panel's components; small visual
  issues found later go to roadmap #17 (UI review).
- The live is for a few friends: the upload is the limit (each viewer gets a full copy of the
  stream), and the bitrate line and the viewer limit are the user's tools for it.
- The compact Stream window (F25 outside the main window) and `--live` are spec #14; until then the
  panel always opens in the main window.
- The self-hosted server, its address and password, its "Offline" page and the **Server** link
  choice are specs #11 and #12.
- The Windows firewall's setup action is spec #13; until then Windows may ask the user the first
  time the app listens, and the maintainer allows it on his PCs for the acceptance.
- The start and stop sounds are the recording's (spec #9); different sounds may come later.
- The page uses plain HTTP: the PC has no certificate for its own address, and browsers play media
  over HTTP from an address typed or opened as a link.
- AAC at 128 kb/s is the live's audio, as the old app used.

## Out of Scope

- A link or page while not live, the "Offline" page that starts by itself (spec #12).
- A viewer list, blocking, chat, reactions.
- Streaming to third-party platforms (constitution II).
- Several lives at once, or one live per path.
- A DuckDNS or other dynamic DNS updater (product.md Future ideas).
- Ending a live after inactivity, a sound when a viewer joins (product.md Future ideas).
- HTTPS for the direct link.
- macOS.
