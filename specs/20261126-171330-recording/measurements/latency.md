# Latency and sync (SC-001, SC-002, SC-003; T033)

## Windows (RTX 5070 Ti, Windows 11), 2026-12-03: a GTA V session

Release build at 1a22ba7, `capturax --stats`. The maintainer played GTA V on the PS5 through the
preview (ezcap at 1920x1080@60, maximized window, left monitor); the agent started and stopped
the recording with the Record hotkey. Recording: the ezcap device, H.264 `nvh264enc`, automatic
bitrate (12 000 kbps), one audio source (the card's input, `HDMI (ezcap Live GAMER ULTRA)`);
System is not recorded until T052. Per-second `[loop]` lines: `ready_ms` median/max; below, the
median of the medians and the p95 and max of the per-second maxima.

### SC-001: the preview with and without a recording

10 minutes without recording (12:34:45–12:45:04), then the first 10 minutes of the recording
(12:45:10–12:55:00), the window kept still on the same monitor. Not yet measured: fullscreen,
glass to glass with a recording, recording a 1440p screen (US2).

| Run | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| no recording | 618 | 0.70 | 1.30 | 2.1 | 0 | 60 | 1.9 |
| recording | 589 | 0.80 | 1.50 | 2.4 | 0 | 60 | 2.0 |

Result: +0.1 ms at the median (budget 0.5), +0.2 ms at the p95 (budget 1), no replaced frames.
Pass (windowed).

### SC-002: frames in the file

The recording ran 60 min 33 s (12:45:04–13:45:38); after 12:55 the maintainer was free to move
and minimize the window. `[record]` over the whole run: `tapdrop=0`, `queue=0`, 77 repeated
frames (0.035 %). The file (5.8 GB, plain MP4 after the copy, 7.0 s) has 217 661 video samples
over 3633.3 s. The PS5 sends 59.94 fps (the trak's mean frame duration, and `qtdemux`'s
`60000/1001`): 217 661 of 217 782 expected, **99.94 %**; even counted at 60 fps, 99.84 %.
Pass (≥ 99.5 %).

### SC-003: A/V sync, relative only

The PS5 cannot play the flash-and-beep video (no USB playback in its media gallery, no sound in
its browser). Instead the maintainer moved the cursor in the PS5 menu for 30 s at the start and
at the end of the recording: each move changes the highlight and plays a click. The offset is the
click's onset minus the frame where the highlight changes (scratch analysis on an MKV remux of the
file, as ffmpeg refused the MP4 then, see acceptance.md).

| Segment | Pairs | Offset median | p25–p75 |
|---|---|---|---|
| start (0–30 s) | 22 | +91 ms | 87–97 |
| end (3592–3633 s) | 31 (2 game sounds dropped) | +113 ms | 106–116 |

The fixed ~90 ms is likely the PS5's own (the menu's animation starts before its click); the
change, **+22 ms in 60 min**, is just over the ±20 ms budget if it is real drift (the card's
audio ran 23 ppm fast, `audio=…:1.000023`). Inconclusive: to be measured with the PC's HDMI
into the card playing tools/latency's sync video (an absolute offset at the start and the end).
