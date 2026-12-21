# Latency budget (SC-001; T043, T076)

## Windows (RTX 5070 Ti, Windows 11), 2026-12-14: preliminary SC-001 (T043 part 2)

Release build at af875a4, `capturax --stats`, the ezcap at 1920x1080@60 with the PS5 on GTA VI
(cutscenes and the pause menu; the maintainer away). The live: the ezcap at its preview mode
(1920x1080@60), H.264 `nvh264enc`, automatic bitrate (6 000 kbps, research R10), the card's paired
input in the mix. One viewer: Firefox on the CachyOS PC on the local network. No viewer over the
internet this time (no phone at hand); the iPhone on mobile data played in part 1.

Scripted by the agent (`target/t043/sc001b.ps1`): 5 minutes without a live, Go live, 5 minutes live,
Stop; windowed (maximized, client 1920x1032) then fullscreen (F11 from a restored window, client
1920x1080). The Live key is US5's (T068) and not built yet: the script clicks the dock's Live
button and the panel's Go live and Stop, and checks the `[live]` lines. Per-second `[loop]` lines,
the first 10 s of each stretch left out: `ready_ms` median of the medians, the p95 and max of the
per-second maxima.

| Run (UTC) | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| windowed, no live (05:08:52–05:13:42) | 290 | 0.50 | 1.40 | 2.1 | 0 | 60 | 1.7 |
| windowed, live (05:14:04–05:18:54) | 290 | 0.60 | 1.60 | 2.1 | 0 | 60 | 1.7 |
| fullscreen, no live (05:19:21–05:24:11) | 290 | 0.50 | 1.50 | 1.9 | 0 | 60 | 1.7 |
| fullscreen, live (05:24:33–05:29:23) | 290 | 0.70 | 1.60 | 2.6 | 0 | 59 | 1.8 |

Result: windowed +0.1 ms at the median and +0.2 ms at the p95; fullscreen +0.2 ms and +0.1 ms
(budget 0.5 and 1). Every received frame was presented in all four stretches (sums of `recv` and
`pres` equal; the five `pres=59` seconds of the fullscreen live are frames counted in the next
second); no replaced frames. Pass, preliminary: the full run with a phone over the internet and
glass to glass is T076.

The live's own lines over both stretches: `tapdrop=0`, `queue=0`, `skips=0`, 1 viewer; `repeated`
0 in 112 of 124 lines (at most 4, at the start); the audio ratio 1.000002 at 10 s, 1.000032 at
5 min. During the live the UI draws once a second (`ui=1`–`3`, `ui_ms` about 1.0: the bubble's
time), included in the numbers above.

An earlier run the same night (04:43–05:03, `target/t043/sc001.ps1`) pressed the Live key, which
does nothing yet, so it measured four stretches without a live: medians 0.5–0.6 ms, p95 1.1–1.5 ms,
no replaced frames; its "fullscreen" was F11 from the maximized window (client stays 1920x1032 and
the taskbar on top: known, preview audio handoff). It shows the spread between stretches without a
live (0.4 ms at the p95) is as large as the live's effect.

## CachyOS (RTX 3050, i3-10105, KDE Plasma Wayland, 1080p 120 Hz), 2026-12-14: preliminary SC-001 (T043)

Release build at 2ff3250 plus T084, `capturax --stats`, a **simulated capture device** (spec
Clarifications 2026-12-14): v4l2loopback fed by ffmpeg's `testsrc2` at 1920x1080@60 YUY2 (GStreamer's
`v4l2sink` as the writer gave "Failed to allocate a buffer" in `v4l2src`, a v4l2loopback problem).
The live: 1920x1080@60, `nvh264enc`, automatic bitrate (6 000 kbps), the onboard analog input in
the mix (the simulated device has no paired input, and virtual PipeWire sources are not listed).
One viewer: a headless `curl` on the Windows PC (a key, `/api/events` and `/live.mp4`, about 240 MB
in 303 s each stretch), through ufw opened for 8787/tcp during the run.

