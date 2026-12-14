# Acceptance (manual checks; T043 on, summary in T078)

## Windows (RTX 5070 Ti, Windows 11), 2026-12-13/14: US1 (T043)

The ezcap at 1080p60 with the PS5, release builds; the maintainer with an iPhone and the CachyOS
PC's Firefox as viewers.

**Part 1 (maintainer, 2026-12-13).** The ezcap live plays on the iPhone (sound, fullscreen, ambient
light) on Wi-Fi and on mobile data through the hand-forwarded port 8787; the viewer sounds play as
a viewer joins and leaves; Stop ends the pages as expected; the bubble shows the live. "Sem UPnP"
with the port forwarded by hand is expected until US3 (scenario 2 waits for UPnP). Findings fixed in
T080–T083 (Quality as the live's output, the bubble's and the footer's viewers, the page on a
portrait phone, "Live ended" pages coming back, the page in the app's look); the maintainer checked
the fixes running on 2026-12-14: all work.

**Part 2 (agent, 2026-12-14).** SC-001 preliminary, windowed and fullscreen, with one viewer on the
local network: pass ([latency.md](latency.md)). The live started and stopped from the panel twice
by the script; the CachyOS page left open after Stop came back by itself when the next live started
(FR-020, comeback.ts), one viewer throughout. Not covered this time: a viewer over the internet
during the measured run (no phone at hand), and SC-004's "plays within 5 s" (T052).

Seen during the run, outside this spec: F11 from a maximized window still leaves the taskbar on top
(client 1920x1032; known since the preview audio spec, "found for later").

## CachyOS (RTX 3050, KDE Plasma Wayland), 2026-12-14: US1 (T043, the agent over SSH)

A **simulated capture device** (spec Clarifications 2026-12-14): v4l2loopback fed by ffmpeg at
1920x1080@60, shown as "CapturaX Test Card"; the real ezcap's check on CachyOS is at the start of
T076. Release build at 2ff3250, then T084. Viewers: Firefox on the CachyOS PC (the page) and
headless `curl` viewers (on the PC itself, then from the Windows PC with ufw opened for 8787/tcp).

- **Scenario 1**: the first opening shows Source with the preview's device chosen (the **Preview**
  tag). The Audio list held System only: the simulated device has no paired input; the onboard
  input added with **Add device**. Quality: 1920 × 1080 and 60 with the Preview tag, 6 Mbps
  automatic, ≈ 6.1 Mbps/viewer. Access: the STUN IPv4 with the amber **Sem UPnP** tag.
- **Scenario 3**: Go live served the first key chunk 0.46 s after the click; the panel closed, the
  dock's Live button red, the bubble `AO VIVO 00:00:00 · <eye> 0`; Mode and Color range locked.
- **Scenario 4**: the page plays muted with the crossed speaker in the dock, about 0.45 s behind
  the preview (the test pattern's clock in one screenshot of both).
- **Scenario 5**: two viewers (Firefox and a local `curl`): the bubble and the footer
  `00:02:30 · <eye> 2`; `ViewerIn` and `ViewerOut` played (log; not heard: the PC's output is
  not listened to).
- **Scenario 6**: Stop ended the server in 0.26 s; the page showed "Transmissão encerrada";
  reloading gives the connection error; the page came back by itself 2 s after the next Go live
  (FR-020).
- **Finding, fixed (T084)**: for about a minute after Stop, Go live failed with "Address already in
  use" and Access showed **Porta fechada** / "Porta 8787 indisponível": the closed connections in
  `TIME_WAIT` held the port without `SO_REUSEADDR`. After the fix both work 4 s after Stop with
  connections still in `TIME_WAIT`.
- **Seen, outside CapturaX**: ufw on CachyOS denies incoming connections by default, so no other
  PC reaches the live until the port is allowed (research R19; the README line is T075).
  Spectacle's `-f` (all screens) saves nothing on this KDE; `-m` works.

SC-001 preliminary on CachyOS: pass ([latency.md](latency.md)).
