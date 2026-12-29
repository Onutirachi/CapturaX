# Measurements: Compatibility

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## The black first frame, in the test (T004, T005; FR-009, SC-004 first part)

2026-12-27, Windows, RTX 5070 Ti, GStreamer 1.28.8. The test
`fed_pictures_are_scaled_with_bars_and_follow_a_new_size` as T004 leaves it, 50 runs, 8 at once:

| Code | Passed |
|---|---|
| without the fix (the pipeline on a Direct3D 11 device of its own) | 0 of 50 |
| with the fix (the pipeline on the capture's device) | 50 of 50 |
| without the fix, pictures in system memory as the old test had them (the slow path) | 100 of 100 |

- **The slow path gives no black frame.** The test had a fault of its own: it pushed 30 pictures of the first size
  and went on to the second. On a busy PC the pipeline took its first picture after that, so the first frame was
  already the second size: x = 170 fell on its side bar and read as black, with the picture white in the middle (25
  of 240 diagnosed runs, 12 at once). The test now changes size only after it saw the first. No fallback is at risk.
- Real recordings: next section.

## The black first frame, in real recordings (T006; SC-004)

2026-12-27, Windows, RTX 5070 Ti, the AOC screen (1920 × 1080 at 144 Hz), H.264 on `nvh264enc`, no sound, the app in
the tray. 32 busy processes on 32 threads from 0.3 s before Start until the recording ran; the builds alternated, 25 at
a time. A frame is black when its brightest point is under 10 of 255. Script: `scratch/t006/run.py`.

| | `main` (`f1b4f1d`) | T005 |
|---|---|---|
| recorded | 50 | 50 |
| first frame black | **2** (147 and 6 black frames) | **0** |
| starts given up ("no frame within 5 s"), not among the 50 | 2 | 0 |
| capture playing → its first frame, median / worst | 22 ms / 1.80 s | 6 ms / 0.13 s |

- **It reaches users, by another way than the test's.** Both black recordings are the app's own black frame: the
  capture gave nothing within `FRAME_WAIT` (1 s), so the recording started without it. The test's fault (a black
  background in place of the picture) was seen in none of the 50.
- With T005 the first frame came at once every time, so that wait never ran out. The rule itself is unchanged: a
  screen that gives nothing for 1 s still starts black.
- One start given up followed the same late first frame; the other's log was not looked into. An earlier run, stopped
  by the script at its fourth `main` recording, had one more: 7.1 s between the first frame and the pipeline built,
  cause not known. T005 had none in 50 starts; so few cases do not prove that it cannot happen.

## Encoders of the maintainer's PC (T008, T009)

The check of all takes 3.2 s. New in it: `d3d12h264device1enc`, on the AMD card. The table is as before (NVIDIA's for
the three formats). Limits read: H.264 4096 × 4096; HEVC 8192 × 8192 (NVIDIA) and 8192 × 4352 (AMD); AV1 8192 × 8192.

## A live's peaks (T010, FR-007)

`every_encoder_holds_a_live_s_peaks`: 2 s of a still picture, then 3 s of noise, at the 15 automatic settings (480p to
2160p, 30, 60 and 120 fps). The most any 1 s holds, as a multiple of the bitrate; the limit is 1.5. About 75 s.

| Encoder | 1.5 times as the peak | Final |
|---|---|---|
| `nvh264enc` | 1.65 | **1.49** |
| `x264enc` | 1.47 | **1.47** |
| `amfh264enc` (`lcvbr`) | 1.04 | **1.04** |
| `d3d12h264device1enc` (AMD) | 2.47 | **1.10** (`cbr`) |
| `d3d12h264enc` (NVIDIA) | 5.06 | 3.28 in `cbr`: left out |

The noise is weak (contrast 0.25, made at a quarter of the size) on purpose: with full noise every encoder's least,
at the worst quality, is over the limit (`amfh264enc` at 1080p60: 11.2 Mb/s for a limit of 9), whatever its settings.
Full noise at 1080p60 for 6 Mb/s: `lcvbr` 12.7 Mb/s, `vbr` and `cbr` 22.5.

**OpenH264** (T052), the last resort where there is no other encoder, passes the limit:

| Setting | 480p30 | 720p30 | 720p60 | 1080p60 |
|---|---|---|---|---|
| as used | 1.56 | 1.80 | 1.95 | **2.12** |

With `enable-frame-skip` about 20 % of the frames are lost and the most is 2.15; with `rate-control=buffer`, 17 to 29.

**Not tried**: Intel (QSV, with its limit for each frame) and VA. No such hardware here.

## The wide screens (T012, SC-001)

`wide_screens_are_made_in_*`: 5120 × 1440 and 7680 × 2160, 15 frames, 5 times each from system and from D3D12
memory, the recording's settings, and in H.264 the live's too; the size and the frames of the file and of its plain
copy. 180 of 180 on the maintainer's Windows PC (the table); 30 of 30 on the Linux PC, from system memory (`nvh264enc`,
`nvh265enc`; no AV1 there).

| Format | Encoders | Made |
|---|---|---|
| H.264 | `nvh264enc`, `amfh264enc`, `d3d12h264device1enc` | 4096 × 1152, 120 of 120 |
| HEVC | `nvh265enc`, `amfh265enc` | as the source, 40 of 40 |
| AV1 | `nvav1enc` | as the source, 20 of 20, after the tier's fix (research R2); before it, none from 3840 × 2160 up |