Scripted by the agent from Windows over SSH (`sc001-linux.sh`, ydotool clicks on the dock's Live
button and the panel's Go live and Stop): 5 minutes without a live, Go live, 5 minutes live, Stop;
maximized (client 1920x1034) then fullscreen (F11, 1920x1080). Same reading as Windows.

| Run (UTC) | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| windowed, no live (16:46:39–16:51:30) | 291 | 1.80 | 2.10 | 2.2 | 0 | 59 | 4.8 |
| windowed, live (16:51:42–16:56:40) | 298 | 1.10 | 1.60 | 1.8 | 0 | 59 | 2.6 |
| fullscreen, no live (16:57:06–17:01:53) | 287 | 1.80 | 3.60 | 4.5 | 0 | 59 | 4.9 |
| fullscreen, live (17:02:05–17:07:03) | 298 | 1.00 | 4.20 | 4.5 | 0 | 59 | 2.7 |

Result: windowed −0.7 ms at the median and −0.5 ms at the p95; fullscreen −0.8 ms and +0.6 ms
(budget 0.5 and 1). Every received frame was presented in all four stretches (sums of `recv` and
`pres` equal), no replaced frames. Pass, preliminary. The live makes the preview's frames ready
sooner, likely because the encoder keeps the CPU out of its deep idle states (not measured); the
spread between the two stretches without a live (p95 2.1 against 3.6) is again as large as the
live's effect.

The live's own lines (122): `tapdrop=0`, `queue=0`, `skips=0`, 1 viewer (0 in the first line of
each run); `repeated` 0 except 5 in each run's first line; `out` 6.1–6.5 Mbps; the audio ratio
0.999986 at 10 s, 1.000013 at 5 min.

## Windows (RTX 5070 Ti, Windows 11), 2026-12-16: SC-001, the full run (T076)

Release build with c2aa14d's change, `capturax --stats`, the ezcap at 1920x1080@60 with the PS5 (its menu, then GTA VI).
The live: the ezcap, `nvh264enc`, automatic bitrate (6 000 kbps), System and the card's input in the mix.
Two viewers: headless Firefox 162 on the CachyOS PC (local network) and Chrome on the maintainer's phone
on mobile data, through the public address. Presentation **Lowest latency**, the default: the maintainer's own
setting, Follow monitor, waits for the monitor's refresh (about 3.7 ms without a live) and was put
back after. Driven by `target/t076/run-a.ps1` (the Live key, F11); read by `loops.mjs`, the first
10 s of each stretch left out.

| Run (UTC) | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| windowed, no live (21:06:22–21:11:13) | 290 | 0.50 | 0.9 | 1.3 | 0 | 60 | 1.7 |
| windowed, live (21:11:40–21:16:30) | 290 | 0.60 | 1.0 | 13.1 | 0 | 59 | 1.7 |
| fullscreen, no live (21:16:51–21:21:41) | 290 | 0.60 | 1.1 | 1.7 | 0 | 60 | 1.7 |
| fullscreen, live (21:22:08–21:26:58) | 290 | 0.70 | 1.3 | 3.7 | 0 | 59 | 1.7 |

Result: +0.1 ms at the median in both (budget 0.5); +0.1 ms windowed and +0.2 ms fullscreen at the
p95 (budget 1). Every received frame was presented (sums of `recv` and `pres` equal), none replaced.
**Pass**; the glass-to-glass part is below. The windowed live had one late frame of 13.1 ms,
not explained.

The live's lines: `tapdrop=0`, `queue=0`, 18 repeated frames in each stretch, 27 and 6 skips. The
Firefox page showed 100% of 60 frames a second in both, no gap above 71 ms, so the skips are the
phone's (its 5G is slow, T062). The phone's page was back in the second live within its first seconds.

### Glass to glass with and without a live, 2026-12-16 (T076)

