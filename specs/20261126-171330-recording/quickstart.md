# Quickstart: Recording

How to check the feature end to end. Hardware: the ezcap card with the PS5 and the C920, on the
Windows PC (RTX 5070 Ti + AMD iGPU, 5 monitors) and on the CachyOS PC (RTX 3050, KDE Plasma
Wayland). On CachyOS the agent runs builds, recordings and file checks over SSH; the maintainer
only looks. Batch the ezcap checks per PC before moving it.

## Build and unit tests

```sh
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Unit tests cover: the recording state machine, the source hub, the follower (drift and jitter),
the bitrate table and estimate, file names, the encoder order rule, the settings rules, the
shared-key hotkey dispatch. Pipeline tests (`crates/record/tests`) record test sources to a temp
file with the software encoder and check tracks, titles, duration and the killed-file case.

## Probes (first tasks; research P1–P5)

| # | Where | What | Pass |
|---|---|---|---|
| P1 | Windows | WGC screen and window capture with `show-border=false` from an unpackaged exe | no yellow border |
| P2 | Windows | `d3d12convert` → each encoder without download | which encoders need `d3d12download` |
| P3 | Windows | minimize a captured window | the element's behavior (stall or error) |
| P4 | Windows | process loopback include per app: 2 output devices, 30 streams, Chrome | captured on both outputs, < 2% CPU, Chrome whole |
| P5 | CachyOS | virtual sink + links for System; app pause/resume | links kept, joins in < 100 ms, WirePlumber leaves streams alone |
| P6 | Windows | track titles in an editor; the killed and the stopped file in VLC, the system player, a browser | titles in the file; killed plays to the end; stopped seeks with sound |

## Manual checks (acceptance)

| # | Steps | Expected |
|---|---|---|
| 1 | ezcap previewing; click the dock's Record (or Ctrl+Shift+F10) | Panel on Source → Devices, ezcap checked with **Preview**; Audio: System only the first time; the card's audio added with **+ Add** → Inputs stays after a restart and after choosing another source (US1 #1, US3 #7) |
| 2 | **Start**; play 10 min; open the panel; Ctrl+Shift+F10; then with the window in the tray Ctrl+Shift+F10 twice | Starts within 1 s and the panel closes by itself; the start and stop sounds; footer red dot, time, size; dock red; recording bubble (REC tag, time and size; its menu switches to time or size); tray icon and taskbar badge; Mode and Color range locked "In use by the recording"; recording ends within 2 s and "Recording saved" follows the copy into a plain MP4 (no `.part` file left), **Show** opens the folder on the file; the file seeks with sound in VLC, the system player and a browser; from the tray the hotkey records without showing the window, and with the folder made unwritable it leaves the window as it is and the notice (a system notification without focus) says why with **Settings**, which opens the window on the Folders category with the Recordings row lit until the pointer passes over it; with no source **Choose source** opens the Record panel with the Devices list lit; no sound for a refused start (US1 #2–#4, #7, US5 #1, #2, #4, FR-035b) |
| 3 | Kill the app (Task Manager / `kill -9`) mid-recording, 10 times | Each file plays up to within 2 s of the kill in VLC, the system player and a browser (SC-004) |
| 4 | Full-range test image from the PC's HDMI into the card; record; compare with the preview | Same black and white levels in VLC and a browser (SC-009) |
| 5 | Windows: Screens, then Windows tab with 5 screens and 20 windows | Cards in < 0.5 s, images in 1 s, names by model ("27G2G4"), minimized windows with their icon (US2 #1, SC-008) |
| 6 | Record a browser window: cover it, resize it, minimize, restore, close | Whole window under others; resized fits with bars; last frame while minimized, "Window minimized" in View in preview; close ends with "Window closed" (US2 #2–#7, SC-007) |
| 7 | Record a 1080p screen at 60 FPS playing a 60 fps video for 30 min; turn the monitor off and on mid-way | ≥ 99.5% frames; last frame held while off, resumes; notice "Source missing for …" (SC-002, FR-013a) |
| 6a | Windows tab: record a window with **Title bar** off, then on; restart | Off: content only; on: title bar and frame recorded; the switch is remembered (US2 #9) |
| 8 | CachyOS: Screen or window → Choose; record; record again; stop sharing from KDE's indicator | Picker the first time, not the second; ending with "Sharing stopped" (US2 #8) |
| 9 | Spotify playing, Discord in a call and switched off in Choose apps, microphone added; record; open in an editor | Track 1 mix, 2 System (Spotify, no Discord), 3 card, 4 microphone, each named; Windows system sounds absent (research R10) (US3, SC-006) |
| 10 | Add Spotify as its own source; Choose apps | Spotify **Own track**, switch disabled; Spotify only in its track and the mix (SC-006) |
| 11 | Move a volume while recording | Heard in the file within 200 ms; everything else locked (US3 #4) |
| 12 | Quality: device not in preview, preview's device, a screen; Codec list; Bitrate 8 Mbps | Mode menu as the toolbar's; locks with "In use by the preview"; Resolution/FPS for screens; codecs tagged NVIDIA (HEVC, AV1 on Windows); estimate updates (US4) |
| 13 | 10 min of game (or a gameplay video on the PS5), automatic bitrate; the long block's recording | Size within ±15% of the estimate (SC-005) |
| 14 | Force software (`CAPTURAX_ENCODER=software`), record 1080p30 | Works; Codec lists only H.264 Software (SC-010) |
| 15 | Set Recording screenshot to Ctrl+Shift+F8 (shared); press while recording and while not | Two PNGs while recording, one when not (US5 #5, #6) |
| 16 | Tray: Record, then Stop recording; window minimized and in the tray | Panel opens on the main window; badge while minimized (US5 #3, #4) |
| 17 | Below 1 GB free (a small USB stick as the folder); fill it while recording | Start refused with the notice; mid-way: stops, file valid, "Disk full" |
| 18 | 640 × 360, both themes, both languages | Compact panel usable, every new text translated |

## Latency (SC-001) and sync (SC-003)

Windows and CachyOS, ezcap at 1080p60, 5 min each, windowed and fullscreen. The agent scripts the
runs (hotkeys, F11, timers) and batches them into one **long block** per system, since they hold
the PC (maintainer, 2026-12-04): 5 min windowed and 5 min fullscreen without recording, then one
10-minute recording (5 min windowed, F11, 5 min fullscreen) that also gives SC-005's file; the PS5
plays a gameplay video, so nobody needs to play:

```sh
capturax --stats                     # baseline, no recording
capturax --stats                     # recording the ezcap, 1080p60 H.264 auto, System + card audio
```

Compare `[loop]` median and p95 of `ready_ms` and dropped frames (`tools/latency/analyze.py`);
check `[record]` `tapdrop=0`. Windows also while recording a 1440p screen. Glass-to-glass once
with a recording running (spec #3's method). SC-003: `tools/latency/make_sync_video.py`'s flash
and beep through the card, recorded 60 min; measure the offset at the start and the end.
Results in `measurements/latency.md` and `measurements/acceptance.md`.
