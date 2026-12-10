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

The windowed run was on the AOC 27G2G4 (centre). The fullscreen run and glass to glass below were
on the Samsung (143.98 Hz), the passthrough on the AOC, as in spec #3's runs; each comparison is
within one monitor.

### SC-001 fullscreen and glass to glass (same day, second session)

Release build at f3dfab3 (before the REC-only display), `capturax --stats`, the preview
fullscreen (F11) on the Samsung, GTA V on the PS5. 10 minutes without recording
(17:50:48–18:00:46 UTC), then the hotkey and the first 10 minutes of the recording
(18:00:51–18:10:46); same recording settings as above.

| Run | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| no recording | 597 | 0.70 | 1.30 | 1.7 | 0 | 60 | 2.0 |
| recording | 595 | 0.80 | 1.40 | 2.3 | 0 | 60 | 2.3 |

Result: +0.1 ms at the median, +0.1 ms at the p95, no replaced frames. Pass (fullscreen).
`[record]` over the 10 minutes: `tapdrop=0`, `queue=0`, 14 repeated frames; ratio 1.000009 at
the start, 1.000023 after 10 min.

Glass to glass (spec #3's method): the PS5 browser showing `tools/latency/flash.html` served from
the PC, the passthrough (AOC) and the preview (Samsung, fullscreen) filmed together 25 s at
240 fps (Galaxy S23 FE); first while the recording above still ran (14 min 25 s in all), then
after it was stopped. `analyze.py video --fps 240`, regions given with `--regions` (read off a
frame); samples in `video-samples.csv`.

| Clip | Samples | Median | p95 |
|---|---|---|---|
| `t033-w-g2g-rec.mp4` (recording) | 24 (1 excluded: the camera skipped frames) | 29.6 ms | 32.3 ms |
| `t033-w-g2g-norec.mp4` (no recording) | 26 | 29.0 ms | 32.1 ms |

+0.6 ms at the median, +0.2 ms at the p95: within the clips' noise (spec #3 measured 28.9–29.0 ms
with the same setup). Pass.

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
audio ran 23 ppm fast, `audio=…:1.000023`). Inconclusive: measured again below with a PC's HDMI into the card.

### SC-003: A/V sync with the sync video (CachyOS PC's HDMI into the card)

2026-12-03, release build at 0fa63b5, `capturax --stats`. Source: the CachyOS test PC (RTX 3050,
KDE Plasma Wayland, 1920x1080@60, RGB full) playing `clips/sync-test-62min.mp4` fullscreen in
`mpv`, its sound on the NVIDIA HDMI output, into the ezcap's input; the agent ran both ends (SSH
and the Record hotkey). Recording: the ezcap, `nvh264enc` 12 000 kbps, one audio source (the
card's input). Offset = beep onset − flash onset on the file's timeline (positive: sound late),
`target/t033/syncoffset.py` (scratch; 0.0 ms on the source file itself, so the method adds
nothing). 60 min 10 s (15:59:32–16:59:44 local), 3613 flashes and beeps paired.

| Minute | Pairs | Offset median | min–max |
|---|---|---|---|
| 0 | 60 | +46.3 ms | 30.3–47.0 (the first pairs, while the follower settles) |
| 1 | 60 | +46.6 ms | 43.2–47.1 |
| 58 | 60 | +45.8 ms | 43.9–46.4 |
| 59 | 60 | +45.9 ms | 43.5–46.5 |

**Drift: −0.4 ms in 60 min** with the card's audio 23 ppm fast (`audio=…:1.000023`): the rate
follower holds the track on the video's clock. The PS5 run's +22 ms was the menu's own spread.
`[record]` over the run: `tapdrop=0`, `queue` ≤ 2, 111 repeated frames; 216 563 frames in the
file (59.95 fps).

The **fixed +46 ms** splits in two:

- **+21.4 ms is ours: AAC priming.** A scratch test (`target/t033/scratch-flash-beep.patch`)
  pushed a flash and a beep with identical times through `Recorder` with `nvh264enc` and copied
  the file: +21.4 ms, i.e. `avenc_aac`'s 1024 priming samples, played because the audio track's
  edit list starts at `media_time = 0`. This is the ≈ 21 ms T025 noted. With `x264enc` the same
  test gives −12.0 ms: the video's edit list adds an empty 33.3 ms (B-frames' composition
  offset) on top. **Fail until fixed**: the start must be within ±20 ms.