The preview maximized on the Samsung, the card's passthrough on the monitor beside it, the source the
CachyOS PC's HDMI (acceptance.md "The long run on Windows": a patch that flashes each second); clips at
240 fps of about 26 s, `tools/latency/analyze.py` on the patch, the pairs where the camera skipped frames left out.

| Clip | Running | Pairs | Median | p95 | min–max |
|---|---|---|---|---|---|
| 18:32 | the live, 3 to 4 viewers, and a recording | 18 | 34.1 ms | 36.1 ms | 32.0–36.2 |
| 18:53 | the live, 3 viewers | 18 | 33.2 ms | 35.7 ms | 28.2–35.7 |
| 19:21 | no live | 20 | 33.5 ms | 36.0 ms | 28.6–36.0 |

**The live adds nothing measurable** (+0.6 and −0.3 ms). All three are over spec #3's SC-001 (32 and 35 ms)
because of where they are read: the patch is at the top of the screen, and the delay falls going down it. The
recording spec's own clips, read in strips, give 30.6 and 32.2 ms at the top of the flashing page, 28.0 and 26.9 ms at its bottom.

So the PS5 was filmed again as in T033, without a live: the browser's `flash.html`, the preview fullscreen
on the Samsung, the passthrough on the AOC, 26 pairs a clip, none excluded.

| Clip | Presentation | Median | p95 | `lat_ms` median |
|---|---|---|---|---|
| `t076-w-ps5-lowest.mp4` | Lowest latency (default) | 29.7 ms | 31.8 ms | 1.8 |
| `t033-w-g2g-norec.mp4`, 2026-12-03 | the same | 29.0 ms | 32.1 ms | 2.0 |
| `t076-w-ps5-follow.mp4` | Follow monitor | 35.1 ms | 38.3 ms | about 5.1 |

**Pass**: within spec #3's limits and no slower than before the live was built (+0.7 ms, within the clips'
noise). Follow monitor, a choice of the user, costs 5.4 ms here.

## Windows (RTX 5070 Ti, Windows 11), 2026-12-21: SC-001 again on the Balanced plan (T076)

T076 ran on the High performance plan; the PC is on Balanced since 2026-12-16. Windowed only, 5 min each, the
same settings and build as above (`target/t076/run-r.ps1`, read by `loops.mjs`). The ezcap at 1920x1080@60 with
the PS5. Viewers: headless Firefox 162 on the CachyOS PC (local network) and Chrome on the maintainer's
Android phone on mobile data, through the public address.

| Run (UTC) | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| windowed, no live (12:53:18–12:58:09) | 290 | 0.60 | 1.0 | 1.1 | 0 | 60 | 1.9 |
| windowed, live (12:58:36–13:03:26) | 290 | 0.70 | 1.1 | 1.4 | 0 | 59 | 1.9 |

Result: +0.1 ms at the median (budget 0.5) and +0.1 ms at the p95 (budget 1); every received frame presented,
none replaced. **Pass.** On Balanced the preview is 0.1 ms slower at the median than on High performance, with and
without the live. The live's lines: `tapdrop=0`, `queue=0`, 18 repeated frames, 21 skips, two viewers in 51 of
58 lines. The Firefox page played 60 frames a second (18 485 frames in 308 s), no gap above 41 ms after its
first second, so the skips are the phone's.

