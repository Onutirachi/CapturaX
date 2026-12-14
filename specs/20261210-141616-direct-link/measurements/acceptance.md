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