- **≈ +25 ms comes from the source.** The same chain captured outside CapturaX by ffmpeg
  (DirectShow, `ezcap Live GAMER ULTRA` + `HDMI (ezcap Live GAMER ULTRA)`, PCM audio, 20 s) gives
  +31.6 ms: mpv, the HDMI output and the card already deliver the sound late, and CapturaX's
  capture times add nothing beyond the priming (46.0 − 21.4 = 24.6 ms ≤ DirectShow's 31.6 ms).

So after the priming fix the file should hold the source's own offset (≈ +25 ms here), constant
for an hour. SC-003's ±20 ms at the start cannot be shown with this source: no reference here
plays sound and picture in step.

### SC-003 after T032a (the AAC priming dropped, B-frames off)

2026-12-03, release build with T032a's change, same chain and analysis as above (`nvh264enc`
12 000 kbps, the card's input), two recordings of 22 s from the Record hotkey:

| Recording | Pairs | Offset median | min–max |
|---|---|---|---|
| 1 | 22 | +20.4 ms | 19.6–21.2 |
| 2 | 22 | +22.4 ms | 21.1–22.6 |

From +46.3 ms to ≈ +21 ms: the priming is gone, and what is left is below ffmpeg DirectShow's
+31.6 ms on the same chain, i.e. the source's own. The test pushing a flash and a beep with
identical times (`a_flash_and_a_beep_pushed_together_stay_together`) reads 0.0 ms picture and
+0.04 ms sound with `x264enc` and `nvh264enc`, in the fragmented file and its plain copy (before:
picture +33.3 ms with x264, sound +21.4 ms with both). **Pass** for what CapturaX adds.

## Windows: recording a screen (T044), 2026-12-04

Release build at 4604268, `capturax --stats`, the ezcap previewing the PS5 on the AOC (windowed,
not touched), the Philips 221EL (1920x1080 at 60 Hz) playing a video fullscreen. The agent ran
it alone: 5 min of preview (15:15:06–15:20:05 UTC), then the Record key and 30 min recording the
Philips (`nvh264enc` 12 000 kbps, the card's input; System waits for T052). 5 min per run from
here on (maintainer, 2026-12-04: the spec's method). No 1440p screen here: the 1080p60 one.

### SC-001 while recording a screen

| Run | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|
| no recording | 299 | 0.80 | 1.40 | 1.7 | 0 | 60 | 2.2 |
| recording, first 5 min | 299 | 0.70 | 1.40 | 2.1 | 0 | 59 | 2.1 |
| recording, 30 min | 1796 | 0.70 | 1.40 | 9.9 | 0 | 59 | 2.1 |

No growth at the median nor the p95, no replaced frames. The 9.9 ms is one second (15:46:44) with
UI work (`ui=4`). Pass.

### SC-002: a 1080p60 screen for 30 minutes

`[record]` over the run: 108 002 frames pushed, `repeated=0`, `tapdrop=0`, `queue=0`. The file
(2.4 GB, copied in 2.9 s): 108 015 samples over 1800.25 s at 60 fps, decoded to the end with no
error: **100 %**. Pass. (The DDC/CI standby at 15 min changed nothing: see acceptance.md.)

## Windows, the long block (T055), 2026-12-05

Release build at 50f8abe, `capturax --stats`, run by the agent alone (`target/t055/run_long.ps1`:
timers, the Record key and F11 sent to the window; F11 checked afterwards with screenshots).
The ezcap at 1920x1080@60 from the CachyOS PC's HDMI, which played 25 min of the GTA V
footage recorded in T033 (mpv fullscreen, its sound on HDMI) in place of the PS5. The preview
maximized on the main screen (1920x1080), then fullscreen. Recording: the ezcap, H.264
`nvh264enc`, automatic bitrate (12 000 kbps), System (Spotify playing, Discord off) and the card's
input. `target/t033/loopstats.py` over each 5-minute stretch (UTC):

| Run | Stretch | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|---|
| windowed, no recording | 04:30:50–04:35:47 | 296 | 0.60 | 1.20 | 1.7 | 0 | 60 | 1.9 |
| fullscreen, no recording | 04:35:50–04:40:47 | 296 | 0.60 | 1.30 | 2.8 | 0 | 60 | 1.9 |
| windowed, recording | 04:40:56–04:45:53 | 297 | 0.70 | 1.40 | 1.8 | 0 | 60 | 1.9 |
| fullscreen, recording | 04:45:56–04:50:53 | 296 | 0.70 | 1.40 | 1.7 | 0 | 60 | 2.1 |

Result: +0.1 ms at the median in both (budget 0.5), +0.2 ms (windowed) and +0.1 ms
(fullscreen) at the p95 (budget 1), no replaced frames. **SC-001 passes on Windows** with System
and the card's audio recorded. `[record]` over the 10 minutes: `tapdrop=0`, `queue=0`, 149
repeated frames (0.41 %; the PS5 gave 14 in T033: this source is mpv showing 59.94 fps footage
on a 120 Hz desktop). The file: 36 012 video samples in 600.4 s (99.97 % of 60 fps), 973 MB.
Glass to glass with a recording was measured in T033 (pass); not repeated.

## Linux, the long block (CachyOS, RTX 3050, KDE Plasma 6 Wayland), 2026-12-09

Release build at `e451a16` plus the session-number fix (acceptance.md), `capturax --stats`, run by
the agent alone (`~/capx/lnx/long.sh` on that PC: timers, the Record key and F11 by `ydotool`).
The ezcap at 1920x1080@60 from the PC's own HDMI output, the PC's only screen: the preview shows
the desktop it is on, a tunnel that changes every frame (the bubbles' numbers, the clock). The
preview maximized, then fullscreen. Recording: the ezcap, H.264 `nvh264enc`, automatic bitrate
(12 000 kbps), System and the card's input. `loopstats.py` over each 5-minute stretch (UTC):

| Run | Stretch | Lines | `ready_ms` median | per-second max, p95 | max | `repl` | `pres` min | `lat_ms` median |
|---|---|---|---|---|---|---|---|---|
| windowed, no recording | 14:51:20–14:56:17 | 297 | 0.80 | 0.90 | 1.6 | 0 | 60 | 10.0 |
| fullscreen, no recording | 14:56:20–15:01:17 | 297 | 0.80 | 0.80 | 1.1 | 0 | 60 | 9.9 |
| windowed, recording | 15:01:25–15:06:22 | 297 | 0.90 | 1.60 | 2.2 | 0 | 60 | 10.1 |
| fullscreen, recording | 15:06:25–15:11:22 | 297 | 0.90 | 1.60 | 1.8 | 0 | 60 | 10.1 |

Result: +0.1 ms at the median in both (budget 0.5), +0.7 ms (windowed) and +0.8 ms (fullscreen)
at the p95 (budget 1), no replaced frames. **SC-001 passes on Linux**, with less room than on
Windows (+0.2 ms). `lat_ms` is about 10 ms here against 2 ms on Windows in both runs, with and
without a recording (the Linux capture's own path; spec #3). `[record]` over the 10 minutes:
35 702 frames pushed, `repeated=0`, `tapdrop=0`, `queue=0`. The file: 35 999 video samples in
600.08 s (**99.99 %** of 60 fps), 521 558 885 bytes: below the estimate by 44 %, but this
footage is mostly still; SC-005 is measured with game footage below.

### SC-002 and SC-003 on Linux: the sync video for 62 minutes

Right after the block above (same build and settings): the Record key, then
`clips/sync-test-62min.mp4` fullscreen in mpv on the same PC (on top of the preview), its sound on
the NVIDIA HDMI output into the card, until it ended (15:11:37–16:13:45 UTC).

- **SC-002**: every `[record]` line of the run reads `repeated=0`, `tapdrop=0`, `queue=0`. The file
  (298 MB, plain MP4): 223 628 video samples over
  3727.3 s, **99.99 %** of 60 fps. Pass.
- **SC-003** (`syncoffset.py --audio 2`, the card's track; 3720 pairs): the first full minute
  +103.0 ms, minutes 1–61 between +96.6 and +97.2 ms, the last +96.8 ms: **drift −6.2 ms in 62
  min**, pass (the card's audio 41–45 ppm fast, `audio=…:1.000045`).
- **The fixed offset fails.** The same chain captured outside CapturaX by GStreamer
  (`v4l2src` NV12 + `pulsesrc` of the card's input in one pipeline into Matroska, 35 pairs) gives
  **+27.4 ms**, like Windows' DirectShow reference (+31.6 ms) and Windows' CapturaX files (≈ +21 ms).
  So CapturaX on Linux makes the sound about **70 ms later** than the source does: SC-003's
  ±20 ms at the start failed on Linux. Fixed the same day (below).

### SC-003 on Linux: the cause and the fix

Short runs (`synct.sh`: 40 s of the sync video from 600 s, the card's track) gave +128.7, +135.8
and +111.4 ms, a different offset each run; with the ezcap's input as a capture-only stream the
same, so not the preview's duplex session.

- **The stamps are right.** A scratch probe logged when the flash reaches the process (the
  preview's frame copy, mean luma rising) and when the beep does (the PipeWire input's process
  callback, peak rising), each with its capture stamp. Over 40 pairs the beep's stamp is
  **+40 ms** after the flash's, steady, near the reference. The input's `pw_time`: 128 frames a
  cycle, `delay` 3–4 ms, nothing queued; the card's ALSA buffer about 3 ms.
- **The file moved the picture.** In the file the video's samples start at 0 on a regular grid
  (1/6000 time base, 100 a frame), with no edit list, while the source's first frame entered the
  feeder at **pts 74.9 ms** (run probe2: file offset +111.4 ms, and 111.4 − 74.9 = 36.5 ms, the
  stamps' offset). `mp4mux` starts the video at `media_time = 0` whatever its first `pts`, so the
  whole picture moved earlier by the time the first frame took to come; the sound starts at
  zero. The time varies with the device's start, hence the varying offset.
- **Fix** (research R4 "The video starts at zero too", R8): the feeder pushes the first frame
  also in every slot before its own, from zero. Test: `a_flash_and_a_beep_pushed_together_stay_together`
  now starts the video 83 ms after zero; without the fix it reads the flash at −83.3 ms, with it
  in step (x264 and NVENC).
- **After the fix**, three runs: **+42.2, +39.2 and +41.2 ms**, against the reference's +27.4 ms:
  13 ms apart, within SC-003's ±20 ms. The 62-minute run's drift (−6.2 ms) is unchanged by a
  start fix, so the end stays within too. Pass on Linux.
- **Windows** has the same feeder: its files (≈ +21 ms against DirectShow's +31.6 ms) also had
  the picture moved earlier by its first frame's time, smaller there. To measure again when the
  card is on Windows.

### SC-005 on Linux: 10 minutes of game footage

16:14:09–16:24:09 UTC, the GTA V footage (`gta25.mkv`) fullscreen in mpv on the PC's HDMI
output, its sound on HDMI into the card; automatic bitrate 12 000 kbps, tracks Mix, System,
card. The file: 982 504 867 bytes in 600.09 s (35 999 video samples, 99.99 %, `tapdrop=0`). The
estimate (5.6 GB per hour, `gb_per_hour(12000, 3)`) is 933 474 000 bytes for 600.09 s: **+5.3 %**,
within ±15 %. Pass (check 13 on Linux).

### SC-002 on Linux: a 1080p60 screen for 30 minutes

2026-12-09, 17:59:46–18:29:54 UTC, the release build at `8d018ab`, `capturax --stats`, run by the
agent alone (`~/capx/lnx/sc002s.sh`): the portal's screen (the saved permission) recorded while
mpv played the 60 fps sync video fullscreen for 30 min. `[record]` over the run: 108 308 frames
pushed, `repeated=6` (the first seconds), `tapdrop=0`, `queue=0`. The file (139 MB): 108 431
video samples over 1807.2 s, **99.99 %** of 60 fps, decoded to the end with no error. Pass.

## Windows: SC-003 after the fix (T069), 2026-12-09

Release build at `1423930` (the SC-003 fix in), `capturax --stats`, run by the agent
(`target/t069/run.ps1`): the CachyOS PC's HDMI (`mpv --fs` of the sync video, 40 s from 600 s)
into the ezcap; per run the app started, the Record key, the 40 s, the Record key, the app
closed. Settings for the runs only: the preview's device, native resolution, the card's input
alone (System off); restored afterwards. `syncoffset.py` (the Mix and the card's track read the
same).

| Run | Offset median | Spread in the run |
|---|---|---|
| 1 | +28.6 ms | 27.5–28.9 (but the first pair) |
| 2 | −21.5 ms | −20.5 to −21.8 |
| 3 | −25.5 ms | −25.1 to −26.9 |
| 4 (probe build) | −29.3 ms | |
| 5 (probe build) | −29.9 ms | |
| 6 (probe build) | −68.1 ms | |

**Fail**: steady within a run, but 97 ms apart between app starts (sound early by up to ≈ 100 ms
against the source). Every run's file starts with the same lead (the first source frame at
47–58 ms, 2–3 slots filled), so the fix works as meant and is not the cause.

References on the same chain, each a fresh open of the card:

| Path | Opens | Offset median |
|---|---|---|
| ffmpeg DirectShow (`dshow`, PCM) | 5 | +38.6, +35.9, +32.8, +32.2, +35.0 ms |
| GStreamer `mfvideosrc` + `wasapi2src` into Matroska (`target/t069/gstref.ps1`) | 3 | −24.4, −21.8, −20.4 ms |

What is known:

- **The mux is faithful.** A scratch probe (`target/t069/probe.patch`) logged the flash's and the
  beep's times as they enter the recording (`Feeder::push`, `AudioInput::push`): −29.2, −29.7
  and −68.0 ms in runs 4–6, the files' values. A changed flash-and-beep test (the sound's first
  packet 60 ms after zero) still passes: the audio track's late start is filled from zero.
- **The stamps differ from DirectShow's by ≈ 55 ms, already in a plain GStreamer pipeline**, and
  CapturaX adds a per-start part (−6 to −103 ms against DirectShow over six starts; GStreamer's
  three within 4 ms).
- `mfvideosrc` stamps a frame with the pipeline clock when `IMFSourceReader::ReadSample`
  returns (synchronous; `llTimestamp` passed as null: the device's time is dropped), i.e. its
  arrival.
- **The audio's stamps are right; the sound really reaches the process first.** The probe's
  second version (also in `probe.patch`) logged each flash's and beep's capture stamp and
  arrival on one clock, three more runs from the app's start:

  | Run | File | By capture stamp | By arrival | Video arrival − stamp | Audio arrival − stamp |
  |---|---|---|---|---|---|
  | 7 | −24.3 ms | −24.7 ms | −21.8 ms | 1.2 ms | 4.3 ms |
  | 8 | −13.9 ms | −14.8 ms | −11.7 ms | 1.2 ms | 3.9 ms |
  | 9 | −29.8 ms | −30.4 ms | −27.3 ms | 1.2 ms | 4.5 ms |

  The WASAPI QPC stamps sit 4 ms before the packets' arrival (480-frame packets): no error
  there. The video is stamped at its arrival, so whatever the frame waits before Media
  Foundation hands it over (in the driver, the card's path or the source reader) is invisible,
  and it changes with each open.
- **Media Foundation hides no varying wait.** A scratch reader (`target/t069/mfprobe`, a
  synchronous `IMFSourceReader` at 1080p60 NV12 as `mfvideosrc` uses) compared each frame's
  `MFSampleExtension_DeviceTimestamp` with its arrival: 9.3 ms (9.0–11.3) in each of six opens,
  the device's frames 16.67 ms apart.
- **With one playback of the source, CapturaX is steady and the reference is not**
  (`target/t069/run3.ps1`: mpv started once, a GStreamer reference and a CapturaX run from the
  app's start in turn):

  | Recording | Offset |
  |---|---|
  | GStreamer 1 | −18.1 ms |
  | CapturaX 1 | −19.1 ms |
  | GStreamer 2 | +34.0 ms |
  | CapturaX 2 | −19.5 ms |
  | GStreamer 3 | +31.2 ms |
  | CapturaX 3 | −20.1 ms |
  | GStreamer 4 | −12.2 ms |

  Over all of the day's opens both land mostly near −20 ms, sometimes ≈ 50 ms later (CapturaX
  +28.6 once, GStreamer +31 and +34) or earlier (CapturaX −68.1 once); DirectShow (another
  audio path to the card) always near +35 ms. So the change comes from outside CapturaX: the
  card's sound path through WASAPI, per open (and the earlier runs also restarted mpv each time).
- **Verdict: pass** (maintainer, 2026-12-09): SC-003 is judged on what CapturaX adds (decision
  of 2026-12-03); the card's own per-open offset is neither compensated nor corrected.
- **Superseded: "which side is the truth".** DirectShow (+32 to +39 ms) and Linux (GStreamer +27.4 ms,
  CapturaX +39 to +42 ms) put the sound 30–40 ms after the picture; the Media Foundation paths
  put it 12–68 ms before. Windows' glass to glass of 29 ms (above) leaves little room for the
  picture to wait 50 ms before it is handed over, but it was a different source (the PS5) and
  day. A physical check of the source (the card's HDMI passthrough on a screen with sound,
  filmed in slow motion) or the DirectShow path's own stamps would settle it.

Before the fix the Windows files read ≈ +21 ms: the picture moved earlier by its first frame's
time (≈ 50 ms) hid most of this.