Before this run the ezcap did not open (OBS had held it; then Media Foundation failed to read a sample).
`pnputil /restart-device` on its controller was refused ("waiting for a system restart to complete an earlier
operation"); a disable and enable of the controller as administrator was then run, and the card opened. Whether
that brought it back is not known: the command's output was lost.

## CachyOS (RTX 3050, i3-10105, KDE Plasma Wayland), 2026-12-21: SC-001, the full run with the ezcap (T076)

Release build at 05cfa31, `capturax --stats`, the ezcap (now in the CachyOS PC) at 1920x1080@60. **Its source is
the PC's own HDMI output** (maintainer's choice; no PS5): the card's input is the screen, its passthrough the
monitor, so the preview shows the screen inside itself. The screen runs at 1920x1080@60 (the card's EDID), on the
same clock as the card. The live: the ezcap, `nvh264enc`, automatic bitrate (6 000 kbps), System and the card's
input in the mix. Viewers: headless Firefox 162 on the Windows PC (local network, ufw opened for 8787 from the LAN
during the run) and, in the first live, Chrome on the maintainer's Android phone on mobile data (the router forwards
8787 to the Windows PC; `target/t076l/relay.mjs` repeated it to CachyOS). Driven from Windows by
`target/t076l/run-a.sh` (the Live key and F11 by ydotool, marks on the CachyOS clock), read by `loops.mjs`, the
first 10 s of each stretch left out.

| Run (UTC) | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| maximized, no live (14:47:26–14:52:16) | 290 | 0.80 | 0.8 | 1.5 | 0 | 60 | 9.9 |
| maximized, live (14:52:43–14:57:33) | 290 | 0.90 | 1.8 | 2.2 | 0 | 60 | 10.0 |
| fullscreen, no live (14:57:53–15:02:43) | 291 | 0.70 | 1.1 | 1.5 | 0 | 60 | 9.8 |
| fullscreen, live (15:03:10–15:08:00) | 290 | 0.80 | 1.9 | 2.2 | 0 | 60 | 10.0 |

Result: +0.1 ms at the median in both (budget 0.5); +1.0 ms maximized and +0.8 ms fullscreen at the p95 (budget
1). Every received frame was presented, none replaced. **Pass**, the maximized p95 at the limit.

- The live's lines: `tapdrop=0`, `queue=0`, 0 repeated, 1 and 0 skips. The Firefox page played 60 frames a second
  in both lives, no gap above 43 ms. The phone was in the whole first live (2 viewers in all 58 lines); the
  maintainer then left the page, so the second live had Firefox alone. The 5G proves only that it plays.
- **The closed loop locks the phase.** Card and screen share one clock, so each frame arrives at the same point of
  the refresh, and that point depends on how the app started: in fullscreen `ready_ms` read 24.7 ms in a 20 s
  trial and 8.3 ms in another start (present waiting for the display), and 0.7 ms in this run. The simulated
  device (its own clock) reads 1.0 ms in the same fullscreen. Within one app run the phase holds (off and live
  read the same in every trial), so the comparison with and without the live stands; the absolute values do not
  compare with the PS5's.

### Glass to glass with and without a live, 2026-12-21 (T076)

