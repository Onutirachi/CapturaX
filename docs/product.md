# CapturaX — Product

What CapturaX does, feature by feature. Specs reference the IDs below ("covers F1–F4"), so
every feature can be traced to the spec that delivered it. The
[constitution](../.specify/memory/constitution.md) holds the principles; this document holds
the features. Change it by pull request when a decision changes, before changing a spec.

## Vision

A simple app to watch and hear a capture card with the lowest possible latency, good enough to
play a console through it, and to share what you are playing with friends by link. It also
captures screens and windows, takes screenshots and records. It is not a replacement for OBS.

**Main scenario:** a console is connected to a capture card. The user plays looking at the
CapturaX preview and listening through their headset, records the session, and sends a link so
friends can watch live in their browser.

## Out of scope

- More than one source in one output (scenes, compositing, picture-in-picture, webcam overlay).
  Recording and streaming are two outputs and may each use a different source.
- Streaming to third-party platforms (RTMP, Twitch, YouTube, Kick).
- Video editing or effects.

## Features

The **Spec** column is filled in when a spec covers the feature.

### A. Video sources

| ID | Feature | Spec |
|---|---|---|
| F1 | List capture cards and webcams; the list updates when a device is plugged in or removed. | |
| F2 | Open a device in a native mode (resolution × frame rate × format reported by the driver), with no software scaling. One **Mode** list shows only the modes the device really supports. A **color range** setting (Auto, Full, Limited) corrects devices that declare the wrong range; Auto infers it from the video levels. A **color standard** setting (Auto, BT.601, BT.709), kept per device, corrects those that declare the wrong one or none. | |
| F3 | Automatic modes next to the manual ones: **Auto source** follows the signal the device is receiving (resolution and frame rate), shown only when the device reports it; **Auto max resolution**: the largest resolution at about 60 fps; **Auto max FPS**: the highest frame rate at 1080p (or the largest resolution below it). An automatic mode that resolves to the same mode as another is not shown. Default: Auto source when available, otherwise 1920 × 1080 at about 60 fps when the device has it, otherwise Auto max resolution: with a 60 Hz source, the common case, Auto max FPS at 120 was measured about 5 ms slower (maintainer, 2026-11-07; earlier default Auto max FPS). | |
| F4 | When a device disconnects, show it; when it comes back, reopen it automatically. A notice (in the app when focused, a system notification otherwise) says when a device is connected or disconnected, with **Open** for a newly connected one (maintainer, 2026-11-06). In the app it is a balloon of the info bubbles' family in a corner chosen in the settings (bottom left by default); the settings notices use the same balloon (maintainer, 2026-11-09). | |
| F5 | Screens and windows as a source for recording and streaming, with the cursor and without a capture border. On Windows the app lists them (screens named by their model, like "27G2G4"; Settings' numbers are not available to apps, maintainer 2026-12-01); on Linux the system's picker chooses them (maintainer, 2026-11-26); where the desktop has none (KDE on X11) screens and windows are not available, and an own X11 list may come later if needed (maintainer, 2026-12-01). A window is recorded without its title bar unless the Windows tab's **Title bar** switch is on (maintainer, 2026-12-01). Where the app lists them, the source picker of the Record and Stream panels is a bit like Discord's screen share picker: a **Screens** tab and an **Apps** tab (windows), each item with a preview image (maintainer, 2026-11-23). A minimized window keeps its last frame in the output; **View recording** / **View stream** and the live's viewers see "Window minimized", the panels do not. Closing the window ends the recording (maintainer, 2026-11-26). | [recording](../specs/20261126-171330-recording/spec.md) |

The preview shows devices only. Screens and windows are sources of the outputs (recording and
streaming); **View recording** and **View stream** show that output's source in the preview.
With no device open, the preview shows a "no source" state; its action opens the app's source
picker, the same one the toolbar opens, not a picker of its own (maintainer, 2026-11-06).

### B. Preview

| ID | Feature | Spec |
|---|---|---|
| F6 | Preview the device with the lowest possible latency. | |
| F7 | Measured latency and frame rate, updated live. Its spec defines which frame rate is shown (what the source delivers, what reaches the app or what is presented) and whether dropped frames are shown. | |
| F8 | Frameless window with its own title bar; fullscreen with F11, or from the start with the **Start in fullscreen** setting (a command-line option overrides it for one start, for shortcuts). Esc closes an open menu first, then leaves fullscreen; it never quits the app. In small windows the main screen switches to a compact layout instead of overlapping its controls (the stack spike's Float needs 800 × 520 without it). | |
| F9 | Optional ambient light: the area around the video glows with the video's colors. It lights over the chosen video background (F56); the watermark (F57) shows clearer over it and the shadow (F58) sits on it. | [preview extras](../specs/20261123-213544-preview-extras/spec.md) |
| F56 | **Video background** setting: **Theme** (default, the theme's deepest tone) or **Black**, the ground around the video (bars of a capture that does not fill the window, between source switches, behind the states) (maintainer, 2026-11-07). | |
| F57 | **Watermark** setting, on by default: the CapturaX X in the video background, as tall as the video area, at its bottom right with a part cut off by the right edge; it shows between source switches, behind the states and in the bars. Soft over the background, clearer over the ambient light (F9). Off leaves the bars plain (maintainer, 2026-11-07). | |
| F58 | **Video shadow** setting: **Always** (default), **With ambient light** or **Off**: a soft shadow around the video, over the background and the ambient light (maintainer, 2026-11-07). | |
| F10 | Hide the preview to save resources; recording and streaming continue. Hiding it releases the device (capture stops, a webcam's light turns off) unless recording or streaming uses it: the old app kept capturing while hidden. The video area then shows a "preview hidden" state (F11's component, icon `device_tv_off`, no action: the dock button shows it again), and says that recording and streaming continue when they do. The preview is video and audio together: hiding it also stops the preview's audio (C) and releases its input and output (maintainer, 2026-11-23). | [preview extras](../specs/20261123-213544-preview-extras/spec.md) |
| F11 | Explicit empty and error states with the next action: no devices, access blocked by the OS, device in use, device disconnected, no signal. Never an empty list. A black image while a signal is present gets no hint: it is not a reliable sign of HDCP (a console that is off, an RCA to HDMI adapter, a VHS tape being converted), so HDCP is explained in the getting started guide (F54) instead (maintainer, 2026-11-06). | |
| F42 | Capture info overlay (source, mode, measured FPS and latency, recording/live status) over the video, as bubbles: each can be pinned, moved in the order and anchored to any of the four corners; with the controls hidden only the pinned ones show, packed against their corner. | [preview extras](../specs/20261123-213544-preview-extras/spec.md) |
| F43 | Resolution tags in device and mode lists: the standard's name (for example HD, Full HD, WQHD, 4K UHD; the nearest standard above, else Custom) and the aspect ratio (for example 16:9). | |
| F52 | Presentation setting with two modes. **Lowest latency** (default): one present per video frame; on a variable refresh monitor (G-SYNC, FreeSync) the monitor follows the video, so frames show at once and evenly, but while the app has focus the whole desktop, cursor included, runs at the video's rate (60 Hz). **Follow the monitor**: present at every monitor refresh, repeating the last frame, so the cursor stays smooth; each new frame waits for the next refresh (up to 6.9 ms at 144 Hz) and the cadence is uneven (2 or 3 refreshes per frame at 60 fps on 144 Hz). Only matters with variable refresh; the setting says so. Found in the app shell's latency run (its research R4). | |

### C. Listening (preview audio)

| ID | Feature | Spec |
|---|---|---|
| F12 | Play an audio input on a chosen output with the lowest possible latency. The main use is hearing the console through the capture card while playing. | |
| F13 | By default the input is the audio of the same device as the video (paired automatically); the user can choose another. | |
| F14 | Volume and mute. This audio is only for the user and never goes into recordings or streams. | |
| F47 | Settings list every audio input and output with an **Exclusive mode** checkbox each (off by default). Exclusive skips the system mixer for the lowest delay, but no other app can use that device meanwhile; the list says so. Windows only (WASAPI); measured on the spike against the monitor's own audio: 59 ms shared, 46 ms with the input exclusive, 18 ms with both. | |

### D. Output audio (recording and streaming)

| ID | Feature | Spec |
|---|---|---|
| F15 | Each output (recording, streaming) has its own audio sources list: **System** first, always there, switched on or off, then the sources added with **Add device** (any audio input of the computer) or **Add app** (an app, also one typed by its executable); up to 8 sources counting System; a volume per source shown in %, adjustable live. The audio of the source device is added automatically and can be removed (maintainer, 2026-11-26, Record panel mockup). | [recording](../specs/20261126-171330-recording/spec.md) |
| F16 | **System** captures apps individually and leaves out the apps the user switched off (none by default; the choice is remembered, maintainer 2026-12-04) and apps that have a source of their own. CapturaX itself is always excluded. Each output has its own exclusions. **Choose apps** lists the apps, each tagged **Playing**, **Open** or **Closed** (seen playing before), an app with its own source tagged **Own track** with its switch disabled, and accepts an executable name typed by hand. While recording, the choices are locked like the rest of the Record panel (F27) (maintainer, 2026-11-26). | [recording](../specs/20261126-171330-recording/spec.md) |
| F17 | Track 1 is always the mix of all sources; track 2 is System; every other source has its own track, from 3 on in the list's order, each named after its source. No track numbers or checkboxes on screen. Streams carry only the mix (maintainer, 2026-11-26; replaces the **Separate track** checkbox). | [recording](../specs/20261126-171330-recording/spec.md) |

### E. Screenshot

| ID | Feature | Spec |
|---|---|---|
| F19 | **Ctrl+Shift+F8** (F50) saves a PNG at the native resolution to a configurable folder (default Pictures/CapturaX) and copies it to the clipboard. | [screenshot](../specs/20261121-134830-screenshot/spec.md) |

### F. Recording

| ID | Feature | Spec |
|---|---|---|
| F20 | **Ctrl+Shift+F10** (F50) starts and stops recording to MP4: H.264 or HEVC on the GPU (AV1 where supported) with AAC audio, in a configurable folder (default Videos/CapturaX). | [recording](../specs/20261126-171330-recording/spec.md) |
| F21 | Quality: **Mode** for a device (its native and automatic modes, as the toolbar's Mode menu), or **Resolution** and **FPS** for a screen or window (native or lower); **Color range**; **Codec** (H.264, HEVC, AV1, only those the computer can encode, each tagged with the encoder the app picks: NVIDIA, AMD, Intel or Software; maintainer, 2026-12-01); **Bitrate** in Mbps or **Automatic**, with an estimate of size per hour. A device that the preview uses records in the preview's mode and range, shown locked with a lock icon (maintainer, 2026-11-26; replaces the Original/High/Medium/Light/Custom presets). | [recording](../specs/20261126-171330-recording/spec.md) |
| F22 | Crash-safe: if the computer crashes, the file is valid up to the last second. | [recording](../specs/20261126-171330-recording/spec.md) |
| F23 | Correct colors from capture cards that send full-range video (no dark or crushed image). | [recording](../specs/20261126-171330-recording/spec.md) |
| F24 | Recording time and file size shown while recording. | [recording](../specs/20261126-171330-recording/spec.md) |

### G. Record and Stream panels

| ID | Feature | Spec |
|---|---|---|
| F25 | Recording and streaming are set up in two separate panels inside the main window, **Record** and **Stream** (like the settings panel), each with its own source and audio, inspired by Discord's live menu in the app's own style (maintainer, 2026-11-26). Nothing ties them together: to record and stream the same thing, the user picks the same source in both. When the main window is not visible (closed to the tray, minimized, or the app started with `--live` or `--record`), the panel opens on its own as a compact window on the desktop instead: the same panel, at the same size and with the same look as inside the main window, without the preview and without opening the preview device. Both can be open at the same time, in either place. The compact windows come after the panels work inside the main window (roadmap #14). | [recording](../specs/20261126-171330-recording/spec.md), [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F26 | Each output's source is any device, screen or window (default: the preview device). Recording and streaming can run at the same time with different sources, different apps and different audio, or with the same ones; a device or screen used by both is captured once. | [recording](../specs/20261126-171330-recording/spec.md) |
| F27 | While recording, the Record panel's options are locked until recording stops (volumes still change). The Stream panel's options can change during a live, and **Apply** restarts the stream; viewers reconnect by themselves. | [recording](../specs/20261126-171330-recording/spec.md), [direct link](../specs/20261210-141616-direct-link/spec.md) |

The compact windows replace the "record / stream only mode" considered on 2026-11-04 (a
**Start without preview** setting): many people who lost Discord's screen sharing in Brazil have
no capture card and only stream a screen or a window. The main scenario and the roadmap's order
do not change (maintainer, 2026-11-06).

### H. Live by direct link (the PC serves the stream)

| ID | Feature | Spec |
|---|---|---|
| F28 | A link that exists only during a live: the PC's server and the router's port open when the live starts and close when it ends. Viewers watching when it ends see "Live ended"; reloading or opening the link later gives the browser's error. The page that shows "Offline" and starts playing by itself when the stream begins is the server's (F34) only (maintainer, 2026-12-10). | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F29 | Quality first; low delay is welcome but not a priority. Works on Safari/iPhone too. | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F30 | Automatic network setup: UPnP port mapping, kept while the router or the PC's address changes, CGNAT detection, and the links that work (internet IPv4, internet IPv6, local network). | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F31 | Stream quality set separately from recording: resolution, frame rate, automatic or manual bitrate, and the upload each viewer uses. | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F32 | How many are watching (in the Stream panel's footer and the live's info bubble) and a viewer limit (unlimited by default). No viewer list and no blocking: a live is private, for friends, and the optional password (F53) keeps out who was not invited (maintainer, 2026-12-10). | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F33 | Hardened server: GET only on fixed routes, no file access from URLs, no route that controls the app, connection and request limits. | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F53 | Optional live password, off by default, chosen in the Stream panel. When set, the viewer page asks for it before playing; the media is not sent before it is accepted. Applies to the direct link and to the server live (F34). Watching without a password stays the default. | [direct link](../specs/20261210-141616-direct-link/spec.md) (direct link) |

### I. Live through a server (peer-to-peer)

| ID | Feature | Spec |
|---|---|---|
| F34 | Peer-to-peer streaming (WebRTC): media goes from the user's PC straight to each viewer, as the same stream the direct link sends: encoded once by the app, at the quality chosen, never re-encoded or lowered by bandwidth adaptation (the old app's browser-encoded WebRTC made text unreadable; maintainer, 2026-12-10). A self-hosted server introduces both sides and serves the viewer page. When a direct connection fails (for example CGNAT on both sides), the server's TURN relay carries that viewer's media. | |
| F35 | The server is a container image with a compose file, keeping all data in one volume, documented so anyone can host their own. | |
| F36 | Server passwords: **admin** (the owner; can change the usage password from the app) and **usage** (for friends who may stream through the server; changing it disconnects whoever used the old one). Watching needs no password. The app ships with no server: its address and password are set in the settings (always visible there), and the **Server** path, its link choice and every server action appear only once a server is set and accepts them; elsewhere they are hidden, not grayed. Whoever wants the Server path hosts their own (F35); the maintainer's server is private (maintainer, 2026-12-10). | |
| F37 | Link names: a nickname (`/carlos`) or a generated code, one per app key at a time; a name unused for 7 days is released. The key is stored in the settings, so restoring a backup keeps the name. | |

### J. Viewer page

| ID | Feature | Spec |
|---|---|---|
| F38 | Plays in any browser, with volume and mute, fullscreen (double click), and ambient light; it starts muted, and the speaker turns the sound on. Uses the viewer's browser language. The page has the app's look around the video: the video background (F56), the watermark (F57), the shadow (F58) and the theme; the app's look is the default and the viewer may change the theme, background, shadow and watermark for themselves, in a page that looks as the app (a left dock and the app's settings panel) (maintainer, 2026-12-14). | [direct link](../specs/20261210-141616-direct-link/spec.md) |
| F60 | The viewer picks the live's quality on the page: the original, or a lighter one for a slow connection. Later, not planned yet (maintainer, 2026-12-16). | |

### K. General

| ID | Feature | Spec |
|---|---|---|
| F39 | English and Portuguese (Brazil), automatic from the system language or chosen in the settings, switching without restart. | |
| F46 | Dark and light themes, chosen in the settings. | |
| F40 | Persistent settings. Categories are defined in their own spec. | |
| F41 | Portable: settings, keys and state next to the executable; if that folder is not writable, warn and use the per-user configuration folder. The installer copies files and configures the firewall; the app has a **Configure firewall** action for restored backups. GStreamer ships with the app. | |
| F44 | Updates: check GitHub Releases, notify about a new version, install it automatically when the user agrees. The check can be turned off. | |
| F45 | Windows and Linux (AppImage on Linux). | |
| F48 | Optional tray icon: with **Keep in tray when closed** on, closing the window keeps the app in the tray (Open, Quit). Hidden where the desktop has no tray. Later specs add **Live**, **Record** and **Settings** to its menu: each opens its panel (F25, settings) inside the main window when it is visible, else as a compact window of its own, identical to the panel. Settings becomes a compact floating window too, like Live and Record, opened from the tray or by a shortcut with a command-line option (`--settings`, like `--live` and `--record`) (maintainer, 2026-11-23). | [app shell](../specs/20261104-112852-app-shell/spec.md), [recording](../specs/20261126-171330-recording/spec.md) (Record), [direct link](../specs/20261210-141616-direct-link/spec.md) (Live) |
| F49 | **Start with the system** (off by default), on Windows and Linux. With the tray option on, it starts straight to the tray, with no window. A moved portable folder keeps starting. | |
| F50 | Hotkeys that work both in the window and while another app (for example a game) is in focus: **Ctrl+Shift+F8** screenshot; **Ctrl+Shift+F9** starts a live with the saved choices when not streaming, and stops it when streaming; **Ctrl+Shift+F10** does the same for recording. Two more screenshot keys, unset by default: one saves a PNG of the recording's source, one of the live's source; the preview's stays Ctrl+Shift+F8. The same key may be given to several hotkeys and then does all of them (Ctrl+Shift+F8 on the three screenshot keys saves up to 3 PNGs) (maintainer, 2026-11-26). Keys can be changed in the settings. There are no separate in-window keys for these actions. A key already taken by another program is not detected or handled; the user changes it if needed. On Linux under Wayland they go through the desktop's global shortcuts portal where it exists. | [screenshot](../specs/20261121-134830-screenshot/spec.md) (framework, screenshot key), [recording](../specs/20261126-171330-recording/spec.md) (record, recording screenshot, shared keys), [direct link](../specs/20261210-141616-direct-link/spec.md) (live, live screenshot) |
| F54 | Getting started guide: a short illustrated guide (screenshots of the app) that explains what is not obvious from the interface: the info bubbles and how to move them, the color range setting, the difference between the mode chosen and the resolution of the signal the device receives, and HDCP (a console with HDCP on shows a black image; how to turn it off). Reopened from the settings at any time. When it is shown first is decided in its spec (maintainer, 2026-11-06). Same spec: tooltips on the more complex settings (for example Accelerate GPU, color range, presentation), a few words of detail each (maintainer, 2026-11-07). A latency tip for Windows: keep multiplane overlays (MPO) on; turned off (a common forum fix, `OverlayTestMode = 5`), the windowed preview goes through the desktop compositor and adds about 13 ms (28.9 against 42–43 ms glass to glass), fullscreen is not affected (preview extras measurements/latency.md, maintainer 2026-11-24). | |
| F55 | **Accelerate GPU** setting: **Auto** (default) asks the GPU for full clocks whenever the app needs them except on battery, **Off** never asks, **On** asks whenever the app needs them, on battery too. Today the only such request is the preview's (device preview research R7: NVIDIA PowerMizer on Linux, about +17 W on an RTX 3050). Its spec also measures whether waking the GPU helps a live with the preview hidden (frames dropped, encoding time, GPU state, at 1080p60 and 1080p120, with and without the request) and adds the request to the live only if it helps; on Windows it decides what the setting does, since the preview needs no request there (maintainer, 2026-11-07: after a usable app with a working live). | |
| F51 | Recording and streaming status outside the window: the tray icon (F48) changes with what the app is doing (idle, recording, streaming, both), and the taskbar button shows the same icon on Windows. | [recording](../specs/20261126-171330-recording/spec.md) (recording), [direct link](../specs/20261210-141616-direct-link/spec.md) (streaming) |
| F59 | **Log** category in the settings panel: shows the app's log (`capturax.log`), scrollable, so a problem can be read or copied without opening the file (maintainer, 2026-11-22). | |

## Removed

| ID | Feature | Reason |
|---|---|---|
| part of F14 | Manual audio delay for lip-sync | Not needed in practice: recordings and streams keep audio and video on one clock, and the stack spike measured the preview's audio within the lip-sync limits of the video (12 ms ahead to 29 ms behind). Reconsider only if measurements show a need. |
| F18 | Manual audio/video sync offset | Same reason as above. |
| — | Peer-to-peer without a relay | Viewers behind restrictive NAT could not connect; replaced by F34 with a TURN fallback. |

## To reconsider

Nothing open.

## Future ideas

Not planned; listed so they are not lost.

- Replay buffer: save the last N seconds, N set by the user. Maybe also for viewers in the
  viewer page, with their own N and their own resources. Both can be turned off. Check
  feasibility, browser side above all.
- The viewer page's right dock, as the app's: a screenshot of the live for the viewer, and clips
  (the viewer saves the last minutes of the live). Decided at the end of the product (maintainer,
  2026-12-14).
- End a live after a long inactivity, so it cannot be left on by mistake (the old app streamed
  for 2 days unnoticed). What counts as inactive is open: no viewers for a while, no input on the
  PC, or both (specs #10 and #12).
- For Voicemeeter users, suggest letting Voicemeeter read the capture card directly: the lowest
  possible audio delay (measured ≈ 0, against ≈ 100 ms through its virtual input).
- Flip buttons for a device's picture, horizontal and vertical, kept per device and applied to
  the preview, recordings and streams. Some modes come upside down from the card itself (the
  ezcap's 1080p30 `XR24` on Linux) and an app cannot tell that for sure; the user flips it
  (maintainer, 2026-12-09).
- A DuckDNS updater: the app, which stays in the tray, keeps a DuckDNS name pointed at the home
  IPv4 and fills the Streaming settings' Public address with it, so the direct link's IPv4 option (F30) uses a fixed name instead of an address that
  changes (maintainer, 2026-12-10).
- The direct link's IPv6 opened on routers that run miniupnpd (OpenWrt, ASUS and others): they
  accept the request only when it comes over IPv6, and the app asks over IPv4, so there the IPv6
  link has no **UPnP** tag and may not work from outside. Needs the router found and asked over IPv6
  (SSDP on `ff02::c`), and such a router to test with (maintainer, 2026-12-15; direct link research
  R14 "Known gap").
- A smooth cursor and interface with Lowest latency (F52) on a variable refresh monitor: with the
  app focused and a 60 fps source the monitor runs at 60 Hz, so the cursor, the controls'
  animations and the dropdowns stutter (without focus they are smooth). First way to try: stay in
  Lowest latency and present the last frame again, with the interface redrawn, in the gap before
  the next frame is expected (device preview research R16 does it for UI changes): 60 fps becomes
  120 Hz on a 144 Hz monitor, and a new frame waits only if it comes early (up to one refresh).
  It comes as a third Presentation mode, always repeating while chosen, with Lowest latency left as
  it is; three modes are fine for the maintainer, and the final user guide explains them. The
  measurements may still show that it can replace one of the other two. Other ways, if it falls
  short: repeat only while the pointer moves over the app or a panel or menu is open, and about
  1 s after, or switch to Follow the monitor in those moments (the surface is reconfigured each
  time: look for a hitch). Look for brightness flicker as the refresh changes. Its own spec, latency and dropped frames measured first
  (constitution I; maintainer, 2026-12-15).
- The viewer's tab in the background with the sound on receives only the sound, as YouTube does, to
  save the streamer's upload (with the sound off it stops receiving: direct link FR-024c). Needs a
  sound-only stream from the server beside the muxed one (maintainer, 2026-12-15).
- Server mode where the server distributes the stream (upload once, any number of viewers).
- macOS.
- Contributor License Agreement, when the first external contributor appears.
