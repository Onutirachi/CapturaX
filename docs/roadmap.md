# CapturaX — Roadmap

The order in which specs are written and built. Each entry lists the features it covers (IDs
from [product.md](product.md)), what it depends on, and the command that starts it in a new
conversation. Update the status and the spec link when a spec starts and when it is merged.

Status: **next**, **in progress**, **done** (with any task still pending named), **merged** (into
another spec), or blank (not started).

| # | Spec | Covers | Depends on | Status |
|---|---|---|---|---|
| 1 | [Stack spike](#1-stack-spike) ([spec](../specs/20261026-154808-stack-spike/spec.md)) | — | — | done |
| 2 | [App shell](#2-app-shell) ([spec](../specs/20261104-112852-app-shell/spec.md)) | F8, F11 (framework), F39, F40, F41 (settings storage), F46, F48, F49 | 1 | done |
| 3 | [Device preview](#3-device-preview) ([spec](../specs/20261106-170507-device-preview/spec.md)) | F1–F4, F6, F7, F11, F43, F52, F56–F58 | 2 | done |
| 4 | [Preview audio](#4-preview-audio) ([spec](../specs/20261113-103922-preview-audio/spec.md)) | F12–F14, F47 | 3 | done |
| 5 | [Screenshot](#5-screenshot) ([spec](../specs/20261121-134830-screenshot/spec.md)) | F19, F50 (framework, screenshot) | 3 | done |
| 6 | [Preview extras](#6-preview-extras) ([spec](../specs/20261123-213544-preview-extras/spec.md)) | F9, F10, F42 | 3 | done (T029 pending) |
| 7 | [Screen and window capture](#7-screen-and-window-capture) | merged into 9 | | merged |
| 8 | [Output audio](#8-output-audio) | merged into 9 | | merged |
| 9 | [Recording](#9-recording) ([spec](../specs/20261126-171330-recording/spec.md)) | F5, F15–F17, F20–F27, F48 (Record in the tray), F50 (record, recording screenshot), F51 (recording) | 4 | done |
| 10 | [Direct link](#10-direct-link) ([spec](../specs/20261210-141616-direct-link/spec.md)) | F28–F33, F38, F48 (Live in the tray), F50 (stream, live screenshot), F51 (streaming), F53 | 9 | done |
| 10a | [Hardening](#10a-hardening) ([spec](../specs/20261215-012231-hardening/spec.md)) | robustness of F1–F33 (no new feature) | 10 | done |
| 10b | [Code structure](#10b-code-structure) ([spec](../specs/20261221-204822-code-structure/spec.md)) | the code of F1–F60 built so far (no new feature) | 10a | done |
| 10c | [Reliability](#10c-reliability) ([spec](../specs/20261225-232827-reliability/spec.md)) | faults in the code of F1–F53 found by #10b (no new feature) | 10b | done |
| 10d | [Compatibility](#10d-compatibility) ([spec](../specs/20261227-105904-compatibility/spec.md)) | other PCs, systems and networks for F1–F53 (no new feature) | 10c | done |
| 10f | [Source fixes](#10f-source-fixes) ([spec](../specs/20261229-141010-source-fixes/spec.md)) | faults of earlier specs found against open source code (no new feature) | 10d | done |
| 10e | [Design system](#10e-design-system) ([spec](../specs/20261229-220534-design-system/spec.md)) | the interface's elements (no new feature) | 10b | done |
| 11 | [Server](#11-server) | F34–F37, F53 (server side) | 10 | |
| 12 | [Peer-to-peer live](#12-peer-to-peer-live) | F34, F36, F37, F53 (app side) | 11 | |
| 13 | [Packaging and updates](#13-packaging-and-updates) | F41 (installer, firewall), F44, F45 | 2 | |
| 14 | [Compact windows](#14-compact-windows) | F25 (compact windows), F48 (Settings in the tray) | 10 | |
| 15 | [Accelerate GPU](#15-accelerate-gpu) | F55 | 10 | |
| 16 | [Getting started guide](#16-getting-started-guide) | F54 | 15 | |
| 22 | [Screen readers](#22-screen-readers) | the interface's controls seen by screen readers (no new feature) | 10e | before 17 |
| 17 | [UI review](#17-ui-review) | F59 and the small fixes listed there | 9, 10, 10e | |
| 18 | [Viewer quality](#18-viewer-quality) | F60 | 10 | later, no date |
| 19 | [Viewer page extras](#19-viewer-page-extras) | info bubbles and a screenshot on the viewer page | 10, 10e | later, no date |
| 20 | [Steady frames without the focus](#20-steady-frames-without-the-focus) | the preview and the recordings on a loaded PC (no new feature) | 10c | later, no date |
| 21 | [PulseAudio](#21-pulseaudio) | F12–F17 on Linux without PipeWire sound | 10d | later, no date |
| 23 | [Crash in the recording tests](#23-crash-in-the-recording-tests) ([spec](../specs/20261230-091531-recording-crash/spec.md)) | the recording on Windows, or only its tests (no new feature) | 10f | done, cause not found |

Linux is part of every spec, not a final step. Specs 5 and 6 can be done in any order;
spec 13 can start any time after spec 2; spec 17 comes after the Record and Stream panels
(specs 9 and 10), since they will add fixes that belong in it (maintainer, 2026-11-23).

The 1080p120 runs a spec could not make, for want of a PS5 game with a 120 Hz mode, wait for one
combined test after the last spec, so they do not hold the roadmap back (maintainer,
2026-11-26). Waiting: spec #6's T009 and T029 at 1080p120 on both systems.

## Specs

### 1. Stack spike

Validates Rust + GStreamer + Slint before any feature work. The findings go into the plan as
decisions; the spike code is not merged.

Done: [findings](../specs/20261026-154808-stack-spike/findings.md). Slint confirmed with the
app's own render loop; the "Open questions for later specs" section there lists what each later
spec inherits. The spike code is kept under the tag `spike/stack-20261026`.

```text
/speckit-specify Stack spike, before any feature work (see docs/roadmap.md #1). Two goals:
(1) Preview latency: open a capture card in its native mode and measure glass-to-glass latency
on three paths: GStreamer to a native window (D3D11/D3D12 on Windows, Vulkan or GL on Linux),
GStreamer to a texture inside a Slint UI, and a browser getUserMedia preview as reference. Also
play the card's audio on a chosen output with the lowest latency and measure it.
(2) Slint UI: build 2-3 visual directions of the main screen (video taking most of the window,
minimal chrome, capture info overlay, source picker, dock) to compare look and feel.
Constraints: no outlines, very little text; Ninjoy prints in old/_refs/ninjoy-2026-10-23 are
inspiration only; brand orange #FF7304 and logo from old/capturax-react/brand. Windows first,
Linux checked too. Old implementation for reference: old/capturax-react.
```

### 2. App shell

Done: [handoff](../specs/20261104-112852-app-shell/handoff.md),
[latency](../specs/20261104-112852-app-shell/measurements/latency.md) and
[acceptance](../specs/20261104-112852-app-shell/measurements/acceptance.md). Carried to spec #3:
keeping the GPU awake on Linux (SC-001 not met there at idle clocks), the Windows stalls at
presentation mode changes and language switches. Leaving fullscreen back to a snapped place
on Windows goes to the next spec that touches the window.

```text
/speckit-specify App shell (see docs/roadmap.md #2): the Rust + Slint application skeleton
chosen by the stack spike: own winit + wgpu render loop with the video presented from its own
thread and Slint drawn as a layer over it (stack spike findings, research R13 and R15), the Float
direction's frameless window and chrome. Covers F8, F39, F40, F46, F48, F49, the settings storage part of F41, and a common
way to show empty and error states (F11). Includes the theme tokens from the spike's chosen
visual direction, i18n infrastructure (English and Portuguese), the portable settings file with
the per-user fallback, and CI (format, lint, tests, build on Windows and Linux).
```

### 3. Device preview

Done: [handoff](../specs/20261106-170507-device-preview/handoff.md),
[latency](../specs/20261106-170507-device-preview/measurements/latency.md),
[stalls](../specs/20261106-170507-device-preview/measurements/stalls.md) and
[acceptance](../specs/20261106-170507-device-preview/measurements/acceptance.md). The Linux GPU
clocks and the Windows stalls the app shell carried are settled (the NVIDIA performance request;
the one stall left, leaving fullscreen, is the system's). Carried on: the GPU request on AMD and
Intel GPUs and the Accelerate GPU setting (spec #15), the KWin fullscreen spikes while the
interface animates (to look into if they matter in use), and the latency estimate reading low in
the 1080p120 modes.

```text
/speckit-specify Device preview (see docs/roadmap.md #3): covers F1-F4, F6, F7, F11, F43 and F52
from docs/product.md. Device list with hot plug, native modes, the automatic modes (source, max resolution, max FPS), reconnect,
latency and FPS measurement, explicit empty and error states. Must state a latency budget and
how it is measured (constitution principle I); the stack spike measured 30.4 ms median at 1080p60
on Windows with Direct3D 12 + Mailbox, and lists the open questions this spec inherits. Also
investigate the Windows stalls at presentation mode changes the app shell measured (focus change
229-401 ms, entering fullscreen 51-73 ms; app shell research R4).
```

### 4. Preview audio

Done: [handoff](../specs/20261113-103922-preview-audio/handoff.md),
[latency](../specs/20261113-103922-preview-audio/measurements/latency.md),
[drift](../specs/20261113-103922-preview-audio/measurements/drift.md) and
[acceptance](../specs/20261113-103922-preview-audio/measurements/acceptance.md). WASAPI directly on
Windows (shared or exclusive per device) and PipeWire directly on Linux; on Windows the output
is reopened at the first quiet moment after 5 minutes to keep the delay steady. Carried on: why
the delay after a Windows output grows 0.5–0.9 ms per minute (the reopen covers it), and keeping
the display awake while a preview is visible (Windows turns the screens off for inactivity).

```text
/speckit-specify Preview audio (see docs/roadmap.md #4): covers F12-F14 from docs/product.md.
Lowest-latency playback of an audio input on a chosen output, paired automatically with the
video device, with volume and mute, and F47 (exclusive mode per device). On Windows through WASAPI
directly, as the stack spike's engine; it must measure the 30-minute drift the spike left open,
and the Linux path. Must state a latency budget and how it is measured.
```

### 5. Screenshot

Done: [handoff](../specs/20261121-134830-screenshot/handoff.md),
[acceptance](../specs/20261121-134830-screenshot/measurements/acceptance.md),
[latency](../specs/20261121-134830-screenshot/measurements/latency.md) and
[probes](../specs/20261121-134830-screenshot/measurements/probes.md). PNG saved off the
preview's thread and copied to the clipboard, an outline flash and a capture sound on the
preview's output; global hotkeys through `RegisterHotKey` on Windows, X11 key grabs and the
GlobalShortcuts portal on Linux (window-only without it). The Folders category is ready for the recordings folder of spec #9.

```text
/speckit-specify Screenshot (see docs/roadmap.md #5): covers F19 from docs/product.md.
```

The global hotkey framework of F50 and the screenshot key come here, not in spec 9 (maintainer,
2026-11-21): a screenshot needs its key while playing.

Its capture sound plays on the output chosen for the preview audio; later specs may add sounds
for their events the same way (maintainer idea, 2026-11-22).

### 6. Preview extras

Built: [handoff](../specs/20261123-213544-preview-extras/handoff.md),
[latency](../specs/20261123-213544-preview-extras/measurements/latency.md) and
[acceptance](../specs/20261123-213544-preview-extras/measurements/acceptance.md). The ambient light
is a blurred copy of an older frame drawn under the video, so it adds no latency (Windows 1080p60
windowed: 28.9 ms median glass to glass with it on, 29.7 ms in spec #3 without it); hiding the
preview releases the device and the preview's audio and is kept across restarts (product.md's
"Hide preview and its audio" decided: FR-012); the bubbles are dragged to any corner and pinned,
one arrangement for the app. Merged; still pending: the latency run with pinned bubbles on CachyOS
at 1080p60 (T029). The 1080p120 runs go to the combined test after the last spec (see above).

```text
/speckit-specify Preview extras (see docs/roadmap.md #6): covers F9, F10 and F42 from
docs/product.md: ambient light, hiding the preview, and the capture info overlay (bubbles that
can be pinned, reordered and anchored to any corner; the detached window was dropped in the
stack spike).
```

### 7. Screen and window capture

Merged into #9 (maintainer, 2026-11-26): screens, windows and output audio are sources of the
Record and Stream panels, which come with recording, so building them before it needed temporary
rules (screens in the preview's device menu) that recording would undo.

### 8. Output audio

Merged into #9 (maintainer, 2026-11-26), for the same reason.

### 9. Recording

Built: [handoff](../specs/20261126-171330-recording/handoff.md),
[acceptance](../specs/20261126-171330-recording/measurements/acceptance.md),
[latency](../specs/20261126-171330-recording/measurements/latency.md),
[probes](../specs/20261126-171330-recording/measurements/probes.md) and the maintainer's
[test plan](../specs/20261126-171330-recording/measurements/test-plan.md). #7 and #8 are merged
into it. Every task is built and the maintainer accepted it on Windows 11 and on CachyOS against
User Stories 1 to 5 (SC-011, 2026-12-09).

One spec, one pull request, its user stories built and accepted in order (record a device;
screens and windows; PC sound per app and the mix; separate tracks, presets and the recording
screenshot key; tray and taskbar status). The live (#10) reuses its capture, audio and encoding.

```text
/speckit-specify Recording (see docs/roadmap.md #9): covers F5, F15-F17, F20-F27 from
docs/product.md: the Record panel (inspired by Discord's live menu, in the app's style; the Stream
panel is added by spec 10) with its source picker (devices; screens and windows with a Screens
and an Apps tab and preview images on Windows, the system's picker on Linux Wayland and X11), View
recording, the output audio (sources per output up to 8, PC sound per app with exclusions through
Windows process loopback and Linux PipeWire, mix on track 1 and optional separate tracks), MP4
recording with presets, crash-safe, the F50 recording hotkey and recording screenshot key
(several hotkeys may share a key; the framework and the preview screenshot key come from spec 5),
and the recording status of F51 on the tray icon and the taskbar button. The tray's Record entry
and Ctrl+Shift+F10 open the Record panel in the main window (the compact window comes in spec 14).
```

The panel's look is decided on a mockup page before the spec, from a prototype the maintainer
draws (maintainer, 2026-11-26).

Screenshots with outputs running are decided (product.md F50): the preview, recording and live
each have their own screenshot key; the live's is spec #10's.

The recordings folder (default Videos/CapturaX) is a second row in the settings' **Folders**
category, beside the screenshots folder from spec 5, reusing its row (maintainer, 2026-11-23).

### 10. Direct link

Built: [handoff](../specs/20261210-141616-direct-link/handoff.md),
[acceptance](../specs/20261210-141616-direct-link/measurements/acceptance.md),
[latency](../specs/20261210-141616-direct-link/measurements/latency.md),
[live delay](../specs/20261210-141616-direct-link/measurements/live-delay.md) and
[probes](../specs/20261210-141616-direct-link/measurements/probes.md). Every task is built and
the maintainer accepted it on Windows 11 and on CachyOS against User Stories 1 to 5 (SC-011,
2026-12-21); the summary opens acceptance.md.

[Spec](../specs/20261210-141616-direct-link/spec.md) decided on the Stream panel
mockup https://claude.ai/artifact/BLhH4GPkJmY7DbyKs1SspR (maintainer, 2026-12-10). The link exists
only during a live and reaches every path that works (IPv4, IPv6, local network); port and UPnP
are in the settings; no viewer list or blocking.

```text
/speckit-specify Direct link live (see docs/roadmap.md #10): covers F28-F33 and the viewer page
F38 from docs/product.md, the Stream panel (F25, F27), the F50 global hotkey (opens the Stream
panel, stops a live) and the live screenshot key, the tray's Live entry (F48), the streaming status of F51 and the optional
live password (F53). The PC serves the stream; automatic network setup; hardened server.
```

### 10a. Hardening

In progress: [spec](../specs/20261215-012231-hardening/spec.md), from the read-only comparison with
OBS Studio and Sunshine ([reference-comparison.md](../specs/20261210-141616-direct-link/reference-comparison.md)):
faults both survive and CapturaX did not (a card's signal stopping, a graphics driver reset, a
screen capture not starting, screens turning off, per-app sound failing to attach, a stale Linux
choice), and AQ on NVENC recordings. Built on its own branch from the direct link branch and
merged after it (maintainer, 2026-12-15).

### 10b. Code structure

Asked by the maintainer (2026-12-17), after the hardening: other people will run the app on their
PCs and networks, so the code must be complete, reliable and stable, without duplicates,
workarounds or dead code. Direction: `App` becomes a thin router and each feature (preview, audio,
recording, live, screenshot, hotkeys, tray) owns its state and follows
`handle(event) -> Vec<Command>`, its logic pure and tested. A diagnosis of the code comes first;
no code before the spec is approved. The review also takes each technique in use (capture, audio,
encoding, the live's server and page, the platform code) and compares it with how similar open
source programs and the systems' own APIs do it: is ours correct, is there a more robust one?
Findings with their sources go in research.md. The maintainer does not know Rust or Slint: the
agent makes the technical choices and explains each in plain words, with a recommendation. No
guide for people for now.

Built and checked on both systems (2026-12-25): [spec](../specs/20261221-204822-code-structure/spec.md).
The app behaves as before, and the latency did not change. The diagnosis (2026-12-21,
[diagnosis/](../specs/20261221-204822-code-structure/diagnosis/) and
[research.md](../specs/20261221-204822-code-structure/research.md)) found three groups: the
structure, faults in our own code, and gaps on other PCs and networks. The maintainer kept only
the structure here (2026-12-21); the other two groups are #10c and #10d, which build on the new
structure.

```text
/speckit-specify Code structure (see docs/roadmap.md #10b): a diagnosis of the code built so
far, then App as a thin router and each feature owning its state through
handle(event) -> Vec<Command>, pure and tested; no duplicates, workarounds or dead code; each
technique in use compared with similar open source programs and the systems' APIs. No new feature.
```

### 10c. Reliability

Built and checked on both systems (2026-12-26): [spec](../specs/20261225-232827-reliability/spec.md).
The latency did not change. What was not tested, and what covers each requirement:
[measurements.md](../specs/20261225-232827-reliability/measurements.md), "Every requirement".

Decided by the maintainer (2026-12-21), from the diagnosis of #10b: the faults found in our own
code, each one a silent stop, a lost frame or a crash that does not depend on the user's
hardware. Details and sources: the #10b folder's `diagnosis/bugs.md`, `hygiene.md`,
`tech-audio-platform.md`, `tech-media.md` and `tech-live.md`.

- A device whose stream fails while it stays listed (Windows refused to turn the C920 off but
  broke its stream; hardening measurements.md, 2026-12-21) reopens by itself, as does a Windows
  audio device that reports itself invalid while it stays active (a sample rate change, an audio
  service or Voicemeeter restart). Decided: only a source that had already played reopens by
  itself (not a first open, not **In use**); it retries after about 1 s, 2 s, then every 5 s;
  the preview shows **Reconnecting** with **Try again** and gives up after 60 s, back to **Could
  not open**; a recording or a live keeps trying while it runs. Today the recording and the live
  also stay on the last frame.
- A file recording waits up to 100 ms for a late frame before repeating the last one, so a busy
  PC's short stalls do not cost frames; the live and the preview keep their low delay (decided).
- The recording's real-time sync tests (`crates/record/tests/pipeline.rs`:
  `a_flash_and_a_beep_pushed_together_stay_together`,
  `a_flash_and_a_beep_stay_together_in_a_live_stream`, `thirty_seconds_of_1080p30_with_two_sources`,
  and `app/src/sound/tap.rs` `a_tap_records_a_continuous_track_through_a_gap`) fail now and then
  on CI: they must not depend on the machine's speed (a simulated clock; one real-time smoke test
  that asserts only what holds everywhere).
- A thread's panic reaches the log; no `expect` takes the app down at Go live; a GStreamer
  property a distro does not know is logged, not a crash; a poisoned lock on the audio path does
  not panic.
- An encoder is dropped for the run only on an error that will repeat, not on a passing one (a
  session limit); its check is not cut by a cold driver (the 1 s budget starts after it opens).
- Disconnected or Failed is decided by the device list's own event, not a fixed 1 s wait.
- Linux: the first PipeWire connection is retried like a lost one, with a state in the UI.
- Linux: a capture device whose node cannot be opened for lack of permission (`chmod 000`) shows
  the blocked state, not **No device**; while a device is gone (unbound), the Virtual Cam's Auto
  audio row does not name another device's input (it reads `Auto (ezcap…)`, before `Auto (none)`).
  Found by #10b's regression pass (T048), the same on `main` (maintainer, 2026-12-25).
- Windows exclusive output skips a write on a timed-out wait.
- Windows: while the tray icon's menu is open the app's main loop stands still, and past 10 s the
  app takes the pause for a wake from sleep and reopens the preview. The loop must keep running with
  the menu open, and a wake must be told from a stalled loop (look at the system's own suspend and
  resume events). A recording and a live go on meanwhile. Found by #10b's regression pass (T053), the
  same on `main` (maintainer, 2026-12-25).
- The live's server: IPv6 clients are counted by /64 (one home network cannot fill the address
  table and lock new viewers out, or try passwords without limit), a full table drops the oldest
  idle record, a global budget for wrong passwords, at most 2 streams per viewer key, slots kept
  for viewers with a valid key, and a shorter wait for a request's head when most slots are taken
  (`diagnosis/tech-live.md` 1.2; maintainer, 2026-12-25).
- A device marked as missing is cleared when the live prepares it again (an Apply) but not when the
  recording does. The two came from copies that drifted; #10b kept both on purpose. Decide which is
  right and make it one rule (`app/src/features/device_source/logic.rs`, marked `#10c`; maintainer,
  2026-12-25).

```text
/speckit-specify Reliability (see docs/roadmap.md #10c): the faults in our own code found by the
diagnosis of spec 20261221-204822-code-structure: sources that fail while listed reopen by
themselves (video and Windows audio), the recording's 100 ms frame tolerance, tests that do not
depend on the machine's speed, panics logged and no crash on known failures, encoders kept after
passing errors, the live server's per-/64 limits. No new feature.
```

### 10d. Compatibility

Built and checked on both systems (2026-12-29): [spec](../specs/20261227-105904-compatibility/spec.md).
The preview's latency did not change. What covers each requirement, and what was only simulated or not tried (Intel
encoders, real routers, older Windows, Safari and others):
[measurements.md](../specs/20261227-105904-compatibility/measurements.md), "Every requirement". The rest
of what the source comparison found is #10f.

Decided by the maintainer (2026-12-21), from the diagnosis of #10b: what breaks or degrades on
PCs, systems and networks other than the maintainer's. Details and sources (some cited from
memory there, to be checked first): the #10b folder's `diagnosis/tech-media.md`,
`tech-audio-platform.md` and `tech-live.md`.

- Video: screens wider than 4096 px (hardware H.264 limit) in a Native recording or live; Intel
  VA-API low-power encoders and a second GPU's encoders; hybrid-GPU laptops (one adapter for
  capture, preview and encoder); DirectShow-only capture cards; devices that report size ranges;
  a color matrix override and a steadier Auto range; multi-threaded conversions; Linux portals
  that offer only DMA-BUF; HDR screens and surfaces; desktop duplication falling back to WGC;
  AMD and Intel encoders without a CPU copy; live rate control per vendor and an "encoding
  overloaded" warning.
- Audio: Windows before 2004 (per-app sound), a real resampler, surround channel mapping,
  PulseAudio-only Linux; a larger PipeWire quantum (256 instead of 128) when the output keeps
  reporting gaps, measured first (`diagnosis/tech-audio-platform.md` 2.2; maintainer, 2026-12-25).
- Linux desktop: tray when autostart beats the panel, keep-awake on X11 window managers, folder
  picker without the FileChooser portal; on a desktop without global shortcuts (Sway), the notice
  that the hotkeys work only in the window says why (maintainer, 2026-12-25).
- Live: viewer page buffering (merged appends, quota trimming, a target that grows after
  stalls), router choice, discovery and mapping retries, the 718 answer, address changes during a
  live, an amber tag on an IPv6 link without a pinhole; CGNAT detection by STUN needs a
  constitution change (principle V), the maintainer's call.
- The latency bubble's constants measured on one setup.
- Dropped by the maintainer (2026-12-27), from the plan's research: portals that offer only DMA-BUF (no desktop
  does) and the larger PipeWire quantum (no gaps at a normal load). DirectShow-only cards already appear through
  GStreamer: that path is proven and its limits listed, with no source of our own.
- A screen capture's first frame is sometimes the black background, without the picture, on a loaded PC
  (`fed_pictures_are_scaled_with_bars_and_follow_a_new_size` in `crates/capture/src/screen.rs` fails by chance: 9
  of 48 runs under load on `main` at `566cb89`). To see first: whether a real recording or live can start with
  that black frame too; then fix the cause, not only the test (maintainer, 2026-12-26).

```text
/speckit-specify Compatibility (see docs/roadmap.md #10d): what breaks or degrades on other PCs,
systems and networks, from the diagnosis of spec 20261221-204822-code-structure: wide screens and
encoder limits, Intel and second-GPU encoders, hybrid-GPU laptops, other capture cards and color,
Linux portals and desktops, audio resampling and surround, the viewer page's buffering and the
router. No new feature.
```

### 10f. Source fixes

Decided by the maintainer (2026-12-28): short, right after #10d and before #10e. #10d compared our code with
established open source projects (T051a) and fixed what belonged to it; this spec fixes the rest that is worth
it. Each item, with its source and place in our code, is in #10d's
[source-comparison.md](../specs/20261227-105904-compatibility/source-comparison.md), by ID.

- Faults: a device that comes back after No signal and fails with another error is not tried again (CAP-2); the viewer
  page stays loading after a 503 (LIV-3); on Windows a second app can open once the single instance listener ended
  (PLA-1); a settings file that is only locked is taken as damaged, and defaults may be saved over it (PLA-2).
- Small differences that fail or lose something. Capture: KDE's portal with several streams (SCR-4), an option Windows
  refuses ends the capture (SCR-7), the pointer in a window before 24H2 (SCR-6), Lowest latency's frame taken before
  the wait (CAP-3, measured first). Sound: wrong capture times (AUD-3), a Linux recording's sound after PipeWire
  restarts (AUD-4), virtual sources (AUD-8), exclusive mode refused (AUD-9). Recording: up to 1 s of raw frames held
  (REC-7), the copy left by a crash (REC-10), the automatic bitrate at 1440p and 4K (REC-13). Live: the search sent to
  the gateway itself (LIV-6), a refused IPv6 renewal (LIV-7), a lost STUN packet (LIV-19), and the page's refused event
  stream (LIV-29). System: a failed settings save (PLA-3), a second start while
  the app is busy (PLA-7), the Linux clipboard at exit (PLA-8).
- Choosing a program's file for its sound on Linux (maintainer, 2026-12-28; found in #10d's T049): `pick_executable` has only the
  portal, so where the portal has no file dialog the button does nothing and says nothing. The folder's other pickers
  (`ask_folder`) and its notice already exist.
- Dependencies with known vulnerabilities (maintainer, 2026-12-28; found in #10d's T046 with `cargo deny check
  advisories`): `serde_json` to 1.0.157 or later (RUSTSEC-2026-0649, 0650, 0659), `url` to 2.5.9 or later (RUSTSEC-2026-0592)
  and `zbus` 5 to 5.19.1 or later (RUSTSEC-2026-0724; `zbus` 6 is already fixed). Then the CI checks advisories too: today it
  checks only licenses and bans. Six crates are only unmaintained, with no safe upgrade (`pin-utils`, `proc-macro-error`,
  `ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`): each replaced, or ignored in `deny.toml` with its reason.
- Left out, each its own outcome, with no place yet: HDR capture cards (CAP-10), interlaced modes (CAP-7), exact 59.94
  rates (REC-6, CAP-8), NVENC lookahead and two passes (REC-3), a longer resampler for recordings (AUD-5), portal hotkeys
  after a restart (PLA-4, PLA-5). The other differences are rare or cosmetic and stay only in the comparison.

```text
/speckit-specify Source fixes (see docs/roadmap.md #10f): the faults and small differences of earlier specs found
by comparing our code with established open source projects, listed there by ID with their sources in
specs/20261227-105904-compatibility/source-comparison.md; and the dependencies with known vulnerabilities updated, with
the CI checking advisories. Short spec, no new feature.
```

### 10e. Design system

Asked by the maintainer (2026-12-17): each new panel brings its own one-off pieces. Its own spec,
before the fixes of #17, which then use it. Counted that day in app/ui: one `Select` (12 uses,
fine); buttons in `ActionButton`, `IconButton` (its `text` makes it a text button too),
`AddButton`, `WindowButton`; four text fields written apart (`FieldRow`, `MbpsField`,
`PasswordRow`, `ExecutableField`); corners of 12 px written by hand, no token; spacing mostly
literal (4, 6, 8, 10 px). Wanted: tokens, reusable elements and their rules, a page with every
element, and a test that fails on a one-off, as the i18n and platform boundary tests do.

Start from the design system mockup, reviewed and approved by the maintainer (2026-12-22):
https://claude.ai/artifact/8vqBei9MTUV1fKnaVRsz2e (private to the maintainer's account). It has the
tokens, one element per kind with its measures and states in both themes, sample screens, the
decisions taken, the duplicated elements found in the code and what each one becomes, the #17 items
it already draws, and the approved texts. It is a drawing in HTML: the Slint code does not exist yet.

```text
/speckit-specify Design system (see docs/roadmap.md #10e and its mockup): tokens (colors, corners, spacing,
sizes), one reusable element per kind (buttons, text fields, selects, switches, segmented
controls), a page showing every element in both themes, and a test that fails on a one-off
element. The existing panels move to it; the fixes of #17 come after and use it.
```

### 11. Server

Goal for #11 and #12: the most robust and reliable solution, proven by tests (maintainer,
2026-12-25). Research from zero: compare how established projects and the standards solve it, and
measure the candidates. The old app's solution is a stopgap: it may be one of the candidates, and is
adopted only if it wins the comparison and the tests, never because it already works.

Situations met in real use, which the chosen solution must pass on real networks:

- A viewer behind CGNAT, with the streamer behind a restrictive NAT too.
- A connection that fails: the viewer page says so, distinct from "not live".
- Several viewers at once on a busy streamer's PC, for longer than 15 minutes: small text on the
  screen stays readable for all of them.
- Short network drops, repeated: the live returns to its full quality by itself.

```text
/speckit-specify Self-hosted server (see docs/roadmap.md #11): covers the server side of
F34-F37 and F53 from docs/product.md: signaling, viewer page, TURN fallback, passwords (server
and optional live password) and link names,
as a container image with a compose file and one data volume. Replaces the old relay in
old/capturax-react/relay. Deployed by the maintainer on an ARM (Oracle Ampere) VPS that hosts
other projects behind a shared reverse proxy.
```

### 12. Peer-to-peer live

The research and the cases of #11 cover this spec too.

```text
/speckit-specify Peer-to-peer live (see docs/roadmap.md #12): covers the app side of F34, F36
and F37 from docs/product.md: streaming through the self-hosted server with WebRTC, server
settings and password status in the app, link names, and the optional live password (F53).
No server is built in: the Server link choice and the CGNAT card's Server button appear only
once the user sets a server that accepts them (F36; spec 20261210-141616-direct-link FR-013).
```

### 13. Packaging and updates

The **Configure firewall** action also covers Linux: a distro firewall (ufw enabled with incoming
denied on CachyOS; firewalld on others) blocks the live's port from other devices while the page
opens on the PC itself (maintainer, 2026-12-25, from #10b's Linux sitting).

```text
/speckit-specify Packaging and updates (see docs/roadmap.md #13): covers the installer and
firewall parts of F41, F44 and F45 from docs/product.md: Windows installer, Linux AppImage,
bundled GStreamer, Configure firewall action, update check with automatic install.
```

Linux: since spec #5 the app writes a hidden `capturax.desktop` (needed by the Wayland
shortcuts portal) when no package installed one. This spec adds the app's icon to it and an
option "Show in the applications menu" (maintainer, 2026-11-23).

### 14. Compact windows

```text
/speckit-specify Compact windows (see docs/roadmap.md #14): covers the compact windows of F25 and
the Settings entry of F48 from docs/product.md. When the main window is not visible, the tray's
Live, Record and Settings entries and the Ctrl+Shift+F9 / Ctrl+Shift+F10 hotkeys open that panel as a compact
window of its own on the desktop (the same panel, same size and look, without the preview and
without opening the preview device); `--live`, `--record` and `--settings` start the app that way (a running
instance opens them). Live and Record can be open at the same time. Reuses the panels built in
specs 9 and 10.
```

### 15. Accelerate GPU

After a usable app with a working live (maintainer, 2026-11-07).

```text
/speckit-specify Accelerate GPU (see docs/roadmap.md #15): covers F55 from docs/product.md. An
Accelerate GPU setting (Auto: ask the GPU for full clocks whenever needed except on battery; Off:
never; On: whenever needed, on battery too) over the GPU performance request of the device
preview (its research R7). Measure first whether the request helps a live with the preview
hidden (frames dropped, encoding time, GPU state, 1080p60 and 1080p120, with and without it) and
add it to the live only if it does. Decide what the setting does on Windows and how battery is
detected on both systems.
```

### 16. Getting started guide

Last, so its screenshots show the finished app.

```text
/speckit-specify Getting started guide (see docs/roadmap.md #16): covers F54 from docs/product.md.
A short illustrated guide with screenshots of the app: moving the info bubbles, the color range
setting, the mode chosen against the resolution of the signal the device receives, and HDCP (a
black image from a console with HDCP on, and how to turn it off), and a Windows latency tip: keep
MPO on, as turning it off adds about 13 ms to the windowed preview (preview extras
measurements/latency.md). Reopened from the settings.
Decide when it is first shown. Also tooltips on the more complex settings (Accelerate GPU, color
range, presentation), a few words of detail each. Texts in both languages; screenshots per
language and theme if needed.
```

### 22. Screen readers

Decided by the maintainer (2026-12-29), found in #10d's T055: Windows' UI Automation sees the app's window and none of its
controls, though the interface gives them names, so a screen reader finds nothing. Older than #10d; the cause is not known.
After #10e, whose elements carry the names, and before #17. Since #10e each kind of control is one element in `app/ui/elements/`, with
its role, name and state in it (specs/20261229-220534-design-system/contracts/elements.md), so a fix there reaches every panel.

It delivers: the controls of the toolbar, the panels, the settings and the notices found, read and operated by a screen reader on
Windows, in both languages. To check first: whether the fault is in how the app builds its window and draws the interface, or
in Slint; and Linux (AT-SPI), not looked at yet.

```text
/speckit-specify Screen readers (see docs/roadmap.md #22): the app's controls seen, read and operated through Windows' UI
Automation, which today finds only the window, and the same checked on Linux. No new feature, and no change in the look.
```

### 17. UI review

Small layout and look problems collected while the other specs are built, fixed together. Add an
item here when it is found (with the date), instead of fixing it inside an unrelated spec.

What #10e leaves ready: every control comes from `app/ui/elements/` and every color and measure from `app/ui/theme.slint`, with the
rules in [the design system](design-system.md), so a change to an element reaches every panel. `app/tests/design_system.rs` fails on
a value or a control written by hand and `app/tests/contrast.rs` on a color pair hard to read. Already done there, and gone from this
list: the soft orange, one look and one height for the controls, the categories and the rows, and the segmented control's sliding fill.

- F59: a **Log** category in the settings panel showing the log, scrollable (maintainer,
  2026-11-22).
- Audio settings: turning an endpoint's **Exclusive** box on or off makes the list flicker on
  that device's row (maintainer, 2026-11-23).
- Settings panel: larger in a big window and in fullscreen (today at most 760 × 520), so rows
  wrap less; maybe the whole UI a little larger too (a scale above the system's DPI)
  (maintainer, 2026-11-23).
- Double click on the video toggles fullscreen (maintainer, 2026-11-23).
- An open overlay (menu, popover, settings panel) closes when the window is resized
  (maintainer, 2026-11-23).
- Settings panel: closing it while one of its controls' tooltips shows (for example
  **Notification position**'s) leaves the tooltip on screen, since the control is gone and never
  hides it. Calling `Tooltips.dismiss()` in main.slint's `changed settings-open` when it closes
  fixed it in a test (maintainer, 2026-11-26).
- Settings panel: pressing Esc while the close control's tooltip (**Close (Esc)**) shows, with
  the pointer still over the control, leaves the tooltip floating alone in the middle of the
  screen (maintainer, 2026-12-02). Likely the same cause as the item above.
- A panel opened with the mouse while a toolbar select has the keyboard focus: the select's ring and its tooltip (**Device:**) stay
  over and behind the panel until the focus moves. The same before #10e (found in its T036, 2026-12-30).
- Fullscreen: the pointer hides together with the controls and comes back when the mouse moves,
  as in YouTube's fullscreen (maintainer, 2026-11-26).
- Event notices show above an open panel (settings or Record) and its backdrop, every kind, not
  only the recording's over the Record panel; today the others stay dimmed under the panels
  (app shell FR-027 and main.slint's `event-notice-above`; maintainer, 2026-12-02).
- Every scrollable area (the settings categories, the Record panel's lists, the menus, the Log)
  shows that it scrolls (a scroll bar or a fade at the cut edge while there is more) and scrolls
  smoothly with the wheel; today the Record panel's Audio list with many sources gives no sign
  that there is more below (maintainer, 2026-12-02).
- Panels with a footer of controls (the Record panel's Start, View in preview and Stop, and any
  later one): the content above the footer fades into the panel's surface toward the footer (a
  gradient over the content's last stretch), separating the content from the controls without a
  line; applied to every such panel at once, together with the scroll fade above. Seen in the
  record button popover mockup (https://claude.ai/artifact/SYUhrk6M26sXEBXhtp7NtM; maintainer,
  2026-12-04).
- Long names (devices, inputs, windows, apps) stay on one line instead of wrapping: cut with an
  ellipsis and, on hover or keyboard focus, scrolled sideways to show the whole name (as a
  marquee), in rows, menus, selects and bubbles (maintainer, 2026-12-02).
- A trial, to judge whether it gets too busy: an icon beside each setting row's name in the
  settings panel and the Record panel's Quality (for example the toolbar Mode select's
  `aspect_ratio` icon next to **Mode**, and one for each other setting), instead of icons inside
  the controls; kept only if it reads well (maintainer, 2026-12-07).
- Info bubbles: the separator between two values (the recording bubble's `00:12:34 · 1.4 GB`, the
  live bubble's time and viewers) becomes a drawn round dot, 4 × 4 px in the bubble's text color
  and centered on the line, instead of the `·` character, in every bubble at once. The live
  bubble drew it so before the direct link spec matched it to the recording bubble's character
  (maintainer, 2026-12-14).
- Every UI text (labels, tooltips, notices, cards, empty states) in both languages reviewed to be
  less colloquial and more direct: short, impersonal statements in place of conversational
  sentences, for example "Manual forwarding of port 8787 required" rather than "Port 8787 must be
  forwarded on the router by hand" (maintainer, 2026-12-10).
- Stream panel, Quality: the Bitrate row repeats itself ("≈ X Mbps/viewer" under the name, then the
  field and **Mbps**). Only **Bitrate** as the name, the unit after the field as "Mbps/viewer", and
  **Automatic** shortened to **Auto**, so the row takes less space. To settle then: today's line also
  counts the sound, the field only the video (maintainer, 2026-12-16).
- Minimizing and restoring the window shows, for some milliseconds, a piece of the title bar (the
  logo and what follows it) blurred and stretched over the whole window; nothing else is affected
  (maintainer's screenshot, maximized on Windows, 2026-12-15). Not investigated; it looks like a
  frame drawn at the minimized window's tiny size and stretched until the next one.
- Viewer page on the iPhone's Safari: the status bar's strip and the toolbar's strip are painted in the
  theme's background, and the ambient light does not reach them, which cuts the page's immersion (seen
  under iDroid, direct link measurements/acceptance.md "Safari on iOS 27.2 under iDroid", screenshots
  `clips/t052/idroid-wifi-hls-*.jpg`). Research first how video pages fill the iPhone's safe areas
  (`viewport-fit=cover`, `env(safe-area-inset-*)`, `theme-color`, Safari's toolbar tint) (maintainer,
  2026-12-21).
- Preview volume: the curve feels wrong, 40 % is almost silent (maintainer, 2026-12-26, on `Voicemeeter
  VAIO3 Input` in exclusive mode). Today's law is the square (`gain = v²`, about −16 dB at 40 %, preview
  audio research R8), already softened once from the cube, for almost no sound up to 20 %. To see then:
  how other players and the system map their volume, and the level the source itself arrives at. Check
  the source first: that day it was a PS5 recording of a game whose own volume had been turned down, so
  the curve may be right and nothing may need to change (maintainer, same day).
- The toolbar's **Color range** menu goes away; where Color range and **Color standard** (added to that
  menu by spec Compatibility, #10d) go instead is decided here (maintainer, 2026-12-27).

- The screens become the design system mockup's (approved by the maintainer, 2026-12-22;
  https://claude.ai/artifact/8vqBei9MTUV1fKnaVRsz2e). #10e gave the app its elements, colors and measures and kept each screen's
  arrangement; compared screen by screen, this is what still differs (maintainer, 2026-12-30):
  - Record and Stream footers: buttons with icon and text (**Start**, **View in preview**, **Copy link**, **Apply**, **Stop**), today
    mostly icons alone; **Copy link** at the left of the live's footer. Start with the record dot, today a play triangle; while it
    starts, a ring and "Starting…" inside the button.
  - The Record and Stream buttons' popovers: the same actions with text, one under the other, 220 px wide.
  - Stream, Access: the link under the name **Link**, with the copy button and a select for IPv4, IPv6 or local network at the right,
    and the forwarding warning above the rows; today a segmented control and the link in a field below.
  - Icons: a camera for the Record panel's title (today a dot), the gear for **General** (sliders), the lock for **Access** (globe), an
    eye for hiding the preview (a TV) and the TV for the toolbar's **Device** (a camera).
  - The device lists: an icon before each name; the frame rate in the detail line's text ("1920 × 1080, 60 Hz"), today a tag. The
    menus' detail lines the same ("1920 × 1080, 60 FPS").
  - Event notices: the action (**Open**, **Show**) as the grey notice button, today full orange.
  - Tabs: a fainter line under them and names of weight 500 (600 today).
  - Tooltips: the shortcut after the name, smaller and muted, in place of parentheses.
  - Info bubbles: the pin after the value, inside the bubble, today on its corner.
  - Viewer page: the lock inside the password field with an eye button to show it, and the ring beside "Connecting" in the text's
    color. Its right dock and bubbles are #19.
  - Not to copy: the menus on `top` and the toolbar's selects on `panel` (contrast, #10e's research R2 and R8).
  - The mockup's own decisions already listed above: the panels up to 920 × 640, the scrolling, the long names, **Color range** at the
    end of the Mode menu, the bitrate row, and no icon beside each setting (this ends the trial above). Its texts page has the approved
    wording, with **Transmissão** for the place and **Transmitir** and **Parar** for the actions.

```text
/speckit-specify UI review (see docs/roadmap.md #17): covers F59 from docs/product.md and the
small layout and look fixes listed in the roadmap's #17 section, with the screens as in the design system mockup. Both themes, both languages,
all window layouts down to 640 × 360.
```

### 18. Viewer quality

An idea for later, not the next spec (maintainer, 2026-12-16): someone with a slow connection
watches a 1080p 144 Hz, 35 Mbps live in a quality that fits it. Today every viewer gets a copy of
one encoding (direct link spec FR-016, research R1), which this spec changes.

Starting point, not decided: two qualities in the page's settings, the original and a light one
(for example 480p30 at about 1 Mbps; the maintainer's 5G measured 1.6 to 7.0 Mbps and stuttered at
1.5 Mbps plus the sound), the second encoding running only while someone watches it. To measure:
its cost on the preview (constitution I), with hardware and software encoders. An automatic choice
by the page may come after. The peer-to-peer live (#12) should be considered with it.

From the design system mockup (maintainer, 2026-12-22): the viewer picks a lower quality for
themselves, also to save their own data. If the page has the info bubbles (#19), the resolution and
the frame rate they show are those of the quality the viewer picked, not the live's. Left for this
spec: the form of the choice (it may not be a simple selector with one light quality) and its place
(a first drawing put it in the settings' only category, Video, which then holds too many different
things).

```text
/speckit-specify Viewer quality (see docs/roadmap.md #18): covers F60 from docs/product.md.
```

### 19. Viewer page extras

For later (maintainer, 2026-12-22, from the design system mockup): the viewer page shows the same as
the app's preview, each with its own options. The left dock, the ambient light, the watermark, the
shadow and the settings are there since #10; still missing:

- (Since #10e the page has the app's names and values: the colors and measures in `viewer/style.css` are checked against
  `app/ui/theme.slint` by `app/tests/viewer_tokens.rs`.)
- A right dock, as the app's, with a screenshot of the live for the viewer.
- The info bubbles: LIVE with the time since the live started (not since the viewer opened the
  page), the resolution and the frame rate being received (the quality the viewer picked, #18).

Clips stay in [product.md](product.md)'s future ideas.

```text
/speckit-specify Viewer page extras (see docs/roadmap.md #19): the info bubbles and the right dock with a screenshot.
```

### 20. Steady frames without the focus

An investigation of its own (maintainer, 2026-12-26, from the reliability spec's T055). On Windows, with the
PC under heavy load and the window not focused, the card's frames come irregularly (gaps above 20 ms) and the
preview's present waits up to about 26 ms, in bursts; with the focus this was not seen. It is older than the
reliability spec: `main` at `566cb89` does the same
([measurements](../specs/20261225-232827-reliability/measurements.md), "the maintainer's rows"). The cause is not
proven. To find out first: whether the card's frames come late without the app too (a reference run with
GStreamer alone), and what Windows changes for a window without the focus (the threads' priority, the GPU's
scheduling, the way the window is presented); then how OBS Studio and others keep their capture steady.

Also here, found by #23 (2026-12-30): three of the recording's tests fail by chance on GitHub's Windows machines, 7 of 1,500 runs of the
file ([research R5](../specs/20261230-091531-recording-crash/research.md)). In six the video ends 0.1 to 0.3 s after the time recorded
(0.1 s allowed); in one the recording took more than 2 s to finish. To see first: whether a real recording on a loaded PC also ends
late, or only the tests' clock does; then fix the cause, not only the limit.

```text
/speckit-specify Steady frames without the focus (see docs/roadmap.md #20): find why the frames come irregularly and the preview waits on a loaded Windows PC when the window is not focused, and fix it if the cause is in the app.
```

### 21. PulseAudio

For later (maintainer, 2026-12-27, from #10d's spec): sound on Linux systems where it does not go through
PipeWire (Ubuntu 22.04 and Linux Mint 21, from memory: confirm). Until then the app says that PipeWire is
required, and works without sound (#10d FR-026). It is a second sound system to build and keep: preview
audio, recording inputs, System and per-app sound. To see first: how many such systems are still in use by
then, whether OBS's way (the PulseAudio API, which PipeWire systems also answer) reaches the preview's
latency, and the constitution, whose principle III names PipeWire as Linux's preview audio.

```text
/speckit-specify PulseAudio (see docs/roadmap.md #21): the preview's sound, the recording's and live's inputs, System and per-app sound on Linux systems whose sound does not go through PipeWire.
```

### 23. Crash in the recording tests

Found on 2026-12-30 in the CI of #10e's pull request (#22, run 52679958176, first try), which changes nothing in `crates/`: on Windows,
`cargo test -p capturax-record --test pipeline` ended with an access violation (`0xc0000005`) about 2 s after it started. Two tests had
ended by then; which one crashed is not known, since the process ends for all. The four that run side by side at that moment are most
likely among the first by name (a copy dropped, a flash and a beep, a jittered capture, a killed recording).

Not seen before in the runs looked at, and not repeated on the maintainer's PC: 3 runs of the whole file and 27 of those first tests, three
at a time. The cause is not known. It matters outside the tests if it is in the recording itself: a crash there ends the app.

**Result**: the cause was not found. The file ran 1,500 times on ten such machines, and 100 times more with Windows' memory checks on,
without a crash ([research R8](../specs/20261230-091531-recording-crash/research.md)). The CI now keeps the record of a test that crashes
on Windows.

When a failed run has a `crash-*` artifact: download it at once (it is kept 14 days), read it as the
[README](../README.md) says, and compare it with what is known here. A crash in the recording's tests starts a new spec:

```text
/speckit-specify Recording crash with a record (see docs/roadmap.md #23): find the cause from the record kept by run <number>, and fix it if it is in the app.
```