## The two graphics cards (T021, SC-002)

2026-12-27, Windows. A 1920 × 1080 page that moves at 144 Hz, full screen; recorded in H.264 at 60 fps for 60 s, no sound,
the app in the tray. Each picture carries its time and number, read back from the file. The maintainer was using the PC
on the other screens. Script: `scratch/t021/run.py`.

| Screen | Encoder | Captured on | Lost at the encoder | Encoder's use |
|---|---|---|---|---|
| ARZOPA (AMD) | `nvh264enc` | NVIDIA (as built) | **0** of 3608 | 17 % |
| ARZOPA | `nvh264enc` | AMD, the screen's | 0 of 3607 | 15 % |
| AOC (NVIDIA) | `nvh264enc` | NVIDIA | **0** of 3609 | 16 % |
| ARZOPA | `amfh264enc` | AMD | **908** of 3606 | 100 % |
| AOC | `amfh264enc` | AMD (as built) | **669** of 3607 | 58 % |
| AOC | `amfh264enc` | NVIDIA, the screen's | 898 of 3607 | 98 % |
| ARZOPA, 20 min later | `amfh264enc` | AMD | **0** of 3607 | 43 % |

- NVIDIA's encoder passes SC-002. The capture's card changes nothing in the frames: the encoder's is kept.
- **AMD's encoder passes only sometimes; the cause is not proven.** In the bad runs it was nearly full and made about 45
  frames a second; in the good one it made 60 at 43 %: about 3 times slower at the same work, as with a lower clock. It also
  lost frames with a still page (82 of the first 600), and none in four later runs of 16 s, with T017's path, with the one
  before it, with `ultra-low-latency` and with `preset=speed`: those four compare nothing, as the fault was away.
- Outside the app, 480 pictures of that page as fast as it takes them: `quality` (ours) 120 fps, `balanced` 293, `speed` 306;
  `ultra-low-latency` with `quality` 138. The same PSNR (48.7 dB), but on an easy picture (1.6 Mb/s).

### AMD's presets on hard pictures (T021a)

Outside the app, 3 s at 1080p60 of fine detail that turns, zooms and has grain ("game"), and of a fast pan; brightness
only. `scratch/t021/hard.py`.

| Picture, settings | `quality` | `balanced` | `speed` |
|---|---|---|---|
| game, H.264 recording, 12 Mb/s | 123 fps, 38.67 dB | 260 fps, 38.64 dB | 261 fps, 38.62 dB |
| game, H.264 live, 6 Mb/s | 126 fps, 38.41 dB | 256 fps, 38.41 dB | 261 fps, 38.41 dB |
| game, HEVC recording, 8 Mb/s | 223 fps, 38.54 dB | 258 fps, 38.54 dB | 260 fps, 38.39 dB |
| pan, H.264 recording | 125 fps, 43.49 dB | 262 fps, 43.49 dB | 226 fps, 43.49 dB |
| pan, H.264 live | 126 fps, 43.23 dB | 262 fps, 43.23 dB | 265 fps, 43.24 dB |
| pan, HEVC recording | 206 fps, 44.16 dB | 261 fps, 44.15 dB | 224 fps, 44.12 dB |

`balanced` is taken for all: twice as fast in H.264, at most 0.03 dB and 0.0012 of SSIM lost. The live's peaks with it: at
most 1.04 times the bitrate. In the app, 60 s of the ARZOPA with it: 0 of 3607 lost,
the encoder at 54 %. The AOC with it (T056, 2026-12-29, the same page and script): 0 of 3607, the encoder at 54 %. **Not proven**: that it ends the losses above, which cannot be brought about at will; AV1 and
AMD's own cards were not tried.

**The preview's window** moved between the AOC and the ARZOPA: 60 presented a second on both, about 2 ms, colors right.

## HDR (T021, FR-010)

No monitor of the maintainer does HDR, so a virtual screen was used (Virtual Display Driver 26.12.3, signed; Windows 11
26H2, build 26300), removed after. A still page drawn in HDR; values read from the recordings, of 255.
Scripts: `scratch/t021/hdrrun.py`, `hdrwin.py`, `windowhdr.py`.

| | Grays to 224 | White | 1.5, 2, 3 times white |
|---|---|---|---|
| HDR off | within 1 | 255 | 255, 255, 255 |
| HDR on, white at 300, 400 and 200 nits | the same | 239 | 248, 250, 251 |

- HDR switched on and off and the white level moved during one recording of the still page: followed each time, with
  `nvh264enc` and `amfh264enc`, each capturing on its card. With `amfh264enc`, where every frame was checked, none had
  wrong grays.
- A window recorded while it went from the HDR screen to the AOC and back: right on each. **On leaving the HDR screen, 23
  frames (about 0.4 s) are dark**: research R6. With T021b's first form none is dark, but on coming back to the HDR
  screen 12 (0.2 s) are too bright; since the pictures left in 8 bits are dropped, no frame is wrong either way
  (`nvh264enc` 639 frames, `amfh264enc` 641).
- The preview's window on the HDR screen, off and on: 60 a second, the same colors in the interface.
- **Not tried**: a real HDR monitor, a live (it takes the same capture), Windows before 24H2.
- **Limit before Windows 11 24H2** (FR-010, read in the sources, not seen): a screen's highlights are cut, and a window comes out too bright.

## Cameras of the older Windows interface (T022, FR-011)

