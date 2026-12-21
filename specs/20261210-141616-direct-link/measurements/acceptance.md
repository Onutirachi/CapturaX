# Acceptance (manual checks; T043 on, summary in T078)

## Summary (T078), 2026-12-21

Windows: Windows 11, RTX 5070 Ti, the ezcap with the PS5 or the CachyOS PC's HDMI. Linux: CachyOS, KDE Plasma 6
Wayland, RTX 3050, the ezcap from the PC's own HDMI (a simulated capture device before 2026-12-21). Details below, in
[latency.md](latency.md) and in [live-delay.md](live-delay.md). The column is the system the app ran on.

| Criterion | Windows | Linux |
|---|---|---|
| SC-001 preview during a live | Pass: +0.1 ms median, +0.1/+0.2 ms p95, every frame presented (windowed, fullscreen; again on the Balanced plan: +0.1/+0.1 ms); glass to glass +0.6 and −0.3 ms against no live, the PS5 at 29.7 ms (29.0 before the live was built) | Pass: +0.1 ms median, +1.0/+0.8 ms p95 (maximized at the limit), every frame presented; glass to glass +0.3 ms |
| SC-002 frames, 30 min, 3 viewers | Pass: Chrome, Edge, Firefox 100.00 %, longest gap 76 ms | Pass: Chrome, Edge 100.0 %; Firefox 98.49 % with three headless browsers on one PC, 99.99 % alone |
| SC-003 A/V sync | Accepted (maintainer): the stream −15 → −38 ms in 30 min; the page filmed −35 to −43 ms, after 30 min about −40 to −48 ms (estimate) | Judged on what CapturaX adds, nothing measurable (maintainer): the card's own sound hold shrinks by about 2 ms a minute, the same without CapturaX (T094, research R22); the stream left ±45 ms after 29 min in the second live |
| SC-004 delay | Pass: plays in 0.53–0.58 s; continuous 0.41–0.89 s (LAN, Wi-Fi, 5G), HLS 3.29–4.46 s; the iPhone's from the spike (0.51 s, about 4 s) | Pass: the portal's window, plays in 0.27 s; continuous 0.54 s, HLS 4.14 s |
| SC-005 Apply and Stop | Pass: 10 of 10 each; Apply 0.20–0.74 s, "Live ended" within 0.06 s (Firefox and an Android phone) | Apply's pause 0.12–0.69 s, "Live ended" 0.26–0.4 s after Stop (T064, T065, T043, T052; not ten tries: the same server and page) |
| SC-006 password | Pass: 10 of 10 continuous and HLS, no MP4 box before the right password, every wrong one refused | No media request before the right one, plays 20 of 20 (T058, from the page's requests) |
| SC-007 Access | Pass: the maintainer's network (address by lookup, amber tag; UPnP off; port taken); the fake-router tests 10 of 10 | The fake router: every opening made at Go live and gone at Stop, after a kill, at quit; each IPv4 state and the IPv6 link (T055–T057, T060) |
| SC-008 server probe | Pass: refusals only, no file read, the settings and the preview unchanged | Pass: the same; `strace` shows no file opened |
| SC-009 browsers | Pass: Chrome 159, Edge 159, Firefox 162, sound after the speaker | Pass: Chrome 159, Edge 159, Firefox 162 |
| SC-010 recording and live | Pass: the device opened once; the recording 3 repeated frames in 10 min, the live as SC-002 | Pass: the same; the recording 0 repeated |
| SC-011 the maintainer's acceptance | Accepted against User Stories 1 to 5 (maintainer, 2026-12-21) | Accepted against User Stories 1 to 5 (maintainer, 2026-12-21) |

Phones (SC-009): Chrome on Android plays with sound on Wi-Fi and 5G (the 5G cannot carry 1080p60 smoothly); Safari on
iOS 27.2 under iDroid plays with sound, continuous and HLS, its smoothness and delay iDroid's; the real iPhone played
the app's live in T043 part 1 and the spike's on Wi-Fi and 5G.

Open, by decision: a minimized window still casts on KDE, the portal tells nothing of it (FR-007, Linux, accepted);
the iPhone's status and toolbar strips in the theme's color (roadmap #17); remembered sound (T089, not approved).
Never run, no hardware or setup for it: a real UPnP router, a real IPv6 viewer, HDR screens, the capture fallback
before Windows 11 24H2. Found outside CapturaX: the ezcap sticks after every sleep on Windows (T093); its sound drifts
against its picture (T094).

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

## Windows (RTX 5070 Ti, Windows 11 26300), 2026-12-14: full-rate screen and window capture (T085)

testufo.com (3 UFOs, 960 px/s) in Chrome on the AOC 27G2G4 at 1920x1080 144 Hz; new pictures a
second counted with `crates/capture/examples/new_pictures.rs` (decode, compare to the picture
before) or, for the capture alone, `crates/platform/examples/full_rate.rs`. Target: 140 or more.

| Check | Before (T048) | T085 |
|---|---|---|
| Capture alone, the screen | 48.1 (`capture-api=wgc`) | 138.7, 140.4 |
| Capture alone, the window (client area / with title bar) | — | 140.7 / 139.0 |
| Live, the screen, a headless viewer's 30 s | 47.8 | 142.7 (build before the feeder fixes), 141.4 with the window below |
| Live, the Chrome window, 30 s | — | 141.4 (143.9 frames/s) |
| Recording, the screen, 30 s | — | 141.0, 141.7 (144.0 frames/s); plain MP4 copy works |

- The new pictures the stream misses are Chrome's: a temporary probe in the feeder measured each
  picture 0.3 ms (at most 1 ms) after Windows composed it, yet gaps of 14–21 ms between pictures,
  so Windows composed no new Chrome picture then. The same run gave 121–134 when a Chrome tab on
  this PC played the live (two 144 fps pages in one browser on two monitors) and 129 in a
  recording while UI automation disturbed the page. To look at the result, watch on another
  device or in another browser, with only the testufo tab open; a window covered by another one
  stops being painted by Chrome (36 s of no new picture in a window recording with CapturaX over
  it).
- Two feeder faults found and fixed on the way (research R21): a frame and the next slot's
  repeat with the same time (the plain MP4 copy failed with "Buffer has no PTS"), and frames
  dropped when the screen's refresh drifts across the output's slots (up to 20 a second).
- Not measured: a window recording (the window's capture path is the live's, measured above);
  left to T051's window scenarios.

## CachyOS (RTX 3050, KDE Plasma Wayland), 2026-12-14: per-app sound in the live (T049, the agent over SSH)

Simulated capture device (as T043), two apps playing into a test null sink: `paplay` (binary
`pacat`, so its key is `pacat`) a 1 kHz tone and `gst-launch-1.0` a 3 kHz tone. Go live by
clicks, a headless viewer on the PC itself for 20 s, the stream's audio decoded and each tone's
level measured per second (`~/capx/t049.sh`, `t049-tones.py`; copies in `target/t049/`).

| Run | `[live]` Audio | 1 kHz (pacat) | 3 kHz (gst) |
|---|---|---|---|
| A | System on, `exclude = ["pacat"]` | −140 dBFS (silence) every second | −10 dBFS |
| B | System on, `exclude = ["gst-launch-1.0"]`; `pacat` an App source | −21 dBFS | −115 dBFS (silence) |
| C | System off, no sources | no audio track (as before T049) | — |

- B's log: System's capture leaves out `["gst-launch-1.0", "pacat"]` (the excluded app and the
  one with its own source), the App source joins as a part (`record tap 2: part 1 joined`).
- `[live]` lines: `tapdrop=0`, `skips=0`, `audio=mix,"System":1.0`.
- A first run with `exclude = ["paplay"]` let the tone through: the key is the binary's name
  (`pacat`), which Choose apps lists; a mistake of the test, not of the app.

## Windows (RTX 5070 Ti, Windows 11 26300), 2026-12-14: US2's scenarios (T051)

The maintainer drove the release build (`--stats`), watching on another device; the agent read
the log and the files. Chrome playing a video, the AOC 27G2G4 at 1920x1080 144 Hz.

| Scenario | Result |
|---|---|
| 1. Source shows Devices, Screens and Windows as in the Record panel | as expected (maintainer) |
| 2. The Chrome window as the source (1920x1032@60): minimize, restore | "Window minimized" over the last frame on the viewer's device, back on restore; log `the window is minimized` / `restored` |
| 2. The window closed | `LiveEnded(WindowClosed)`, the live's notice; the window recording running with it saved with `reason: WindowClosed` |
| 3. System on, `exclude: ["discord"]`, the microphone (Voicemeeter Out B1) | the video and the microphone heard, Discord never (maintainer); the live's mix `"System"`, the microphone |
| View in preview during the window live | `viewing session 3`, back to preview, again; minimize and restore while viewed follow |
| Two window recordings during the window live | `Recording joined session 3`, `left … kept for {Live}`: one session; 31.7 s and 36.4 s, 1920x1032 HEVC, plain MP4 copies work |
| A screen live and a screen recording of the AOC together | `Recording joined session 4`, `left … kept for {Live}`: one session; both 1920x1080@144 (P6's different sizes were run in T048: live 720p60, recording 1080p144) |

- No `WARN` or `ERROR` in the run; `tapdrop=0`, `queue=0`, `skips=0` in every `[live]` and
  `[record]` line.
- **Finding: output slots left empty.** Counting the files' samples (`stts`): the screen
  recording has 4096 frames in 31.78 s (128.9 a second, not 144), 481 of them two slots long;
  the window recordings 59.2 and 59.6 a second (24 and 15 two-slot frames). The `[live]` lines
  agree: the screen live alone sent 141 frames a second, 125–133 once the recording joined; the
  window live 59.6 of 60. Nothing is lost (a frame lasts two slots: the picture is the same as a
  repeat), but research R8 wants a steady stream (a gap in a VFR file works in some players
  only), and gst-discoverer reads 237/4 and 129000/1001. Likely cause (crates/record/src/feeder.rs
  `Pacer`): a repeat waits 1.5 frame intervals after the last frame's arrival, so when the next
  picture comes between 1 and 1.5 intervals later, or the timer wakes late (at 144 the window is
  10.4–13.9 ms), its own slot is two after the last and the one between stays empty. testufo
  (T085) changes every refresh, so it showed none; a video at 30 or 60 fps on a 144 Hz screen
  does.

## Windows (RTX 5070 Ti, Windows 11 26300), 2026-12-15: the feeder on grid deadlines (T086, the agent)

The AOC 27G2G4 at 1920x1080 144 Hz showing GStreamer's moving ball at 60 fps full screen
(`videotestsrc pattern=ball` into `d3d11videosink`), screen recordings by the Record key
(`target/t086/run.ps1`; the maintainer away, their go). Samples counted in the files (`stts`).

| Run | Frames, seconds | Per second | Slot lengths | gst-discoverer | `[record]` |
|---|---|---|---|---|---|
| T051 (before), 1080p144 | 4096, 31.78 | 128.9 | 481 two-slot frames | 129000/1001 | 125–133 a second |
| A: 1080p144 | 4313, 29.95 | 144.00 | all one slot | 144/1 | 720 every 5 s (≈200 repeats) |
| B: 1080p60 from the 144 Hz screen | 1797, 29.95 | 60.00 | all one slot | 60/1 | 300 every 5 s (11–28 repeats) |

- B's repeats are the 60 fps ball's pictures landing on a 144 Hz screen 2 or 3 refreshes apart:
  some 16.7 ms windows get none (a repeat), others two (one dropped); the video's own judder.
- The stamp's distance from the capture (the R21 rule's +22 ms at 144→60) is checked by the
  pure tests (mean within a third of an interval for 120→60, 144→60, 60→30, 240→144); not
  measurable from the files.
- Not run: a live (the same feeder; a frame at the output's rate still goes out on arrival, so
  the live's delay is unchanged by design).

## Router openings (T055, CachyOS, 2026-12-15, by the agent)

The app (release) with the simulated capture device against a fake router on the same PC (SSDP on
239.255.255.250:1900, description and SOAP on its own address). No IPv6 on this network: the
pinhole is covered by the automated tests only.

| Case | Result |
|---|---|
| Go live, Stop | port mapped 0.13 s after the bind, in `live.openings`; unmapped at Stop, list empty |
| Killed while live (`kill -9`), started again | the opening still in the file; the next start asks whose it is and unmaps it, list empty |
| Window closed while live | unmapped, then the app exits; list empty |
| Router that takes 1.5 s for each request | first key chunk 0.25 s after the bind, the port 1.4 s later; unmapped 1.5 s after Stop |
| The same, stopped 2 s after Go live | mapped, then unmapped 1.5 s after Stop |
| No router | first key chunk 0.26 s after the bind; the search gives up in 2 s; Stop at once |
| UPnP off | no search, no request |

## IPv4 states (T056, CachyOS, 2026-12-15, by the agent)

The same fake router, the Access category looked at in screenshots (pt-BR).

| Router | Access before a live | During a live |
|---|---|---|
| Answers, port free | its address, green **UPnP**, no STUN | the same |
| Its address changes during the live | | the new address within 60 s |
| `100.70.1.2` | red **CGNAT**, its card, Copy off | not run |
| Port mapped to another PC | red **Port closed**, its card; **Settings** opens Streaming with Port lit | not run |
| Refuses the mapping (606) | green **UPnP** (it cannot be known) | red **Port closed**, its card, Copy off |
| `0.0.0.0` | STUN's address, green **UPnP** | not run |
| None | STUN's address within 3 s, amber **No UPnP** | the same; opening Access does not repeat STUN |
| UPnP off | STUN's address, no tag, no search | not run |

## IPv6 link (T057, CachyOS, 2026-12-15, by the agent)

The fake router with an IPv6 firewall service, and a made-up global address
(`2001:db8:1234:5678:…`) added to the network card: that PC has none of its own. The Access category
looked at in screenshots (pt-BR).

| Case | Result |
|---|---|
| The PC has an address, before a live | **IPv4 · IPv6 · Local network**; IPv6 picked: the link in brackets, no tag, "May not work: viewers need IPv6."; `link = "ipv6"` saved |
| During a live | green **UPnP** with its tooltip; the whole link fits beside it; the viewer page answers 200 at that address (from the same PC) |
| The address changes during the live | the new link within 32 s, no tag (the router lets the old one in) |
| The address goes during the live | IPv4 chosen within 32 s, IPv6 not offered, `link = "ipv4"` saved |
| The live ends | the pinhole and the port deleted, `openings = []` |
| A router without the IPv6 firewall service, during a live | the link without a tag |
| `ipv6` saved, no address at the app's start | IPv4 chosen when Access shows, saved |

Not run: a viewer from the internet over IPv6 (neither PC has a global address), and the app on
Windows.

## Password (T058, CachyOS and headless Edge, 2026-12-15, by the agent)

The app (release) with the simulated capture device; the page in headless Edge on Windows through
an SSH tunnel (that PC's firewall is closed), looked at in screenshots: dark, light, phone.

| Case | Result |
|---|---|
| Typed in Access, then **Go live** at once | saved whole, asked by that live; not in the log |
| The page opened | the password screen with the field focused; no key, event or media request |
| Empty field, **Watch** | nothing asked |
| Wrong, 4 times | cleared and shaken each time |
| Right, during the 1 s wait | **Watch** off with the text kept, then on; no media request until then |
| Right | plays in about 0.3 s (20 of 20, fresh browsers 8 s apart) |
| Changed in the panel during the live | the live keeps the old one (`200`), refuses the new (`401`) |
| Accepted once, then F5, or the live back with the same password | plays by itself |
| The live back with another password | refused once, forgotten, the password screen; the new one typed is kept |
| The live back without a password, then with the same one again | plays by itself both times |
| The live stopped with the page on the password screen, **Watch** | "Live ended"; the next live brings the password screen back by itself |

- **Seen once, not explained**: in the very first run the page stayed on the spinner for at least
  4.5 s after the right password, with media flowing (4.2 Mbps). Not seen again in 6 repeats of
  the same script on fresh lives nor in the runs above.
- **Found, not from this task**: an address is refused past 12 connections (R6), and a closed
  page's event stream may count until its next 15 s keep-alive. Pages opened and closed 7 times in
  a row (about 4 s each) got `429` on a script and stayed on the spinner.

The maintainer (2026-12-15, Windows): works, the remembered password included. Not run: the Wireshark
capture (T062), a password changed by an Apply (US4).

## Viewer limit (T059, CachyOS and headless Edge, 2026-12-15, by the agent)

Set up as the password's run; each page in a browser context of its own, opened 8 s apart.

| Case | Result |
|---|---|
| The select in Access | Unlimited, 1, 2, 3, 5, 10; each pick saved at once |
| Limit 1, a second page | "Live full" in 0.07 s, no media; asks again every 5 s |
| Raised to 2 during the live | the waiting page plays by itself in 3.0 s; a third gets "Live full" |
| Lowered to 1 with two watching | both go on; the third still waits |
| Unlimited again | the third plays in 1.9 s |
| Limit 1, the viewer leaves | a waiting page takes the place (3.2 s) |
| `?hls` at the limit, then a place | "Live full", then plays (2.1 s) |

**Found, not from this task**: with no other page open for 20 s, a second page opened right after the
first (about 0.3 s) got `429` on its scripts and stayed on the spinner; so did most pages opened
and closed every 2 s. Fixed by T090, below.

## Viewers behind one router (T090, Windows and headless Edge, 2026-12-15, by the agent)

The real server on 127.0.0.1 fed the recorded stream, a fresh one for each case; each page in a
browser context of its own, all from one address. A page makes 26 requests.

| Case | Before (12 connections, 30 requests) | After (64, burst of 400) |
|---|---|---|
| 2 pages at once | 1 plays, 1 on the spinner; 11 requests refused | both play, 0.45 s |
| 2 pages 0.3 s apart | 1 plays, 1 on the spinner; 5 requests refused | both play |
| 4 pages | 2 connections refused (opened 2 s apart) | all play (opened at once), 0.65 s |
| 10 pages at once | not run | all play, 0.84 s; 45 connections at most |
| 10 reloads, 0.3 s apart | on the spinner; 61 requests refused | plays, 0.3 s; 16 connections at most |

## One tab per browser (T091, Windows and headless Edge, 2026-12-15, by the agent)

The real server on 127.0.0.1 fed the recorded stream; the tab acted on is in front.

| Case | Result |
|---|---|
| A second tab of the same browser | plays in 0.1 to 0.3 s; the first shows "Open in another tab" at once |
| **Watch here** | plays in 0.25 s; the other tab gives way |
| The viewer count in 10 hand-overs, without a limit and with a limit of 1 | never moves, so no viewer sound |
| Another browser (a context of its own) | untouched |
| A reload of the stopped tab | takes the live over |
| The live stopped, **Watch here** | "Live ended" |
| A new live with both tabs open | one plays, the other stays stopped |
| Two tabs opened at the same instant, 24 times | one holds the live each time, and plays |
| Viewer limit 1 | the hand-over takes 0.03 to 0.25 s; another browser gets "Live full" |
| A browser holding the key of an earlier live | plays |
| Volume where a set value is undone 5 ms later (an iPhone, imitated) | the button only mutes, no slider; on the PC the slider still sets it |
| Password kept by the browser | the new tab and **Watch here** are not asked |
| Password not kept | the first tab plays on until the right password is typed in the new one |

- The maintainer and a friend (2026-12-15, the app on Windows): the hand-over works both ways. They
  found the viewer sounds at each hand-over (each tab had a key of its own) and, on the iPhone, a
  volume slider that stays at 100%. Both fixed after that and checked as above; the maintainer then
  accepted the build, with no slider on the friend's iPhone.
- **Seen once, not explained**: in one run the tab that held the live still showed the spinner about
  half a second after coming to the front. Not seen again in 34 hand-overs watched for it.

## Port held by another program (T060, CachyOS, 2026-12-15, by the agent)

The app (release) with the simulated capture device and no UPnP router; `hold_port` on 8787. Looked
at in screenshots (pt-BR).

| Case | Result |
|---|---|
| Access shown | STUN's address, red **Port closed**, "Port 8787 unavailable." with **Settings**, Copy off |
| **Go live** | refused at once: the notice "Port 8787 unavailable." with **Settings**; the panel stays open, the source is released |
| The notice's **Settings** | Streaming with the Port row lit |
| The port changed to 8790 there, `hold_port` still running | Access without the red tag; the live starts and answers 200 on 8790 |
| Back on 8787, `hold_port` killed with **Port closed** on screen, **Go live** | the live starts and answers 200; the tag and the card go |

On Windows: the bind's refusal by a real holder is covered by the tests; the app itself was not run
there (T062).

## Server probe (T061, SC-008, CachyOS and Windows, 2026-12-15, by the agent)

On CachyOS: the app (release, `--stats`) with the simulated capture device at 1080p60, a live of it and one
viewer (curl, from 127.0.0.1); `probe` on the same PC, so from another address (the PC's own LAN
address three times, then `::1`).

| Asked | Answer |
|---|---|
| 7 other methods on the page, the status and the stream; `GET /api/key`, `HEAD /live.mp4` | 405 |
| `OPTIONS *`, `CONNECT`, 24 unknown and traversal paths (plain, encoded, backslashes, drive and UNC paths) | 404 |
| The stream, the events and the HLS files without a key or with a made-up one | 403 |
| 7 malformed requests (a TLS hello among them) | 400 |
| A 1 GB body announced; a 1 MB head | 413; 431 at once |
| A head left unfinished; one sent a byte at a time | 408 after 5.0 s, both |
| 200 connections at once | 136 × 429 at once, 64 × 408 after 5 s |

- `/api/status` is the same before and after; `capturax.toml` unchanged; the app's open files the same.
- `strace -e trace=file` on the app during a whole probe: only `/proc/net/route` and
  `/proc/net/if_inet6`, the app's own address check every 30 s, also there without the probe.

| `--stats` | Before (60 s) | During 4 probes (67 s) | After (30 s) |
|---|---|---|---|
| `[loop]` ready_ms, median / p95 | 1.1 / 1.5 | 1.1 / 1.5 | 1.1 / 1.5 |
| `[loop]` lat_ms, median / p95 | 2.6 / 3.6 | 2.5 / 3.6 | 2.5 / 3.6 |
| Frames replaced before shown | 3, in the first second (right after the agent's screenshot) | 0 of 4020 | 0 of 1801 |
| `[live]` | 300 pushed, tapdrop, queue and skips 0 | the same | the same |

On Windows: the app (release, `--stats`), a live of the ezcap (PS5, 1080p60, 35 Mbps), a local
viewer (curl, from 127.0.0.1) and one more that joined by itself through the router; `probe` four
times (the PC's LAN address, then `::1`) and once more under Process Monitor. The same answers as on
CachyOS, all five times.

| `--stats` | Before (59 s) | During 4 probes (68 s) | After (30 s) |
|---|---|---|---|
| `[loop]` ready_ms, median / p95 | 4.0 / 7.4 | 4.0 / 7.4 | 4.0 / 7.4 |
| `[loop]` lat_ms, median / p95 | 5.1 / 8.5 | 5.2 / 8.5 | 5.1 / 8.5 |
| Frames received / presented | 3546 / 3545 | 4083 / 4083 | 1802 / 1802 |
| `[live]` | about 300 pushed, tapdrop, queue and skips 0 | the same | the same |

- `capturax.toml` unchanged; the local viewer kept one connection all along.
- Process Monitor: no file the probe asked for was opened. During that probe the app listed the
  cameras twice (pages of their DLLs read, NVIDIA Broadcast's own log written, OBS's settings file
  looked for). NVIDIA Broadcast's log has none of it during the other four probes: not the probe's.
- **Found, not from this task**: the viewer through the router left and came back 1 s later three
  times, 50 and 60 s apart. Its page closed the connection itself while data was flowing (the
  server refused nothing), and its retry is 1 s. Likely the page's buffer filling up at 35 Mbps in
  a background tab, whose timers the browser slows down (edge.ts removes old media on a timer);
  not checked.

## Stopped in the background (T092, Windows and headless Edge, 2026-12-15, by the agent)

The real server on 127.0.0.1 fed the recorded stream (about 280 kb/s); another tab brought to the
front; what the server sends is read from its own counter.

| Case | `/live.mp4` | `?hls` |
|---|---|---|
| Muted, 23 s behind | still receives | still receives |
| Muted, 38 s behind | 0 kb/s | 0 kb/s |
| Viewer limit 1, another browser meanwhile | "Live full": the place is kept | the same |
| Back in front | the picture moves in about 0.2 s | plays |
| The count through all of it | never moves, so no viewer sound | the same |
| Closed while stopped | leaves the count in 0.4 s | 1.1 s |

On `/live.mp4` also: with the sound on it still receives 35 s later, and stops once muted there; an
Apply while stopped leaves it stopped and counted, and in front it plays the new run; Stop while
stopped gives "Live ended" at once, and a new live plays. Not run: Firefox, Safari, a phone,
picture-in-picture. The maintainer (2026-12-15, the app on Windows): works, accepted.

## The maintainer's network (T062, SC-006 and SC-007, Windows, 2026-12-15)

**By the agent.** The fake-router tests (crates/live/tests/upnp.rs, 12 tests): 10 of 10 runs.

SC-006: the real server fed the recorded stream, on 127.0.0.1, started again for each try; a fresh
headless Edge each time. Wireshark is not installed: a TCP relay between the two recorded every byte
both ways instead, and MP4 boxes were looked for in what the server sent.

| | `/live.mp4` | `?hls` |
|---|---|---|
| Tries that passed | 10 of 10 | 10 of 10 |
| Before the right password (2 s waiting, then 3 wrong ones) | no MP4 box, no media request | the same |
| Each wrong password | `401`; the page stays on the password screen | the same |
| After the right one | MP4 boxes; plays in 0.30 to 0.32 s | plays in 0.12 to 0.23 s |

In a first run one server was kept for all the tries: failures add up per address (R9), so from the
second try on the right password got `429` during the wait. As designed; no media byte either.

**With the maintainer**, the app (release) on Windows:

| Case | Result |
|---|---|
| Access shown; UPnP off; the Public address set | as expected (steps 1 to 3, reported together) |
| `hold_port` on 8787: Access, then **Go live** | **Port closed**; refused with "Port 8787 unavailable."; **Settings** opens the Port row |
| The phone on mobile data, through the STUN address and the port forwarded by hand | reaches the live and passes the password; stutters even at 480p30, 1.5 Mbps |
| The same phone on Wi-Fi, the local address, 1080p at 144 fps, 8 Mbps | smooth |
| Viewer limit 1, the phone watching, then leaving | the PC's browser says "Live full", then plays by itself |

The stutter is put down to the mobile connection: it measured 1.6 to 7.0 Mbps, varying a lot, and the
live with its sound needs about 1.6. A local page on the same 480p live played 1 min with one media
request and no pause (headless Edge; 156 of 1853 frames counted as dropped, not explained).

A page in front at 35 Mbps (T061's finding): a live of the screen with a game at 1080p and 144 fps,
headless Edge on the same PC, 305 s. One media request, no second without movement, 35 to 39 Mbps,
about 10 s kept in the buffer all along, 69 of 43726 frames dropped (0.2%). The reconnection about
once a minute does not happen in a page in front; a viewer over the internet at that rate was not
run. Before it, with the limit still at 1 and the place taken, the page said "Live full" for 5 min
and asked again every 5 s.

## Changing the live with two viewers (T067, US4, SC-005, Windows, 2026-12-16)

**By the agent**, the app (release) on Windows; the viewers: Chrome on an Android phone on Wi-Fi and
headless Firefox 162 on the CachyOS PC. A test hook, not in the repository, gave the app its commands
(the same functions as the buttons). The pages were opened through a proxy on the same PC that added a
timing script to them, in place of `?debug`, which shows no such times; the times are from the app's
log to the page's event, on the PC's clock (`target/t067/`: run.mjs, proxy.mjs, apply.txt, run.txt).

| | Limit | Firefox | Phone | Passed |
|---|---|---|---|---|
| **Apply**: the first picture of the new run, no reload | 5 s | 0.20 to 0.38 s | 0.43 to 0.74 s | 10 of 10 |
| **Stop**: "Live ended" on the page | 3 s | up to 0.01 s | up to 0.06 s | 10 of 10 |

- The ten Applies: 720p at 5 Mbps; System off; the screen to the ezcap; System on at 8 Mbps; the ezcap
  to the screen; 30 fps; 720p at the native rate; back to the ezcap at 60 fps; 15 Mbps; the screen again.
- After each Stop, a new live: the pages came back by themselves 1.2 to 1.8 s after Go live.
- The Stops ran apart from the Applies, in a second start of the app: the script missed the first
  Stop in the log (its own error, fixed; the pages had ended at once).
- No warning or error in the app's log. First run of the page on Firefox.

**The maintainer**, the app without the hook, the phone on the normal link: all work.

| Scenario | Result |
|---|---|
| 1. The source changed | the dot on Source and **Apply**; the live keeps the old source |
| 2. **Apply** | the dot and the button go; the phone plays again by itself |
| 3. System's volume | heard on the phone within 1 s, no **Apply** |
| 4. Settings, Streaming | the port locked, with the lock and its tooltip |
| A password set during the live, **Apply** | the phone asks for it, then plays |

## The port locked during a live (T066, 2026-12-16)

By the agent on CachyOS, by real clicks and keys (simulated 1080p60 device, in Portuguese):

| Step | Seen |
|---|---|
| Settings, Streaming, during a live | the port grayed with the lock beside it; UPnP and Public address as usual |
| The pointer on the lock | the tooltip "Travado durante a transmissão" |
| A click on the port, 9000 and Enter | nothing typed, the saved port still 8787 |
| After **Stop**, the same | the lock gone, 9000 saved (then put back) |

## The panel's dots and Apply (T065, 2026-12-16)

By the agent on CachyOS, with real clicks in the app in Portuguese (simulated device, NVENC) and one
page in headless Edge through an SSH tunnel, never reloaded (`target/t065/run.mjs`):

| Step | Seen |
|---|---|
| System off; on again | a dot on Audio and **Apply**; both gone |
| System's volume alone | no dot |
| System off and 3 Mbps | dots on Audio and Quality |
| The panel closed and opened | the dots and **Apply** still there; the tooltip shows |
| **Apply** | the dots and the button gone at the click; the page's pause 0.13 s, the footer's time kept |
| A password typed, **Apply** | a dot on Access, then gone; the page asks for the password |
| The password taken out, then **Stop** | the dot gone; the saved password is empty |

Found by the maintainer on Windows: after a lower FPS was applied to a 144 Hz screen, a higher one gave
no **Apply**. The session, opened at the chosen rate, told that rate back and it was kept as the screen's
own. Fixed in `screen_source.rs` (`own_fps`, with a unit test); the maintainer checked it on Windows.

The look in both themes, full and compact, was checked with `slint-viewer --screenshot`. Not checked in
the app: a dot on Source (the same code; its rules are unit tests), the window at 640 × 360 (T077).

## Apply in the streamer (T064, 2026-12-16)

By the agent on CachyOS: simulated devices (1080p60, the preview's, and 720p30), the screen through
the portal, NVENC; one or two pages in headless Edge on the Windows PC through an SSH tunnel. The
panel has no Apply yet (T065): a test hook, not in the repository, changed the saved settings and
called `apply_live` (`target/t064/`). The pause is the longest time without a new frame in the page;
no page was reloaded.

| Apply | Pause in the page |
|---|---|
| Nothing pending, or changed and changed back | none, no restart |
| 720p and 3 Mbps; then 30 fps | 0.12 s; 0.36 s |
| Native again and System off; System on | 0.39 s; 0.17 s |
| The preview's device → the second device | 0.13 to 0.18 s |
| The second device at 480p, viewed in the preview | 0.68 to 0.69 s, the view kept |
| A device → the portal's screen | 0.56 to 0.61 s, the view follows |
| The portal's screen at 720p; another pick | 0.26 to 0.33 s; 0.42 s |
| The portal → the preview's device | 0.20 to 0.21 s |
| A password set | the page asks for it |
| The chosen device not listed | refused, the live goes on |
| A stale portal token | the picker shows; Stop, or closing it, ends the live |
| The device stops giving frames without an error | the live ends 5 s after the Apply |

- After a password is removed by an Apply, a page already on the password screen stays there.
- A screen or window that does not change gives no new frame, and the new pipeline would wait for one:
  it now begins with the last one. Found by reading the code; the screen on CachyOS gave about one
  frame a second, so it did not show there. The minimized window below checks it.

By the agent on Windows, with the maintainer's go (`target/t064/w.mjs`; the ezcap is the preview's
device; one page in headless Edge on the same PC, no reload):

| Apply | Pause in the page |
|---|---|
| A window that does not change: System off; then 480p, viewed in the preview | 0.10 s; 0.25 s, the view kept |
| The same window minimized, another bitrate | 0.15 s; its last picture with "Window minimized" |
| The minimized window → the ezcap | 0.09 s, the message gone |
| The ezcap → a 1080p screen at 144 Hz | 0.24 s |
| The screen at 720p30; native again | 0.34 s; 0.26 s |
| The C920 at 480p; then its largest mode | 1.4 s; 2.7 s, opened again in the new mode |

The C920 ran at 640×480 at 5 fps, then at 2304×1536 at 2 fps: FR-010 takes a device's largest mode, and
its rate, as the choice when none is made. The page reads `connecting` between such sparse frames.

## The Live key (US5, T068, 2026-12-16)

By the agent on CachyOS (KDE Wayland, the keys through the portal; a simulated 1080p60 device;
`target/t068/`). On Windows the maintainer checked the key with the window open and in the tray, the
dock tooltip and the last row: all work.

| Case | Result |
|---|---|
| First start after the change | KDE asks for the two new keys, "Ao vivo" on Ctrl+Shift+F9 and "Captura da transmissão" with none |
| The key, then again | live in 0.3 s, no panel opened; stopped, the port free |
| The key twice, 0.1 s apart | the start cancelled, no notice |
| The window minimized; closed to the tray | live and stopped; the window stays minimized, or closed |
| The port held by another program | "Port 8787 unavailable." with Settings, no panel opened |
| A port being typed in the settings when the key is pressed | the typed text dropped, the field locked, 8787 kept |
| A screen through the portal, nothing picked, from the tray | the window shows with the Stream panel on Screen or window, no live |
| The pointer over Go live or Stop when the key, or Esc, takes the button away | its tooltip hides (it stayed on screen before the fix) |

## The dock's Live popover (US5, T069, 2026-12-16)

By the agent on CachyOS (KDE Wayland; a simulated 1080p60 device as the preview; the clipboard read from
KDE's; `target/t069/`).

| Case | Result |
|---|---|
| From the Record button to the Live one | the first popover closes as the second opens |
| Copy link, the address not known yet | the lookup is made, the link copied, "Link copied" |
| The same, the pointer gone before the answer | copied |
| Opening the popover, UPnP on | asks the router nothing; Copy link does |
| The lookup blocked | "Copy link" while it waits, nothing copied; then disabled, "UPnP unavailable." |
| The port held by another program | after the check disabled, "Port 8787 unavailable."; freed, the next opening enables it |
| A router with a shared address (fake) | after the check disabled, "CGNAT detected: IPv4 unavailable." |
| Local network chosen | copied at once, no lookup |
| Go live, Copy link and Stop on the preview's device | work; no View in preview |
| Go live with the port held | the notice, no panel opened |
| A screen through the portal | live; View in preview and Back to preview work |
| The portal with nothing picked | the Stream panel on Screen or window, no live |
| A right press; a click on the button | the popover at once; the panel |

Not run: touch (the same component as the Record button's).

## The tray (US5, T070, 2026-12-16)

By the agent on CachyOS (KDE Wayland; a simulated 1080p60 device; the menu read and picked over D-Bus,
once with the mouse; `target/t070/`).

| Case | Result |
|---|---|
| Nothing runs | Open, Record, Live, Quit; the plain icon |
| Closed to the tray, Live | the window shows with the Stream panel, no live |
| The window minimized, Live with the mouse | the window comes back, active, no live |
| A live; a recording too | Stop live, the live's dot; Stop recording as well, both dots |
| Stop recording, the live on | the live goes on, its dot alone |
| Stop live, a recording on | the recording goes on, the red dot alone; the port free |
| Keep in tray off and on again during a live | the icon comes back with the live's dot and Stop live |

Live picked while a live starts is checked by the unit tests only: on CachyOS the start was too fast.

The same day, after the maintainer chose the blue dot and the overlapping layout (T070, T071), run again on
CachyOS: a live, a recording too, then the recording alone each show their icon and menu items. The taskbar
button changes on Windows only.
On Windows the maintainer checked the tray and the taskbar button: all work.

## The live screenshot (US5, T072, 2026-12-16)

By the agent on CachyOS (KDE Wayland, the keys through the portal; a simulated 1080p60 device, the live at
720p with NVENC; the key set to Ctrl+Shift+F7 in KDE for the test, then removed; `target/t072/`).

| Case | Result |
|---|---|
| No live; after the live stopped | "Not live", no file |
| A live | a 1280×720 PNG of the live's picture, saved and copied (the app's log), the notice |
| The window minimized | the same, the notice from the system |
| Five presses in 0.3 s | five PNGs, numbered |
| Its key, then the preview's | two PNGs: 1280×720 and 1920×1080 |
| One key on both, set in KDE | **only the preview's**: KDE reports one action per key |
| The colors | **shifted from the preview's**: the device declares BT.601 at 1080p, the live assumes BT.709 |

KDE refuses notifications in quick succession, so the second to fifth had none.
Not run: the key during an Apply; the clipboard read back (no tool there).
On Windows the maintainer checked the key shared with the preview's, without a live, during one and from the
tray: all work.

## The device's color matrix (recording FR-027, 2026-12-16)

By the agent on CachyOS: the simulated 1080p60 YUY2 device, which declares BT.601, the live with NVENC; the
pixels of the live screenshot and of a frame of the recording beside the preview's screenshot.

| Picture | Green | Yellow | Cyan |
|---|---|---|---|
| The preview | 0, 255, 1 | 255, 255, 0 | 1, 255, 255 |
| The live at 720p, before | 0, 211, 0 | 255, 236, 0 | 0, 227, 255 |
| The live at 1080p and 720p, after | 0, 250, 0 | 250, 252, 0 | 0, 251, 251 |
| The live at 480p, after | 0, 250, 0 | 251, 251, 0 | 0, 252, 253 |
| The recording (tagged BT.709), after | 0, 253, 0 | 252, 254, 0 | 0, 254, 252 |

The live dropped no frame at its tap with the conversion (1080p60, about 1.5 ms per frame).
Accepted by the maintainer, the added delay included.

## One key per action on KDE (T072's finding, 2026-12-16)

By the agent on CachyOS; the PC's keys and settings put back after it.

| Case | Result |
|---|---|
| A settings file with Ctrl+Shift+F8 on the preview's and the live's screenshots, the live's new to KDE | KDE's question shows the live's with no key |
| Ctrl+Shift+F8 chosen there for the live's | "Conflict": the key belongs to CapturaX's screenshot, reassign? |
| Reassigned | the preview's has no key, the key runs the live's alone |

Not run: the same after a language change (the unit tests cover what is proposed).

## User Story 5 (T073, 2026-12-16)

By the agent on CachyOS (KDE Wayland; a simulated 1080p60 device, also the preview's; 3755cb8; `target/t073/`).

| Scenario | Result |
|---|---|
| 1. The window closed to the tray, the Live key, then again | live in 0.3 s, then stopped and the port free; the window stays closed |
| 2. The popover | Copy link and Go live when idle; Copy link and Stop during the live (the source is the preview's device) |
| 3. A recording and a live | both dots on the tray icon, Stop recording and Stop live in its menu; each stops alone |
| 4. The shared screenshot key | not under Wayland (FR-031) |

Not clicked in this run: the popover's buttons and View in preview (checked in T069).

On Windows the maintainer checked scenarios 1 to 4 (the release build of 3755cb8): all work.

## Edge cases (T074, 2026-12-16, by the agent)

The PC's sleep, on CachyOS with the simulated capture device, the app in release, woken by
`rtcwake`:

| Case | Result |
|---|---|
| Suspend to RAM (`mem`, deep) for 20 s during a live | at the wake "Live ended · The PC went to sleep" ("Transmissão encerrada · O PC entrou em suspensão"), the port free; the Live key then starts a new live in 0.3 s |
| Suspend to idle (`freeze`) for 20 s | the same |
| The clock moved 30 s forward and back during a live | the live goes on |

The others:

| Case | Where it was checked |
|---|---|
| The router's address changes during a live | "IPv4 states" (T056); a unit test since T074 |
| Apply with nothing different, or changed and changed back | "Apply in the streamer" (T064) |
| Go live with a chosen window that closed: **Choose source** | unit tests; in the app on Windows: T077 |
| The PC's sleep on Windows | "After a wake" (T093, T077) |

## The long run on Windows (T076: SC-002, SC-003, SC-010, 2026-12-16)

The app (release), one live of the ezcap at 1920x1080@60, `nvh264enc`, automatic bitrate (6 000 kbps), the card's
input alone in the mix, 18:31:21 to 19:01:22. Source: the CachyOS PC's HDMI, mpv playing GTA V
footage with a patch that flashes and a beep each second (`target/t076/`: make.sh, run-b.ps1).
Viewers: Chrome, Edge (the same PC) and Firefox 162 (the CachyOS PC), all headless, measured
inside the page (viewer.mjs, pages.mjs). A recording of the ezcap ran in the first 10 minutes.

**SC-002: pass.**

| Viewer, 1800 s | Frames shown, of 60 a second | Longest gap | Seconds without movement |
|---|---|---|---|
| Chrome | 107998 (100.00%) | 35 ms | 0 |
| Edge | 107998 (100.00%) | 35 ms | 0 |
| Firefox | 108003 (100.00%) | 76 ms | 0 |

The live's lines: `tapdrop=0`, `queue=0`, `skips=0`, 2 repeated frames. The preview: every received frame
presented, `ready_ms` 0.80 median.

**SC-010: pass.** The device was opened once (one "opening ezcap" line in the log). The recording, HEVC
8 500 kbps: 36222 frames in 603.7 s, 3 repeated, `tapdrop=0`.

**SC-003: accepted by the maintainer (2026-12-16): inside the limit, by little; the page after 30 min is an estimate.** Beep minus flash (negative: the sound first; limit ±45 ms):

| Where | Start | After 30 min |
|---|---|---|
| The stream as the PC sends it (45 s saved with curl) | −15 ms | −38 ms |
| Chrome's page | about −20 to −30 ms | about −53 to −67 ms |
| Edge's page | about −17 to −25 ms | about −47 to −56 ms |

- The pages' figures above are not good enough to decide: the method's own delay, taken off, read 67 and
  59 ms before the run and 53 and 49 ms after it, and each browser moved its picture by about 20 ms once on its own.
- The stream's change is in the picture, in steps of a frame; the sound kept its rhythm. At 18:33:29
  and 18:50:57 the live repeated a frame. This fits a source slightly slower than the live's
  60 a second: the stamp trails by up to one frame (16.7 ms), then catches up; between the steps the
  saved pieces do drift back (1.0 and 2.4 ms a minute). The step at 18:42:12 has no repeated frame in the live:
  it came before it (the player or the card).
- The card's sound itself lands about −19 ms on this path (recording spec, SC-003).

The page filmed instead (19:40, a new live, 4 min in; Chrome fullscreen on the Samsung; the phone at 30 fps
with sound, 21 flashes a clip; `film.py`). The same screen and speakers playing a file in step (0.2 ms) give
what the phone, the speakers and Chrome add:

| Filmed | Beep − flash, mean | Less the file's |
|---|---|---|
| The file, two clips | +137.3 and +145.7 ms | — |
| The live's page | +102.4 ms | **−35 to −43 ms** |

- The stream sent at that moment, saved with curl: −33 ms. So the page adds −2 to −10 ms, within the method's error.
- After 30 min the page was not filmed: the −38 ms of the stream then puts it at about −40 to −48 ms.
- The start changes with each live: −15 ms in the long run, −35 ms in this one.

## The long run on CachyOS (T076: T043's open check, SC-002, SC-003, SC-010, 2026-12-21, by the agent)

The ezcap moved into the CachyOS PC; release build at 05cfa31. Its source is the PC's own HDMI output (the card's
passthrough feeds the monitor), so no PS5. Scripts in `target/t076l/` (run-a.sh, run-b.sh, run-f.sh, relay.mjs).

**T043's open check: pass.** The first opening of the panel had the ezcap as Source and its paired input
("ezcap Live GAMER ULTRA Estéreo analógico") in the Audio list beside System. The Live key started the live in
0.25 s (first key chunk served), 1920x1080@60, `nvh264enc`, 6 000 kbps, both sources in the mix (ratios 1.000000
and 1.000016); no UPnP router. One viewer, headless Firefox on the PC itself: playing, 1920x1080, 60 frames a
second; Stop ended the server.

**Block B**: one live of the ezcap, `nvh264enc`, automatic bitrate (6 000 kbps), the card's input alone in the mix,
15:45:17 to 16:15:15 UTC. Source: mpv playing `sync-game.mkv` (GTA V footage, a patch that flashes and a beep each
second) fullscreen on the HDMI output, its sound on HDMI into the card. Viewers: Chrome, Edge and Firefox 162, all
headless on the Windows PC (local network, ufw opened for 8787 from the LAN during the run), measured inside the
page (`target/t076/viewer.mjs`, `pages.mjs`). A recording of the ezcap ran in the first 10 minutes.

**SC-010: pass.** The device was opened once (one "opening ezcap" line in the log). The recording, H.264
12 000 kbps: 601.7 s, `repeated=0`, `tapdrop=0`, copied into a plain MP4 in 1.6 s.

**SC-002: Chrome and Edge pass; Firefox 98.49 %.**

| Viewer, 1797 s | Frames shown, of 60 a second | Longest gap | Seconds without movement |
|---|---|---|---|
| Chrome | 107827 (100.0%) | 49 ms | 0 |
| Edge | 107818 (100.0%) | 35 ms | 0 |
| Firefox | 106194 (98.49%) | 203 ms | 0 |

- The live's lines: `tapdrop=0`, `skips=0`, 4 repeated frames: the PC sent everything.
- Firefox decoded every frame and dropped more and more of them as the run went on: none a minute at first, 10 to
  30 a minute from minute 10, about 200 a minute in the last ten. On Windows (Firefox on the CachyOS PC) it showed
  100 %. Firefox alone for 30 min: below.

**SC-003: fails on CachyOS** (the second live below leaves the limit). Beep minus flash (negative: the sound
first; limit ±45 ms):

| Where | Start | After 29 min |
|---|---|---|
| The stream as the PC sends it (45 s saved with curl) | +25.9 ms | −21.4 ms |
| Chrome's page, less the stream (the method's delay) | +46 ms | +47 ms |
| Edge's page, less the stream | +44 ms | +43 ms |

- The pages follow the stream at a constant distance, so the stream's figures are the page's.
- **The sound drifts −1.6 ms a minute** (Windows: −0.8), with steps back of about one frame (Chrome at minute 6;
  Edge at minutes 2 and 18). A live of an hour would leave the limit.
- **The recording drifts the other way**: the same source at the same time, the Mix track at −66.0 ms in its
  first 45 s and −52.0 ms in its last (+1.4 ms a minute). The two outputs of one capture disagree, so the source
  (mpv) is not the cause.

**Firefox alone** (`run-f.sh`: the same source and live, no recording, headless Firefox 162 on the Windows PC
the only viewer, 16:18:20 to 16:48:17 UTC): 107744 frames shown of 107760 (**99.99 %**), longest gap 121 ms,
none dropped in the first 24 minutes, 1 to 7 a minute after. **SC-002 passes on CachyOS**: block B's Firefox
dropped frames because the Windows PC ran three headless browsers at once, not because of the live (the live's
lines here too: `tapdrop=0`, `skips=0`, 5 repeated).

The stream as sent in this second live: **−31.2 ms at the start, −77.0 ms after 29 min**: outside ±45 ms. The
same drift (−1.6 ms a minute) from another starting point (each live starts elsewhere: +25.9 and −31.2 ms here,
−15 and −35 ms on Windows). So on CachyOS the live's sound and picture drift apart by about 1.6 ms a minute, and
where they start varies by some 60 ms. To find the cause before the merge: how OBS and GStreamer keep a long
capture's sound and picture in step, and why the recording drifts the other way.

**The cause is the card (T094, 2026-12-21, research R22).** The card holds its sound a little before sending
it, and that hold shrinks by about 2 ms a minute, while its picture's delay stays the same. The sound is never
ahead of the game: it is less and less late. ("Sound first" above means only that it got through the card
faster than the picture; the absolute figures mix fixed delays, only the change is reliable.)

| Measured | Picture | Sound |
|---|---|---|
| The two lives' saved streams, 29 min (phase within the second) | −8 ms | −55 and −54 ms |
| The card's sound as it arrives, the app closed (`t094_probe`), 5 min | — | −2.07 ms a minute |
| GStreamer alone, without CapturaX (`g1.mkv`), 5 min | −0.04 ms a minute | −2.37 ms a minute |

- CapturaX's times follow the card's sound to within 0.01 ms; the card sends 48 002 samples a second where
  its HDMI sound has 48 000, which empties its hold.
- The card restoring its hold was never seen while watching; closing the app and mpv for 2 min did not do
  it. It happened at some point in the 40 idle minutes before the GStreamer run (+61.8 ms there).
- The second live began where the first ended, less the 4 minutes between them: one drift, not a new start.
- The recording did not drift the other way: its +14 ms fits within the picture's ±10 ms steps.
- Nothing changes in CapturaX (the rule for faults outside it). **SC-003 on CachyOS: judged on what CapturaX
  adds, which is nothing measurable.** The Windows drift (−0.8 ms a minute, the follower at +26 ppm) is the
  same card.

## Browsers and the page's look (T077, SC-009, 2026-12-16 by the agent, 2026-12-21)

The live: the app on CachyOS (simulated 1080p60 device, a tone in System, NVENC). Headless browsers with
no autoplay flag, through an SSH tunnel from Windows, on simulated mouse clicks (`target/t077/page.mjs`):

| Browser | Plays, muted | Sound after the speaker's click | Frames in 5 s |
|---|---|---|---|
| Chrome 159, Windows | yes | yes | 60 fps |
| Edge 159, Windows | yes | yes | 60 fps |
| Firefox 162, Windows | yes | yes | 60 fps |
| Firefox 162, CachyOS | yes | yes | 60 fps |
| Chrome 159, CachyOS (2026-12-21) | yes | yes | 60 fps |
| Edge 159, CachyOS (2026-12-21) | yes | yes | 60 to 61 fps |
| Chrome, Android phone (2026-12-21) | yes | yes, heard | the 5G could not keep up with 6 Mbps |
| Safari, iOS 27.2 under iDroid (2026-12-21) | yes | yes, heard | about 28 fps (iDroid's own limit) |

"Sound" is the level of the page's own audio track with the element unmuted, not heard by anyone.

**Chrome and Edge on CachyOS (2026-12-21, by the agent)**: installed from the AUR (`google-chrome`,
`microsoft-edge-stable-bin`), the app built at 05cfa31, `target/t077/cr.sh`. Both play in 0.3 to 0.5 s, give sound
after the speaker's click and mute again, in both themes and languages; nothing is cut at any of the four sizes; the
viewer's own theme and **Reset** work. Edge dropped 7 frames in one 5 s window and 15 while starting another, Chrome 0
to 1: a headless browser decoding in software beside the app's encoder. Run over SSH, both browsers waited for the KDE
wallet (a "Serviço de Carteiras do KDE" window opened on the PC, asking to create one) and loaded no page from any
server; `--password-store=basic` did not help, starting them without `DBUS_SESSION_BUS_ADDRESS` did. Outside
CapturaX: a viewer at the desk answers the wallet once.

**Found and fixed** (viewer/style.css, FR-027): in the page's settings **Video shadow** was cut and the
rows scrolled sideways from 640 to 766 px wide in Portuguese (698 in English) and under 388 px (344 in
English), phones 360 px wide included. The panel is now compact where the app's is (under 800 × 520), and a
long segment breaks into two lines. Every width from 320 to 900 px fits, at 360 and 720 px high, in both
languages (headless Edge, `fit.mjs`).

The look, with the fix, from screenshots at 1280 × 720, 640 × 360, 360 × 740 and 780 × 390: the dock,
the popovers, the settings and the theme menu in Chrome, Edge and Firefox on Windows, each theme and language
seen; the password, "Open in another tab" and "Live ended" screens in Edge, at 640 × 360 and 360 × 740.
The viewer's own theme and **Reset** work. Firefox on CachyOS ran before the fix.

**Chrome on the maintainer's Android phone (2026-12-21, by the maintainer)**, during the T076 repeat on the Balanced
plan (latency.md), on mobile data through the public address: the page plays, the sound is heard after the speaker,
volume and mute, fullscreen upright and sideways, the settings in both themes and languages with nothing cut, the
password screen and the password, and "Live ended" at Stop all work. The 5G (1.6 to 7 Mbps, T062) could not keep
up with the live's 6 Mbps at 1080p60: the server skipped 21 times, all the phone's; not a fault of the page.

**Safari on iOS 27.2 under iDroid (2026-12-21, by the maintainer)**: no iPhone was at hand, so the unmodified iOS ran
inside [iDroid](https://github.com/tiann/iDroid) on a Xiaomi 12 Pro (Snapdragon 8 Gen 1), on Wi-Fi, during T052
(latency.md "SC-004"). The page plays through `ManagedMediaSource` and, with `?hls`, Safari's own HLS; the password
screen and the password, the sound after the speaker, both themes, fullscreen upright and sideways, and "Live ended" at
Stop all work. iDroid decodes about 28 of the 60 frames a second and stalls often: smoothness and delay there are
iDroid's, not an iPhone's. The real iPhone played the app's live in T043 part 1 (sound, fullscreen) and the spike
measured its delay. Two findings, both of the iPhone's Safari:

- **Fullscreen is iOS's own player.** Safari on the iPhone has no element fullscreen (the iPad has it), so the page
  falls back to `webkitEnterFullscreen` on the video (viewer/src/controls.ts): the video alone, without the ambient
  light or the page's screens. When the live ends there, the last frame stays frozen until the viewer leaves
  fullscreen, and only then shows "Live ended". Fixed by T095: the page leaves the video's fullscreen whenever it
  hides the video; checked by the maintainer in iDroid (Stop in fullscreen: out of it, "Live ended" shown).
- **Bars in the theme's color above and below the page.** The status bar's strip and Safari's toolbar strip are
  painted in the theme's background (light gray in the light theme, dark in the dark one), and the ambient light does
  not reach them, cutting the page's immersion (`clips/t052/idroid-wifi-hls-*.jpg`). The page's viewport has no
  `viewport-fit=cover`. Moved to the UI review (docs/roadmap.md #17, maintainer, 2026-12-21).

## US2 on CachyOS through the portal (T052, 2026-12-21)

The app in the CachyOS clone with `CAPTURAX_LIVE_DEBUG=1`, a Chrome window showing the clock page, two test tones
playing into a null sink (`~/capx/t049.sh` `tones_start`). The maintainer opened **Source**, which shows **Devices**
and **Screen or window** (scenario 1), picked the window in KDE's picker, left System on and went live. Then the agent,
with one headless Chrome viewer on the PC (`target/t052/us2.mjs`, the page's state every 0.5 s and a screenshot every
5 s) and KWin scripts: minimized the window at 16:13:59, restored it at 16:14:12, closed it at 16:14:24.

- **Sound (scenario 3)**: the page's audio track carried System's tones (level 0.37) the whole live. The exclusion of an
  app is T049's (CachyOS, 2026-12-14); the microphone was not in this run (T051 on Windows).
- **Closed (scenario 2)**: the portal ends the cast ("screencast: the system stopped the sharing"); the app ended the
  live with **Sharing stopped** in 4 ms and the page showed "Live ended" at 16:14:24.769, 0.4 s after the close.
- **Minimized (scenario 2): not as written.** The page never showed "Window minimized": KWin goes on casting a
  minimized window's content, and the clock kept running in the live for the 12 s it was minimized
  (`clips/t052/cachy/us2/020.png`, 16:14:06). The portal tells the app nothing of a window's state, so on Linux the app
  cannot tell a minimized window (recording SC-007 is not applicable there for the same reason). The viewers see the
  window itself, which is more than FR-007 asks. Accepted by the maintainer: FR-007 and US2's scenario 2 now say
  so for Linux (spec Clarifications 2026-12-21).
- `[live]` lines: `src=portal`, 300 frames pushed each 5 s, `repeated=0`, `tapdrop=0`, `skips=0`.

## The app at 640 × 360 (T077, 2026-12-16, by the agent on CachyOS)

Real clicks and keys (simulated 1080p60 device), from screenshots in Portuguese dark and English light, the fixes
also in Portuguese light and English dark (`target/t077/`: all.sh, fix.sh, str.sh). Right as they were: the Stream panel's
four categories, idle and live, and the Hotkeys rows. Found:

| Found | State |
|---|---|
| The bubbles covered the Live and Record popovers and took their clicks (Go live did nothing) | fixed: the dock is over the bubbles while its popover is open (main.slint) |
| The settings' categories did not scroll: **Streaming** and **About** were out of the panel | fixed: they scroll by wheel, and the keyboard's focus brings its category into view (panel-shell.slint) |
| The LIVE bubble's eye was hard to see in the light theme | fixed: the color of the bubble's text (info-bubbles.slint) |
| During a live the fifth bubble of the right column covers the toolbar's audio select (preview extras, User Story 3's scenario 6) | fixed: the bubbles that do not fit stand in a second column beside the first (preview extras FR-017, maintainer; info-bubbles.slint) |

The second column, with the live and a recording running: five and six bubbles at the bottom right, six in each other
corner, all pinned with the controls hidden (top right), and a bubble dragged from each column to the other (the
order saved).

Not seen: the LIVE bubble's menu and the Stream panel's Screen or window tab at this size.

## Displays kept on (device preview FR-035, 2026-12-16, by the agent on CachyOS)

KDE set to turn the display off after 30 s; the display's state read from the kernel 20, 40 and 55 s after the last
input (`target/t077/dpms.sh`, `dpms2.sh`), Wayland, simulated 1080p60 device:

| Case | The display |
|---|---|
| No app; the window minimized; the preview hidden; the app killed (`kill -9`) | off by 40 s |
| The preview playing; the window restored | on |

X11 (the app through XWayland, `x11.sh`): KDE lists the app's request while it plays, and not while it is minimized or
after it is killed. Windows (the maintainer, the PS5 playing, the display timeout at 15 min): the displays stayed on; by the log the
request was held for 38 min without a break. The displays going off with the window minimized was not checked there.

## After a wake, and "In use" (T093; T077's Windows edge cases, 2026-12-21)

The maintainer on Windows, the app in release, the ezcap (inside the PC, listed as USB) and OBS Studio:

| Case | Result |
|---|---|
| The ezcap held by OBS, then chosen in CapturaX | "In use"; OBS closed, **Try again** plays it |
| A live, another window in focus, the PC asleep (S3) and woken | clicking CapturaX shows "Live ended · The PC went to sleep" in the app |
| The ezcap after that wake | each try failed with the same driver error; after about 35 s "Cannot open ezcap Live GAMER ULTRA" with **Try again**, never "In use" (log: `access Allowed`, no other program) |
| The same sleep with no live, the preview playing | the same: the ezcap did not come back, the app's states right |
| **Go live** with a chosen window that closed | "No source to stream", **Choose source** (2026-12-17) |

**The ezcap stuck after a wake is outside CapturaX.** Without the app, with GStreamer's `gst-launch-1.0` and each
sleep a real S3 (about 30 s), the card's controller restarted before each case:

| During the sleep | After the wake |
|---|---|
| A Media Foundation capture held open (`mfvideosrc`, the app's path) | failed at the sleep; then neither Media Foundation nor DirectShow opens it |
| A DirectShow capture held open (`dshowvideosrc`, OBS's path) | no error, its frames stopped at the sleep and never came back; then Media Foundation does not open it |
| Nothing open | Media Foundation and DirectShow fail; OBS's source shows nothing, deactivated and activated again included |

Only restarting the card's controller brings it back (as administrator, `pnputil /restart-device` on
`PCI\VEN_1B73&DEV_1100…`); the app then reopens it by itself. Right after that restart the first open may fail;
a few seconds later it works. A Microsoft note (KB2697577, Windows 7) says Media Foundation does not restart a
capture stream after a resume and DirectShow may: here neither matters, as the card fails even with nothing open.
The app does not work around it (the maintainer's rule for faults outside CapturaX).

The maintainer's first sleep with OBS seemed to bring the card back: Logitech G HUB's agent, stuck while closing,
held an away mode request (`powercfg /requests`), so the PC only turned the displays off. A sleep that only blanks
the displays is worth that check first.