The same loop, the same app run for both clips: Chrome's `flash.html` on the left half of the screen, the preview
window on the right half (it shows the page's copy at a third of the size); one live with the Windows Firefox as its
viewer, then the live stopped. Filmed by the maintainer at 240 fps (stored at 30), the whole screen; regions given
by hand (`--regions`, Chrome's area and its copy in the preview), `tools/latency/analyze.py --fps 240`.

| Clip | Running | Pairs | Median | p95 |
|---|---|---|---|---|
| `t076-l-g2g-live.mp4` | the live, 1 viewer | 26 | 34.0 ms | 34.4 ms |
| `t076-l-g2g-nolive.mp4` | no live | 26 | 33.7 ms | 33.9 ms |

**The live adds +0.3 ms: pass.** The spread is near zero because the loop locks the phase; the value itself is
that start's phase, not comparable with the PS5's 29.7 ms on Windows.

## Windows (RTX 5070 Ti, Windows 11), 2026-12-21: SC-004, the viewer's delay (T052)

Release build at fbd4669, started with `CAPTURAX_LIVE_DEBUG=1`. The source: an Edge window showing the PC's clock
in local time (`target/t052/clock.html`, 1280 × 760) chosen in **Source → Windows**; `nvh264enc` at 20 Mbps
(2 Mbps for the 5G runs), no sound playing. Each viewer opened the page with `?debug` (the continuous stream) or
`?debug&hls` (the fallback forced); each screenshot holds the overlay's PC time (synced over `/api/time`) and the
clock inside the video, and their difference is the delay from the PC's screen to the viewer's. The PC on the local
network is headless Chrome 159 on CachyOS (`target/t052/lan.mjs`, run over SSH); the phones are the maintainer's.
Screenshots in `clips/t052/` (not in git).

| Viewer | Network | Path | Delay (each screenshot) | Plays in |
|---|---|---|---|---|
| Chrome 159, CachyOS PC | local network | continuous | 0.509, 0.514, 0.516 s | 0.58 s |
| Chrome 159, CachyOS PC | local network | HLS | 3.293, 3.294, 3.289 s | 0.53 s |
| Chrome, Galaxy S23 FE | Wi-Fi (public address, the router's loopback) | continuous | 0.506, 0.506, 0.534, 0.459, 0.409, 0.449 s | |
| Chrome, Galaxy S23 FE | Wi-Fi (public address) | HLS | 4.142, 4.142, 4.113 s | |
| Chrome, Galaxy S23 FE | 5G, 2 Mbps | continuous | 0.624, 0.595, 0.650, 0.885, 0.584, 0.734 s | |
| Chrome, Galaxy S23 FE | 5G, 2 Mbps | HLS | 4.441, 4.425, 4.457 s | |
| Safari, iOS 27.2 under iDroid (Xiaomi 12 Pro) | Wi-Fi (local address) | continuous | 1.741, 1.343, 1.093 s | |
| Safari, iOS 27.2 under iDroid | Wi-Fi (local address) | HLS | 6.414, 6.577, 6.560 s | |

Result: **pass** on every real device: the continuous stream at most 0.89 s (the 5G's worst), the fallback at most
4.46 s, plays within 0.6 s. The phone's 5G (T062: 1.6 to 7 Mbps) had small stalls even at 2 Mbps; the delay stayed
under 1 s.

- **iOS under iDroid is not a measure of an iPhone.** iDroid runs the unmodified iOS on an Android phone, its Metal
  translated to Vulkan ([tiann/iDroid](https://github.com/tiann/iDroid)): it showed about 28 of the live's 60 frames
  a second (242 frames in 8.5 s) and the video stalled often. The page kept its usual 0.27 to 0.30 s ahead of the
  playhead, so the delay beyond the local PC's 0.5 s is iDroid's decoding and drawing. Its HLS held 2.7 to 3.8 s
  ahead (Chrome 1.5 to 2.8). The real iPhone's delay is the spike's (iPhone 12, iOS 27.2: 0.51 s continuous and
  about 4 s HLS, on Wi-Fi and 5G, [live-delay.md](live-delay.md)), the same transport.
- Six of the S23's screenshots were taken with `?debug&hsl` (a typo): the page stayed on the continuous stream (0.26
  to 0.67 s ahead, rate 1.08 at times), counted as such above; the HLS runs were repeated with `?hls`. Three iDroid
  screenshots with the same typo are left out.
- Chrome on Linux and Android has its own HLS (`canPlayType("application/vnd.apple.mpegurl")`), so `?hls` plays there.

### CachyOS, the portal's window (T052, 2026-12-21)

The same build in the CachyOS clone (05cfa31, the code unchanged since), `CAPTURAX_LIVE_DEBUG=1`; the clock page in a
Chrome window, picked by the maintainer in KDE's picker (**Source → Screen or window**, a window); the portal's cast
1280 × 788 at 60 fps, `nvh264enc`, automatic bitrate (6 000 kbps). The viewer is headless Chrome 159 on the same PC
(`lan.mjs` at 127.0.0.1).

| Path | Delay (each screenshot) | Plays in |
|---|---|---|
| continuous | 0.542, 0.541 s | 0.27 s |
| HLS | 4.139, 4.139 s | 0.28 s |

**Pass.**