GStreamer 1.28.8, no window, with the example `device_record`. In place of a softcam, OBS's virtual camera (32.2.2),
already installed, fed through its shared memory with known colors at 1280 × 720, 60 a second. Scripts: `scratch/t022/`.

| Check | OBS Virtual Camera | Camera (NVIDIA Broadcast), its program open at 1920 × 1080 |
|---|---|---|
| Listed | once, but only while fed (below) | once, 12 modes |
| Picture | 59.9 a second, colors right | 29.4 a second, right; **only at 1920 × 1080**, the other 11 sizes fail (below) |
| Recording and live, together | 60 a second, 0 lost at the encoder | 30 a second, 0 lost at the encoder |
| Two programs at once | both play, 60 a second | both play, 29 a second |
| Its source stops | goes on with OBS's own picture, no error | not tried |

- **OBS's camera is not listed until OBS has started it once**: until then the filter offers no format, asked without
  GStreamer too. Outside the project.
- **NVIDIA's camera accepts only the size it has now**: it lists 12 and refuses 11 (`VFW_E_TYPE_NOT_ACCEPTED`), asked without
  GStreamer too, and also after `IAMStreamConfig::SetFormat`, which OBS calls and GStreamer does not (`fmt.py`). So the
  fault is the filter's. But the app's own choice is the largest, 3840 × 2160: **the camera fails until 1920 × 1080 is
  chosen by hand**. `IAMStreamConfig::GetFormat` gives the current size.
