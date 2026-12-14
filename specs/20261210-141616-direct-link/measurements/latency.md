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