- **With its program closed** it does not find that program's shared memory and failed at both sizes tried: **Failed**.
- **Sound**: an entry named as the C920 gets the C920's microphone by name. NVIDIA's and OBS's have no input here: none.
- **In use** is not expected for these devices: the app asks Windows' camera activity report, which knows Media
  Foundation cameras (not tried: OBS's filter accepts two programs). NVIDIA's refusal was told as **Failed**.
  The C920 itself, held by NVIDIA Broadcast, was told as **In use**, as before.
- **Disconnected** is not shown: an entry removed while it played went on playing and stayed listed.

The path's four limits (research R7): no MJPEG or P010; no declared colors; no cards that are Plug and Play but missing
from Media Foundation; and no arrival while the app runs (seen: an entry added was not reported in 11 s).
The first three are read from GStreamer's source, not measured.

**After T023**, with no mode chosen: NVIDIA's camera opens at 1920 × 1080 (29.2 a second) and OBS's at 1280 × 720 (59.9), each
the camera's current format. The move by name and the single entry are proven by tests only: no device here is in both
interfaces.

## Size ranges (T024, FR-012)

Linux, GStreamer 1.28.9, no window: `vivid` with one HDMI input at 1280 × 720, 60 a second, whose sizes are 16 × 16 to
16384 × 8640; `device_record` (release), 6 s, with a recording and a live at once. Listed: the 16 common sizes and the largest.

| Mode | Preview, frames a second | Recording and live |
|---|---|---|
| 1920 × 1080 (the app's own choice) | 59.6 | 0 lost at the encoder |
| 640 × 480 | 60.0 | 0 lost |
| 3840 × 2160 | 58.3 | 68 and 103 lost: two encodes at that size on the RTX 3050 |
| 16384 × 8640 (debug build only) | 8.2, then **No signal** | both failed |

- The picture, seen at 1920 × 1080, is right. The device alone, without the app: 59.99 a second at 640 × 480 and 1920 × 1080.
- A debug build gives 53 a second at 1920 × 1080: measure with a release build.
- **Auto max resolution** took that largest size, which cannot be used here. Since then the automatic modes stop at
  4096 × 2160 for a range (FR-012); proven by tests with `vivid`'s own range, not played again.

## Conversions on several threads (T025, FR-015)

Windows PC (32 threads), GStreamer 1.28.8, no window, milliseconds for a 3840 × 2160 frame; the PC in normal use. GStreamer's
elements by run time (170 frames less 20); the balance's table in its own test, median of 300.

| Conversion | 1 thread | 4 threads | All |
|---|---|---|---|
| BGRx to NV12 | 10.4 | 2.8 | 1.5 |
| YUY2 to NV12 | 7.0 | 2.1 | 0.9 |
| I420 to NV12 | 1.4 | 0.5 | 0.3 |
| P010 to NV12 | 5.7 | 1.6 | 0.9 |
| BGR to NV12 | 12.2 | 3.4 | 0.6 |
| NV12, BT.601 to BT.709 | 6.3 | 1.6 | 0.7 |
| NV12 to 1920 × 1080 (`videoscale`) | 0.7 | 0.2 | 0.2 |

Full to limited range, median (the table's 99 % in brackets). "Loaded" is the Linux PC (8 threads) with 8 endless loops:

| Format | Windows: `videobalance` | Table | Linux: `videobalance` | Table | Loaded: `videobalance` | Table |
|---|---|---|---|---|---|---|
| NV12 | about 6 | 0.34 (0.60) | 5.7 | 1.6 (2.3) | 10.0 | 8.0 (11.2) |
| I420 | about 5 | 0.35 (0.58) | 5.7 | 1.6 (1.8) | 10.3 | 8.0 (12.0) |
| YUY2 | about 10 | 0.48 (0.79) | 8.0 | 2.2 (2.4) | 15.2 | 8.3 (13.3) |
| UYVY | about 6.5 | 0.48 (0.87) | 8.0 | 2.1 (2.3) | 15.5 | 8.2 (13.0) |

- `videobalance` is over the 4 ms limit in every format, so the table took its place (`crates/record/src/balance.rs`). The
  bytes are the same as its own in the four formats, checked by a test against the element.
- `videobalance` on Windows is by the run time of 300 frames, the program's start included; on Linux it is not.
- On a loaded PC the wait for the last thread is most of the time: with one wait per plane, NV12 took 11.6 ms and I420
  14.5, worse than `videobalance`. All planes in one wait: the table above.
- Not optimized, the table took over 100 ms a frame, and 6 real-time tests of the recorder failed: the crate is now
  optimized in debug builds too (`Cargo.toml`).

## The resampler's processor time (T032, FR-024)

Windows PC, release build, median of 15: milliseconds of one core for a second of sound. "Cubic" is the one it replaced.

| Conversion | Sinc | Cubic |
|---|---|---|
| 48 to 48 kHz, stereo | 2.9 | 0.4 |
| 48 to 44.1 kHz, stereo | 3.0 | 0.3 |
| 44.1 to 48 kHz, stereo | 2.9 | 0.6 |
| 96 to 48 kHz, stereo | 5.5 | 0.4 |
| 192 to 48 kHz, stereo | 10.9 | 0.7 |
| 192 to 44.1 kHz, stereo | 11.2 | 0.3 |
| 48 to 48 kHz, 8 channels | 2.9 | 0.7 |

- The bridge's `pull` for a 2.67 ms packet: 8 µs from 48 kHz (99 %: 10), 29 µs from 192 kHz (99 %: 36).
- The table is made once per stream, off the audio thread: 0.1 to 0.7 ms.

## The Linux half of the final checks (T053)

2026-12-28, CachyOS, KDE Plasma 6.8, RTX 3050, i3-10105, GStreamer 1.28.9, release builds of `a1adcada` and of `main`
(`f1b4f1d`). Virtual cameras (`v4l2loopback`, `vivid`) and PipeWire inputs. Scripts: `scratch/l53/`.

**Automated**: 1792 tests passed, none failed (1791 without Xvfb: the X11 test runs itself again inside it); clippy and format
clean; viewer 104. Wide screens: H.264 and HEVC 5 of 5 each from both sizes; no AV1 on this card. A live's peaks at the 15
settings: at most 1.50 (`nvh264enc`) and 1.48 (`x264enc`).

### Latency (SC-003): pass

1920 x 1080 at 60, 60 s, three runs of each build in turn, medians in ms. No frame lost, no sound gap.

| Number | Scenario | `main` | Branch |
|---|---|---|---|
| Frame ready to presented (`ready_ms`) | alone | 1.0, 1.0, 1.0 | 1.0, 1.0, 1.0 |
| | recording | 1.2, 1.3, 1.2 | 1.3, 1.25, 1.3 |
| The sound's waiting time (`wait_ms`) | both | 4.8 in all six | 4.9 in all six |

### Color (SC-006): missed by 1 level for BT.601 in files and lives, **corrected by T053a**

Eight bars of known colors, limited range, the app started on the wrong standard and changed in the menu. The worst
difference, of 255; the limit is 3.

| Bars | Wrong standard | Preview | Screenshot | Recording | Live | Preview after a restart |
|---|---|---|---|---|---|---|
| BT.601 | 30 | 1 | 1 | **4** | **4** | 1 |
| BT.709 | 32 | 1 | 1 | 1 | 1 | 1 |

- **Cause, measured without the app** (`conv.sh`): `videoconvert`, turning BT.601 into the file's BT.709 in 8 bits, always
  rounds down (50 for 50.9): 3.9 of 255. Through 16 bits (`AYUV64` in between): 1.2. 300 frames of 1080p in 0.60 s against
  0.89 s, the program's start included: about 1 ms more a frame. BT.709 input is not converted.
- The automated test allows 6 (`the_right_standard_gives_the_bars_their_true_colors_in_a_file_and_a_live`), so it did not tell.

### A live through an uneven network (SC-007): the "none after the first minute" part missed in Chrome, **corrected by T053b**

The real app at 1280 x 720, 60 fps, with sound; Chrome and Firefox with no window in a network namespace, whose delay changes at
random between 0 and 500 ms every 0.1 s (`netem`; `ping`: 6 to 505 ms, once 619; mean 305). 3 minutes. A stop is a `waiting` event of the video;
the delay is read from the camera's clock in the picture.

| Build, run | Chrome: stops, after 1 min | Firefox: stops, after 1 min |
|---|---|---|
| `main` | **29**, 18 | **44**, 31 |
| branch 1 | 3, **2** (0.5 and 1.4 s) | 3, 1 (1 ms, not visible) |
| branch 2 and 3 | 3, **1** (1.3 s) and 2, **1** (0.7 s) | 2, 0 and 2, 0 |

- At most 3 stops: met in all 6. Steady network, 45 s, one run each: no stop; delay 548 ms on `main` and 560 on the branch in Chrome, 488
  and 459 in Firefox.
- In Chrome's two late stops of run 1 data was there: the least ahead before them was about 0.1 to 0.25 s, and it stayed stopped while 0.5 to
  1.9 s were buffered. Why it waits that long is not proven. The simulation (research R11) counts playback as going on with any
  data at all, so it did not show this.
- Harsher than the simulation in one way: TCP's own waits come on top of the delay.

### Corrected: color (T053a) and stops in Chrome (T053b)

2026-12-29. The same PC and scripts, the branch with both corrections.

**Color**: a YUV input in another matrix than the file's goes through 16 bits. BT.601 is now **1 of 255** off in a recording and
in a live, as BT.709; the other columns as before. The test's limit is 3 now and it fails without the correction (4).

| Windows PC, all threads, ms a frame | 8 bits | Through `AYUV64` |
|---|---|---|
| YUY2, 1080p | 0.3 | 2.0 |
| NV12, 1080p | 0.6 | 1.6 |
| YUY2, 2160p | 2.3 | 6.0 |
| NV12, 2160p | 1.6 | 5.9 |

By run time (170 frames less 20) with other work going on: an order of size. Only frames whose matrix changes pay it.

**Stops**, the real app through the same uneven network, 3 minutes:

| Run | Chrome: stops, after 1 min | Firefox: stops, after 1 min | Delay, Chrome and Firefox |
|---|---|---|---|
| 1 | 1 (0.5 s), **0** | 1 (3 ms), 0 | 1113 and 984 ms |
| 2 | 1 (0.2 s), **0** | 1 (3 ms), 0 | 975 and 996 ms |
| 3 | 1 (0.3 s), **0** | 1 (20 ms), 0 | 1153 and 1034 ms |

Steady network, 45 s: no stop; delay 567 ms in Chrome and 469 in Firefox (560 and 459 before).

The page's player alone in Chrome and Firefox with no window, on Windows, pieces late by a drawn 0 to 0.5 s (`vary`), or with 0.2 s
more on 1 in 100 (`harsh`, invented, for TCP's own waits); `scratch/t053b/bench/many.sh`:

| Browser, network | Earlier: runs with a stop after 1 min | Now |
|---|---|---|
| Chrome, `vary` | 0 of 6 | 0 of 6 |
| Chrome, `harsh` | 4 of 6 | **0 of 6** |
| Firefox, `harsh` | not run | 0 of 3 |

- Earlier, `harsh`, the stops of one run lasted 0.06, 0.43 and 1.24 s and ended with 0.4, 0.9 and 1.6 s ahead: Chrome asks for
  twice as much each time. Cause and correction: research R11, "As built (T053b)".
- The seek in place did not come in any run above. Brought about with a delay that grows in steps: the third stop went from 2.1 to 1.4 s, playing
  10 ms after the seek.

### By hand

| Row | Check | Result |
|---|---|---|
| 8 | `vivid` with an HDMI input | listed, 17 sizes, opens by itself at 1920 x 1080; 60 a second; recorded, 0 of 318 lost |
| 9 | started with the system and no panel | real Plasma, its panel stopped: no window in 13 s, the icon comes with the panel and after its restart. On buses of its own: panel at 4 s, no window; none, window at 10 s; at 20 s, window, then the icon |
| 10 | no portal | `zenity`; without it `kdialog`; without both, the text. With the real portal, KDE's dialog, and its cancel |
| 11 | PipeWire with no sound | **PipeWire required** in the menu and Record; the text goes when an output comes. Stream's panel was not seen this time (T036 saw it) |
| 12 | the live through a slowed network | above; the phone is the maintainer's |
| 13 | new texts | seen in the app, Portuguese dark and English light: the reduced size (panels, both notices), **VPN/CGNAT** (a simulated router), PipeWire, the estimate's line. In Portuguese only: Color standard's menu and its lock by a live, no global shortcuts, no folder picker. Not brought about: the overload notice, **No UPnP** on IPv6 (this PC has none), the tags' tooltips |
| 14 | earlier checks | as before: camera blocked and allowed, PipeWire stopped and restarted 3 times with no silent block after, input and output gone and back, no pair, Reconnecting, tray, second start, both encoders with sound, live with password and tab handover. KDE lists the display hold only while the app runs |

- In Plasma `kded6` answers for the tray also with no panel, so there the 10 s wait never runs out: a session with no panel at all keeps the
  app hidden until it is started again.
- The Linux PC was left as found: modules unloaded, services running, test files removed.

## The Windows half without the maintainer (T054)

2026-12-29, Windows 11 (build 26300), RTX 5070 Ti and the AMD card, GStreamer 1.28.8, code of `635de1a3`. Scripts:
`scratch/k-check3.sh`, `scratch/t054-hw.sh`; logs `scratch/t054-*.log`.

| Check | Result |
|---|---|
| Format, clippy, release build | clean |
| `cargo test --workspace` | 1813 passed, none failed, 18 ignored |
| Viewer | 109 passed; `dist` is what the source compiles to |
| SC-001, 5 of 5 tries from each size, encoder, memory and use | 180 of 180: H.264 120, HEVC 40, AV1 20 |
| SC-004, the roadmap's test, 8 at once | 50 of 50 |
| FR-007, the most in any 1 s at the 15 settings (limit 1.5) | `nvh264enc` 1.49, `x264enc` 1.47, `d3d12h264device1enc` 1.10, `amfh264enc` 1.04 |
| The other tests that need a GPU or the system's cameras | 10 of 10 |

- Left for T055: SC-004's 50 real recordings on a loaded PC, since they capture the screen; the live of a wide screen in the browsers.
- Ignored tests not run: the public STUN servers', the app capture's (plays a tone), the time of a 2160p frame, and the one that writes test data.

## The Windows half in the foreground (T055)

2026-12-29, the same PC and code as T054, the maintainer away. The card with a PS5's still menu; sound on `Voicemeeter VAIO3 Input`.
Scripts: `scratch/f55/`. Not done yet, for the maintainer: the phone, the colors on the card by eye, the sound by ear.

### Latency (SC-003): pass

60 s, three runs of each build in turn, medians in ms (`lat.py`).

| Number | Scenario | `main` | Branch |
|---|---|---|---|
| Frame ready to presented (`ready_ms`) | alone | 0.7, 0.7, 0.7 | 0.7, 0.7, 0.7 |
| | recording | 0.8, 0.8, 0.8 | 0.9, 0.9, 0.9 |
| The sound's waiting time (`wait_ms`) | alone | 9.3, 10.1, 9.6 | 9.55, 10.05, 10.3 |
| | recording | 10.1, 8.95, 10.1 | 10.3, 9.5, 10.3 |

One frame of 36,720 not presented, on `main`; no sound gap. The console was silent: the sound's path ran, with nothing to hear.

### Color (SC-006): pass

Bars of known colors through OBS's camera (1280 x 720 NV12, limited), the app started on the wrong standard and changed in the
menu (`color.py`). The worst difference, of 255; the limit is 3.

| Bars | Wrong standard | Preview | Screenshot | Recording | Live | Preview after a restart |
|---|---|---|---|---|---|---|
| BT.601 | 30 | 1 | 1 | 1.2 | 1.2 | 1 |
| BT.709 | 32 | 1 | 1 | 1 | 1 | 1 |

### A live through an uneven network (SC-007): pass

One live, 1280 x 720 at 60 with sound, 3 minutes, six browsers with no window side by side, each behind a line of its own on this
PC whose delay is drawn again between 0 and 500 ms every 0.1 s (`netrun.py`, `proxy.mjs`).

| Browser | Stops, after 1 min | Delay |
|---|---|---|
| Chrome, two | 1 (0.10 s), **0**; 1 (0.19 s), **0** | 1009 and 1126 ms |
| Firefox, two | 1 (2 ms), **0**; 1 (60 ms), **0** | 1011 and 1032 ms |
| Steady line, 45 s, Chrome and Firefox | 0 and 0 | 597 and 500 ms |

The script started the live before the encoders' check had ended, so it was made with `x264enc`. `main` was not run here (Linux half).

### By hand

| Row | Check | Result |
|---|---|---|
| 2 | 50 recordings of a screen, 32 busy processes (SC-004) | **50 of 50** with the picture in the first frame; no start given up |
| 5 | OBS's camera; Camera (NVIDIA Broadcast), its program closed | both open by themselves, record and go live; NVIDIA's at 640 x 360, its size then |
| 6 | Color standard | above; kept after a restart. On the card by eye: the maintainer |
| 7 | overload | one notice at 10 s ("Encoder overloaded: frames lost"), 224 of 1459 lost told in the log |
| 12 | wide source (5120 x 1440 at 30, OBS's camera) | recorded and streamed at 4096 x 1152; plays in Chrome and Firefox |
| 13 | new texts | the reduced size in both panels and both notices, Portuguese dark and English light (Stream's panel in English only); in Portuguese only: Color standard, its locks, the overload, the estimate's line |
| 14 | earlier checks | password, second tab and back; four changes of the output's rate, back in about 1 s each; System's sound right with all three H.264 makers (440 Hz tone); tray, second start, preview hidden and shown |

- **T030's locks**: Record's Color standard on a second device is free, locked during its live ("In use by the live") and free again
  with the panel open; the toolbar's Color range is locked while the device records.
- **T031**: the card in Auto went from Limited to Full once, 1 s after the picture came.
- **Overload is hard to bring about**: AMD's encoder beside 4 and 14 others at 2160p lost 0 and 18 frames, under the limit of the notice. It
  came with `x264enc`, a moving noise picture and the app held to one processor.
- **The wide live's stops at the start came from the measuring**: Chrome had stopped twice in the first 6 s (0.58 and 0.45 s), and again in a
  normal window (0.48 and 0.45 s, delay 1.7 s; none and 0.5 s at 1280 x 720 at 60). The script read the picture's clock 24 times
  every 0.2 s, on the page's own thread. The same page fed a 4096 x 1152 at 30 file at a steady pace (`scratch/wide55/`), no window:

  | 4096 x 1152 at 30 | Without the reading | With it |
  |---|---|---|
  | Chrome, 4 runs | **0 stops in each** | 1, 7, 4 and 2 stops |
  | Firefox, 1 run | 1, of 0.03 s, at the start | 5, up to 0.24 s |

  The app's part was steady in the live itself: 50 pieces each 5 s, none waiting, no frame lost. Not run: the app's own wide live watched
  without the reading, so its true delay is not known.
- **Found, older than this spec**: Windows' UI Automation sees the app's window and none of its controls, though the interface gives them
  names. Screen readers would find nothing.
- **Not brought about**: **VPN/CGNAT** and **No UPnP** on Windows (the first seen on Linux), the 60 FPS limit (Windows 11 23H2 and earlier).
- Left as found: the output's format, no test program running, recordings deleted.

### The maintainer's part (2026-12-29): pass

The card with a PS5 game, 1920 x 1080 at 60, sound on `Voicemeeter VAIO3 Input`, a live on the local network.

| Check | Result |
|---|---|
| The phone (row 12) | plays, with sound |
| Color standard on the card (row 6) | no difference seen in a scene of soft colors; a very slight one in the reds in a more colorful picture. As expected: of the first scene's screenshot, half the pixels would change by at most 1 of 255 and 0.2% by more than 10 (computed) |
| The game's sound (T032, T034) | right |
| The screenshot's sound | right |

## After the last independent reading (T058, 2026-12-29)

What was built after T052's review (T053a, T053b) was compared with its sources again; findings and corrections: research R11, "After an
independent reading". The page's player in browsers with no window, 3 minutes each, side by side, pieces as in "Corrected" above:

| Browser, network | Runs with a stop after 1 min |
|---|---|
| Chrome, `vary` | 0 of 4 |
| Chrome, `harsh` | 0 of 6 |
| Firefox, `vary` | 0 of 2 |

At most 2 stops a run. The way out of a stall that outlives its seek did not come in any of them: tested in simulation only.
Tests: Windows 1814, Linux 1794, viewer 111, none failed. The real app and the latency were not measured again: only the page changed.

### GStreamer older than 1.28, found by the pull request's checks

The checks' Ubuntu 24.04 has GStreamer 1.24.2. There every recording's and live's bus thread panicked at its end, or after 1 s, and `Finished`
never came: FR-008's count read `appsrc`'s `in` and `dropped`, which exist since 1.28 (**source**: 1.28.0, `gstappsrc.c:612` and `633`). The PCs
used until then have 1.28. Now the app counts by itself (`Queue` in `crates/record/src/feeder.rs`), the same with every version.

**Measured** in an Ubuntu 24.04 under WSL with the checks' packages: 26 tests failed before (some from that system's limit of open files),
none of 1794 now. Also there: a file by `openh264enc` has all 90 frames (`ffprobe`) and a duration one frame short, so players may leave the last
one out; `x264enc`'s is right, and so is `openh264enc`'s with GStreamer 1.28.

## Every requirement (T056, 2026-12-29)

Tests are named by their file. "Hand" is a row of quickstart part 3, above. "Here only": on the maintainer's two PCs, not on the
hardware or system the requirement is about; those are under "Not tried on real hardware".

| Requirement | Covered by |
|---|---|
| FR-001, FR-002 | `record/src/{encoders,fit}.rs`, `record/tests/pipeline.rs`; "The wide screens"; hand 12 |
| FR-002a | `recording/logic.rs`, `live/logic.rs`, both `logic/panel.rs`; hand 13 |
| FR-003 | `record/src/encoders.rs`, `linux/cards.rs`; "Encoders of the maintainer's PC". Intel: simulated names only |
| FR-004 | `windows/{cards,gpu_capture}.rs`, `services/screens.rs`, `render/gpu.rs`; "The two graphics cards"; SC-002 |
| FR-005 | `services/screens.rs`, `screen_source/io/sessions.rs`: simulated sessions only |
| FR-005a | `services/screens.rs`, `screen_source/{logic/tests,io/sessions}.rs`, `recording/logic.rs`, `live/logic.rs`: simulated only; the card and the notice were never seen in the app |
| FR-006 | `record/src/pipeline.rs`, `record/tests/pipeline.rs`. AMD here only; Intel not tried |
| FR-007 | `record/src/encoders.rs`; "A live's peaks", T053 and T054. OpenH264 passes the limit, an accepted exception. Intel and VA not tried |
| FR-008 | `record/src/{overload,pipeline}.rs`, `recording/logic.rs`, `live/logic.rs`; hand 7 |
| FR-009 | `capture/src/screen.rs`; SC-004 |
| FR-010 | `windows/hdr.rs`, `render/gpu.rs`; "HDR", on a virtual screen, in recordings. **Not met before Windows 11 24H2**, accepted |
| FR-011 | `capture/src/{device,monitor}.rs`, `windows/filter.rs`, `preview/logic/machine.rs`, `live/logic.rs`; "Cameras of the older Windows interface"; hand 5. Programs' cameras only, no card |
| FR-012 | `capture/src/mode.rs`; hand 8 |
| FR-013 | `settings/src/model.rs`, `capture/tests/pipeline.rs`, `record/tests/pipeline.rs`, `recording/logic/panel.rs`; SC-006; hand 6 |
| FR-014 | `capture/src/analysis.rs`, `capture/tests/pipeline.rs`; T055 (the card in Auto) |
| FR-015 | `capture/src/{session,screen}.rs`, `record/src/{pipeline,balance}.rs`; "Conversions on several threads"; SC-003 |
| FR-016, FR-017 | `viewer/test/{edge,append}.test.js`; SC-007. A full memory: made by a test page in Chrome and Firefox, not by a real device |
| FR-018 to FR-020 | `live/tests/upnp.rs`, `live/router.rs`, `platform/src/net.rs`, `access/logic.rs`: simulated routers only |
| FR-021 | `access/logic.rs`, `live/src/links.rs`; hand 13 (Linux, a simulated router and a real lookup) |
| FR-022 | `live/src/links.rs`, `live/router.rs`, `access/logic.rs`: simulated only; the tag was looked at off screen |
| FR-023 | `audio/src/{layout,bridge,follower}.rs`, `windows/audio/format.rs`, `linux/{pipewire,apps}.rs`. A 5.1 program on Linux; no device with surround |
| FR-024 | `audio/src/resample.rs`, `audio/tests/drift.rs`; "The resampler's processor time"; by ear, T055 |
| FR-025 | `windows/audio/loopback.rs`, both `logic/panel.rs`: simulated only. That a recording goes on with the others was read in the code |
| FR-026 | `preview_audio/logic/controller.rs`, both `logic/panel.rs`; hand 11. A recording or a live there was not made |
| FR-027, FR-028 | dropped |
| FR-029 | `platform/tests/{tray,display_hold}.rs`, `linux/files.rs`, `window/logic/tests.rs`, `tray/logic.rs`; hand 9 and 10. KDE here only |
| FR-030 | `app/tests/i18n.rs`; hand 13. Never seen in the running app: the ~60 FPS texts, **No UPnP** on IPv6, the old Windows text, the tags' tooltips |
| FR-031 | hand 13; a fixed text, with no test of its own |
| FR-032 | "Tests without their fix" and "Not tried on real hardware", below |

| Criterion | Result |
|---|---|
| SC-001 | pass for the sizes: 180 of 180 on Windows, 30 of 30 on Linux. **Safari not tried**, to be told in the pull request (maintainer, 2026-12-29); the wide live played in Chrome and Firefox only |
| SC-002 | pass: 0 lost with each encoder on each screen, AMD's after T021a (T056 for NVIDIA's screen), one run of 60 s each. AMD's losses before it came and went and their cause is not proven, so they may come back; the app then tells of them (FR-008) |
| SC-003 | pass on both systems: the medians differ by at most 0.5 ms (T053, T055). Linux with a virtual camera and input |
| SC-004 | pass: 50 of 50 recordings (T055), 50 of 50 runs of the test (T054) |
| SC-005 | pass: OBS's and NVIDIA's cameras, and `vivid` |
| SC-006 | pass on both systems, after T053a |
| SC-007 | pass on both systems, after T053b, on simulated delays |
| SC-008 | pass, simulated routers |
| SC-009 | pass, in tests |
| SC-010 | pass, simulated services; hand 9 to 11 on the Linux PC |
| SC-011 | pass: Windows 1814 tests, Linux 1794, viewer 111, none failed; hand 14 on both systems |

### Tests without their fix

Most tasks had no such run written down. In a copy of the code, one fault at a time was put in, 56 on Windows and one on Linux
(the tray), over FR-001 to FR-026, FR-029, FR-030 and T051b's fixes, each followed by the tests that should catch it:
`scratch/t056-mut.py`, `scratch/t056-lin.sh`. The faults put in earlier are in research R10 and in the history of T031, T041 and T052.

- **One was not caught**: a recording that ignores the positions a device gives for its channels. The preview's test had the same hole. Both
  (`surround_is_recorded_on_its_side`, `surround_plays_on_its_side`) now use channels out of their usual order too, and fail with the
  fault. Tests only, the app was right; folded into T034's commit.
- The test of the levels takes the −3 dB from the code itself, so a wrong value there would pass. The value is the standard's (research R9).
- **With no test that fails**: T021b's look at a window's screen with each picture (seen on a virtual HDR screen) and FR-031's text.

### Not tried on real hardware

Simulated, or only read in the sources; none of it is reported as working.

| What | Requirement | If it is wrong |
|---|---|---|
| Intel encoders: low-power, D3D12 frames, and the limit on each frame of a live | FR-003, FR-006, FR-007 | the encoder is left out, or a live passes its bitrate or looks worse in motion |
| VA encoders (AMD and Intel on Linux) | FR-003, FR-007 | the same |
| AMD's own cards: only the graphics inside the processor were tried; its AV1 | FR-003, FR-007 | frames lost, or the encoder is left out |
| A laptop with two graphics cards | FR-004, FR-005 | a screen captured slowly or not at all |
| A real start failure of a screen capture | FR-005 | the screen is told as missing |
| A real ultrawide screen | FR-002 | the sizes were made from simulated pictures and a virtual camera |
| A real HDR monitor; a live of an HDR screen | FR-010 | wrong brightness |
| Windows before 11 24H2: the ~60 FPS limit and its texts, HDR, the other way to capture | FR-005, FR-005a, FR-010 | known: HDR highlights cut and windows too bright; the rest not seen |
| Windows before 10 version 2004, and the error codes it answers | FR-025 | silent sound with no reason shown |
| Another capture card; one of the older interface with a driver of its own (`@device:pnp:`); a device in both interfaces | FR-011, FR-013 | listed twice, or paired with its sound only by name |
| A console or card that sends surround | FR-023 | a channel on the wrong side |
| Any real router: none answers UPnP on the maintainer's network. Two routers, 718 and 402 answers, a PC that changes address | FR-018 to FR-020 | **Port closed** on a link that could work, or an opening left until its lease ends |
| A real CGNAT, a VPN, a network with IPv6 | FR-021, FR-022 | a tag missing or shown for nothing |
| Safari, and a device whose video memory fills up | FR-016, FR-017 | stops, or the stream loaded again |
| A friend's real uneven network: the delays were simulated, the phone was on the local network | FR-016 | more stops |
| GNOME, Xfce, MATE, Cinnamon, Sway, Hyprland and X11 window managers; zenity 3 | FR-029, FR-030 | the screens turn off, no icon, or a reason missing |

Known limits, not faults of a test: on Sway nothing keeps the screens on while the app is in the tray (T052); in Plasma the 10 s wait for a
panel never runs out (T053).
