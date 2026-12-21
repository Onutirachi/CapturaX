# Acceptance (quickstart manual checks; T033)

## Summary (T069), 2026-12-09

Windows: Windows 11, RTX 5070 Ti, the ezcap with the PS5 or the CachyOS PC's HDMI. Linux:
CachyOS, KDE Plasma 6 Wayland, RTX 3050, the ezcap from the PC's own HDMI. Details below and in
[latency.md](latency.md).

| Criterion | Windows | Linux |
|---|---|---|
| SC-001 preview with a recording | Pass: +0.1 ms median, +0.1/+0.2 ms p95, no replaced frames (windowed, fullscreen, a screen); glass to glass +0.6 ms (29.6 against 29.0 ms) | Pass: +0.1 ms median, +0.7/+0.8 ms p95, no replaced frames; glass to glass not measured, not needed (maintainer) |
| SC-002 frames, 30 min | Pass: the ezcap 99.94 % (60 min), a 1080p60 screen 100 % | Pass: the ezcap 99.99 % (62 min), a 1080p60 screen (the portal) 99.99 % (30 min) |
| SC-003 A/V sync | Pass: drift −0.4 ms in 60 min; start −19.1, −19.5, −20.1 ms over three app starts on one playback of the source; the card's own sound lands per open at one of two offsets ≈ 50 ms apart in any capture through WASAPI (not compensated, maintainer) | Pass after the fix: +39 to +42 ms against the source's +27.4 ms; drift −6.2 ms in 62 min |
| SC-004 kills and Stop | Pass: 10 of 10, at most 1.02 s lost; Stop's copy 7.0 s for 5.8 GB, plays and seeks in four players | Pass: 10 of 10, at most 0.94 s lost; mpv, Haruna, Firefox (Firefox shows "corrupted" at the cut end, accepted) |
| SC-005 size | Pass: +4.2 % | Pass: +5.3 % |
| SC-006 app sound | Pass: 10 of 10 each; volume in the file −35 to −7 ms after the call | Pass: 10 of 10 each; volume 0.8–4.6 ms |
| SC-007 windows | Pass (one run and T041's checks; the ten tries waived by the maintainer) | Not applicable (the portal) |
| SC-008 Source tab | Pass: lists in 0.3 and 12 ms, images 216–270 ms (5 screens, 14–20 windows) | The portal's card and its restore (T042, check 8): pass |
| SC-009 levels | Pass: within 3 levels | Pass: within 3 levels |
| SC-010 software encoder | Pass: x264 1080p30, 60.8 s | Pass: x264 1080p30, 1942 frames in 64.8 s, none repeated |
| SC-011 the maintainer's acceptance | Accepted against User Stories 1 to 5 (maintainer, 2026-12-09) | Accepted against User Stories 1 to 5 (maintainer, 2026-12-09) |

Open: a `wasapi2sink` app
not captured on Windows (open question below). Linux glass to glass not measured, not needed (maintainer, 2026-12-09). Found outside
this spec: the ezcap's 1080p30 is upside down on Linux (flip buttons, a future idea).

## Windows (RTX 5070 Ti, Windows 11), 2026-12-03

The ezcap at 1080p60 with the PS5, release build. The agent ran the app, the hotkey and the
kills; the maintainer looked at the files in the players.

### Found: thousands of sample descriptions in the plain MP4 (fixed)

The GTA session's file (60 min, see latency.md) was refused by ffmpeg ("invalid STSD entries
7215"); the maintainer saw it play in the Windows Media Player app, flash black on seeking in
VLC and not play at all in Edge and Chrome. Every recording with motion since 2026-12-02 had
about two identical `avc1` entries a second. Cause: `qtdemux` guesses each fragment's frame rate
from its frames' durations; the card's 59.94 fps with jittered times makes it switch between
`0/1` and `60000/1001`, and `mp4mux` writes a sample description for each caps change. The tests
pushed exact times at 60 fps, so it never showed. Fix: the copy gives every video caps event
`framerate=0/1` (`one_frame_rate` in crates/record/src/pipeline.rs), with the test
`a_jittered_59_94_capture_copies_with_one_sample_description` (16 descriptions without the fix,
1 with it). A minute recorded after the fix has one description and plays and seeks in VLC, the
Media Player app, Edge and Chrome (maintainer).

Noted, not fixed: with jittered times the copy has one frame less than the recording (599 of
600 in the test); the real 16 s file kept all 960.

### Check 3: 10 kills (SC-004)

The app started with `--stats`, the Record hotkey 7 s later, `Stop-Process -Force` 15–52 s
after it. Elapsed is from the recording's start in the log to the kill.

| # | Elapsed | File | Lost | Frames (ffmpeg decoded) |
|---|---|---|---|---|
| 1 | 17.04 s | 16.02 s | 1.02 s | 960 |
| 2 | 23.03 s | 22.01 s | 1.02 s | 1319 |
| 3 | 31.02 s | 30.05 s | 0.98 s | 1800 |
| 4 | 41.03 s | 40.04 s | 0.99 s | 2400 |
| 5 | 19.03 s | 18.02 s | 1.02 s | 1080 |
| 6 | 52.03 s | 51.07 s | 0.96 s | 3060 |
| 7 | 27.03 s | 26.04 s | 0.98 s | 1560 |
| 8 | 36.03 s | 35.05 s | 0.97 s | 2100 |
| 9 | 15.02 s | 14.01 s | 1.01 s | 840 |
| 10 | 45.03 s | 44.05 s | 0.98 s | 2640 |

Every file decodes to its last frame with no error; at most 1.02 s is lost (one fragment), 10 of
10 within 2 s. Files 6 and 10 play to the end in VLC, the Media Player app, Edge and Chrome
(maintainer); seeking works in Edge and Chrome but not in VLC nor the Media Player app (a killed
file is fragmented and has no index). SC-004 asks a killed file to play, and only a stopped one to
seek: pass.

### Stop (SC-004, second half)

The 60-minute recording finished at the hotkey at once, the copy took 7.0 s for 5.8 GB, then
"Recording saved"; no part file left. The 1-minute file after the fix: copied in 113 ms, plays
and seeks in the four players.

### Checks 1 and 2, FR-013a with the C920 (second session)

The maintainer switched the toolbar to the C920 (1920x1080 NV12, 24 fps as it delivers) and went
through checks 1 and 2: the panel on Source → Devices with the C920 checked and tagged
**Preview**, the card's input still in the Audio list; **Start**: the start sound, the panel
closed by itself, the footer's dot, time and size, the dock red, the REC bubble switching
between its displays, Mode and Color range locked "In use by the recording"; the hotkey stopped
it with the stop sound, "Recording saved" and **Show** opening the folder on the file. All as
expected (maintainer).

FR-013a: the C920 unplugged mid-recording (18:19:25.8 UTC, `missing: Gone`) and plugged back
(18:19:45.2, `back`, the session reopened in 440 ms). The file: 64.8 s, 1541 frames decoded to
the end with no error, the last frame held while the camera was gone; the saved notice counted
19.4 s missing. Pass.

### Check 4: levels (SC-009), the CachyOS PC's HDMI

A full-range image (`target/t033/levels.py make`: gray patches 0, 2, 4, 8, 12, 16, 20, 32 … 235,
240, 245, 250, 253, 255 and colour bars) fullscreen in `mpv` on the CachyOS PC (RGB full) into
the ezcap; Color range Auto. A screenshot of the preview (Ctrl+Shift+F8) and a 12 s recording;
each patch's mean measured in both (the file decoded to full-range RGB by ffmpeg).

| Drawn | Preview | File |
|---|---|---|
| 0 | 0, 0, 0 | 0, 0, 0 |
| 4 | 2, 4, 4 | 1, 3, 3 |
| 16 | 14, 17, 15 | 14, 16, 15 |
| 235 | 233, 236, 234 | 233, 235, 232 |
| 255 | 253, 255, 255 | 253, 255, 255 |
| red 255,0,0 | 254, 0, 0 | 253, 0, 0 |

Every near-black and near-white step stays distinct in both, black at 0, white at 255; the file is
within 3 levels of the preview (4:2:0 H.264). Pass.

### Recording bubble: REC only (added)

Decision (maintainer, 2026-12-03): a fourth display, **REC only** (pt-BR "Só REC",
`overlay.recording = "rec"`), the tag alone. Checked by hand: the bubble shrinks to the tag, back
to time and size at its width, kept across a restart, pt-BR.


## Windows, screens and windows (T044), 2026-12-04

Release build at 4604268 (then with the fix below), `capturax --stats`, the ezcap previewing on
the AOC. The maintainer used the panel; the agent pressed the Record key, timed the runs and
checked the files (ffmpeg decode, sample counts, frames extracted at the events in the log).

### Check 5: the Screens and Windows tabs (SC-008)

5 screens (C24FG7x, 27G2G4, Philips 221EL, S2-TEK TV, ARZOPA) and 14 to 20 windows. The lists
are read in 0.3 ms (screens) and 12 ms (windows) (`capture_list` example); T035 measured the
first images at 216–270 ms. The maintainer: cards and images at once, names by model, minimized
windows with their icon. Pass.

### Check 6: a window (SC-007)

Chrome (1100x660 at 144 Hz, title bar on): covered, resized through six sizes (960x511 to
maximized), minimized 4.3 s, restored, closed. The file has every frame (5054 in 35.1 s); the
picture is whole under the other window (maintainer), each size fitted with bars and no
distortion, the cursor drawn, no border; the minimized stretch holds the last frame, and
**View in preview** said "Window minimized" (maintainer); the close ended the recording with
"Window closed" 113 ms later (a system notification, the app not focused). The opening size
(1098) was corrected to the window's real 1100 on the first `Playing`. Pass.

Decision (maintainer, 2026-12-04): SC-007's ten tries each are waived; this run and T041's
checks are the evidence.

### Check 6a: Title bar

Recorded off and on on a fullscreen Chrome window (no title bar to see either way); the switch
was checked with a framed window in T041 and is saved (`recording.title_bar`). Many of the
maintainer's apps draw their own title bar. Accepted by the maintainer.

### Check 7: a screen that leaves and comes back (FR-013a)

- The Philips by DDC/CI standby (VCP 0xD6 = 4 for 60 s): Windows keeps the screen, the capture
  goes on, nothing missing. The Philips and the ARZOPA have no power button.
- The Samsung C24FG7x (1920x1080 at 144 Hz) switched off at its button for 30 s, first run:
  "missing" logged 25 s in, the last frame repeated; the screen listed again 31 s later and
  the reopen **failed** ("Failed to prepare capture object": a monitor just switched on is listed
  before it can be captured); the app never tried again, so the file held the last frame to the
  end (66.9 s missing).
- Fix (folded into the commit that records screens): a reopen that fails while the screen is
  missing closes that session and tries again at the next poll (1 s). Second run: the first
  reopen failed the same way, the next one 1.1 s later played, "back" logged; the file holds
  the last frame 33 s and then shows the screen again (13 140 frames in 91.5 s); the saved
  notice counted 35.8 s missing. Pass.
- The held frame is black: Windows sends black frames for about 0.4 s before it removes the
  screen (black from 24.89 s, "missing" at 25.27 s), so the last frame the source gave is black.
  As the source gives it; not changed.

### HDR

No HDR screen here: not checked.

## Windows, per-app sound (T055), 2026-12-05

Release build at 50f8abe plus one scratch log line (`[t055] volume source v at_ms` in
`Recorder::set_volume`, patch kept in `target/t055/`, not committed), with its own settings
file. Run by the agent alone (maintainer away, authorized): the Record key, the media
Play/Pause key and the mouse sent by scripts, the panel read from screenshots. The ezcap's
source was the CachyOS PC's HDMI playing 25 min of the GTA V footage recorded in T033 (mpv,
sound on its HDMI output). Microphone: the C920's (room noise). Tracks and titles read with
`gst-discoverer-1.0`, levels per track with ffmpeg (`target/t055/tracks.py`: RMS, peak, and how
far a 7.3 kHz tone stands above its neighbours). Discord was open but silent (no call): the
excluded app was a 7.3 kHz tone instead.

### Check 9: tracks and an excluded app (SC-006, ten tries)

Settings: System on with `discord` and `powershell` switched off, then the card's input and
the C920's microphone. A PowerShell process played the tone (−17 dBFS once recorded; check
11 recorded it at 186 dB over its neighbours). Each of the 10 recordings ran 20 s: Spotify
playing, paused at 8 s by the media key, two Windows system sounds (`MessageBeep`) at 11 s and
13 s, stopped at 20 s.

- Every file: 4 tracks titled `Mix`, `System`, `HDMI (ezcap Live GAMER ULTRA)`,
  `Microfone (HD Pro Webcam C920)`, in that order.
- System: Spotify at −22 dBFS (1–7 s); **digital silence** (−140 dB) from 9 s to 19 s in all 10:
  no tone, no system sounds. The tone is in no track (at most 10 dB over its neighbours, the
  music's own spectrum; recorded it stands at 186 dB). Card −26 to −63 dB (the game's sound),
  microphone −26 dB (room noise) throughout. Pass.
- First attempt, discarded: the tone played by `gst-launch-1.0 audiotestsrc ! wasapi2sink`
  was in no track **even when not excluded** (see the open question below), so it proved
  nothing; the run was repeated with the PowerShell player.

### Check 10: an app with its own source (SC-006, ten tries)

Spotify added as a source (track 5, "Spotify"); **Choose apps** showed Spotify with **Own
track** and **Playing**, its switch off and disabled (screenshot `target/t055/choose.png`). Each
of the 10 recordings ran 12 s with Spotify playing and a system sound at 6 s: track 5 Spotify at
−20 dBFS (−31 dB in the first, a quiet passage), Mix −19 dBFS, **System digital silence** in all
10. Pass.

### Check 11: a volume moved while recording (SC-006, ten tries)

Tone (PowerShell, not excluded) in System; recording started by the key, the panel opened from
the dock during it: Mode and Color range locked, System's switch, the grips, the remove and Add
buttons grayed; the volumes free. System's slider dragged 10 times (100 % ↔ 29 %, 100 ms
each, 2.6 s apart; 110 volume calls logged). `target/t055/vol.py` finds when the logged gain
crosses the midpoint and when the tone's 2 ms envelope in the file crosses it: the file
follows at **−35 to −7 ms** (median −23 ms; negative: samples captured just before the call
still waiting for the volume element), and settles at 0.29 and 1.00 as set. Pass (within
200 ms).

### The maintainer's look (2026-12-05)

The maintainer listened to every track of the files: the C920's microphone, the game's sound and
Spotify's music each where they belong. Accepted, and the CachyOS footage counts as game footage
for SC-005 (maintainer).

### Open question: a `wasapi2sink` app is not captured

`gst-launch-1.0 … ! wasapi2sink` (GStreamer 1.28, the default output) was listed **Playing**,
joined System as a part (`audio app 60172: part 8`), and the default output's loopback had its
tone, yet its process-loopback stream gave silence. A PowerShell `SoundPlayer` with the same
tone was captured. Not looked into: which audio client mode `wasapi2sink` uses (low-latency
`IAudioClient3`?), and whether games using it would be missed.

Left for later (maintainer, 2026-12-10). Hypotheses, none tested: (1) the low-latency shared
mode (`IAudioClient3::InitializeSharedAudioStream`, a short period) is not seen by process
loopback; (2) the stream's options or category (`AUDCLNT_STREAMOPTIONS_RAW`) take a mixer path
the per-process tap misses while the endpoint still plays it; (3) the WinRT activation
(`ActivateAudioInterfaceAsync` with automatic routing to the default output) ties the stream to
the process differently. How to find out, all background tests: play the same tone through
`wasapi2sink` with `low-latency` and `exclusive` on and off, and through the older `wasapisink`,
to see which mode is silent; then a minimal `IAudioClient3` player with a short period to
isolate it. If the cause is Windows', it is documented, not compensated. What matters is whether
games open their streams that way.

### The long block's recording (for T061's check 13)

`CapturaX 2026-12-05 01-40-53.mp4`: 10 min 0.4 s of GTA V footage (the T033 recording replayed
by the CachyOS PC through the ezcap, not the PS5), automatic bitrate 12 000 kbps, tracks Mix,
System, card: **973 307 748 bytes** (12.97 Mbit/s overall). SC-005 compares it with the
estimate once Quality (T059, T060) shows one; the footage counts (maintainer). Latency results in latency.md.

## The batch without the maintainer (T057–T067), 2026-12-05 and 06

Measured by the agent alone; what needs eyes or hands is in [test-plan.md](test-plan.md).

### Check 13: size against the estimate (SC-005), from the long block's file

The long block's recording (1080p60 H.264 automatic, 12 000 kbps, tracks Mix, System, card):
973 307 748 bytes in 600.4 s. The estimate for it is 5.6 GB per hour (`gb_per_hour(12000, 3)`),
933 957 000 bytes for 600.4 s: the file is **+4.2 %**, within ±15 %. **Pass.** Kept as a test
(`record_panel::tests::the_estimate_matches_the_long_blocks_recording`).

### Check 14, the encoder part (SC-010)

`crates/record/tests/pipeline.rs thirty_seconds_of_1080p30_with_two_sources` (x264, the Software
encoder, release build, Windows): 30 s of 1080p30 pushed in real time, 900 frames pushed, none
repeated or dropped, finished 19 ms after the stop. The app's run with `CAPTURAX_ENCODER=software`
(Codec showing only H.264 Software) is in the test plan.

### Recording screenshot (T063), the recorder's part

`a_still_is_the_frame_going_into_the_encoder_in_srgb` (a full-range card's black and white: 0 and
255 in the still, 640 × 360 at the plan's size) and, ignored but run on Windows,
`a_still_of_d3d12_frames_going_straight_into_nvenc_is_downloaded` (1280 × 720 white): pass. A
still asked after the end gives none after 1 s.

### Linux System and app sound (T047, T050), CachyOS over SSH

Through the platform's examples (no card, nothing audible: a `gst-launch-1.0` tone into a test
null sink): the watcher listed the tone Playing and a paused mpv Open with its 64 px theme icon;
System recorded the tone at its level (−10.5 dBFS), excluding `gst-launch-1.0` gave silence, the
app capture gave the tone as part 1; `Opened` 17–33 ms after the open; the links were in
`pw-link -l` while recording and gone after the close; the default output unchanged. The app's
own run (the Audio list, the file's tracks) is in the Linux block. Research R11 "Built".

### The whole branch on CachyOS

At `593e6af` (T047/T050; `955d077` since the 2026-12-07 rebase): fmt, clippy `-D warnings`, the workspace's tests (824, 8 ignored) and the
release build green. The first Linux build of T043–T065.

## The maintainer's Windows run (test-plan W1–W10), 2026-12-07

Release build at `9b23226` (`4235b9c` since the rebase that folded W1's finding into T059), ezcap + PS5, the C920 plugged.

- **W1** (Quality, a device the preview does not use): pass. The C920 at 1280 × 720 recorded
  1280 × 720 at 30 fps. Finding: the Mode select showed its title "Mode" inside the control under
  the row's own "Mode"; the row's select now hides it (`Select.title-shown`), folded into T059.
- **W2** (the preview's device, locks): pass.
- **W3** (a screen at 720p and 60): pass, the files are 1280 × 720 at 60 fps.
- **W4** (Codec and Bitrate): pass.
- **W5** (Software encoder, check 14, SC-010): pass on the second try. The first try showed every
  encoder: the app was still running in the tray (Keep in tray from W7), so the new process only
  woke it and the variable never reached it. With the app quit: Codec only H.264 Software, 60.8 s
  of the ezcap at 1920 × 1080, 30 fps, H.264 High, two audio tracks. The probe alone gives only
  `x264enc` and `openh264enc` with the variable. The test plan now says to quit from the tray.
- **W6** (recording screenshot, shared keys): pass.
- **W7** (tray and taskbar): pass.
- **W8** (disk full, low space, check 17): pass, simulated by the agent: a 1.5 GB VHD as `W:`, a
  copy of the app recording there, a filler file leaving 1.1 GB, then 80 MB once the recording
  started. The recording stopped by itself at "No space left", "not copied (the disk is full);
  kept as recorded": 1 min 37.8 s readable to its end (the fragmented file's header gives
  0.98 s to `gst-discoverer`; the players play it all). The notice "Recording saved … · Disk full"
  went to Windows' notifications (the window had no focus) and was there. Start again: refused,
  "Less than 1 GB free in W:\" with Settings, in the app.
- **W9** (small window, themes, languages): pass.
- **W10** (encoder failure): tests only, as planned.

## Linux (CachyOS, KDE Plasma 6 Wayland, RTX 3050), 2026-12-09

The ezcap moved to the CachyOS PC. Release build at `e451a16` plus the two findings below, run by
the agent alone over SSH (`ydotool` for the pointer and keys, `spectacle` screenshots, the app's
log). The PC's only screen is its HDMI output into the ezcap, so the preview shows the desktop
it is on (a tunnel); where a source mattered, mpv played on that output fullscreen on top.
Scratch scripts in `~/capx/lnx/` on that PC. The microphone in check 9 is the onboard analog
input (no C920 on this PC).

### Found: app audio sessions collided in the PipeWire thread (fixed)

Check 9's first run recorded the ezcap's track silent, and the preview went silent when a
recording with a microphone started. The log said `pipewire: session 1 opened twice`: the preview's
audio, the app sounds and the recording's inputs each numbered their sessions from 1, and the
PipeWire thread keyed them by that number, so the recording's input replaced the preview's
session (and the ezcap track, tapped from the preview, got zeros). Fix: each `Session` takes its
own number for the thread from one counter and gives the caller's number back on its events
(`renumbered`, test `events_carry_the_callers_number_back`), folded into the capture-only input's
commit. With it, check 9 passes (below).

### Found: the cast card ran past the panel (fixed)

On the Screen or window tab, pt-BR's "Escolhida no seletor do sistema" made the card wider than
the tab and pushed it out of the panel. The card is now as wide as its content but no wider than
the tab, its text elides (record-panel.slint `CastCard`), folded into T042's commit.

### Checks 1 and 2

- Check 1: the panel on Source → Devices with the ezcap checked and tagged **Preview**; Audio
  shows System only the first time; the card's input added with **Add device** (track 3) stays
  after a restart and after choosing the screen and the device again. Pass.
- Check 2: **Start** closes the panel, the REC bubble shows time and size, the dock button turns
  red, Mode and Color range are locked; the panel opened meanwhile shows the footer's dot, time,
  size and Stop, everything locked but the volumes; Stop gives "Recording saved" with **Show**.
  The file: H.264 1920 × 1080, 5571 frames in 92.9 s, tracks Mix, System and "ezcap Live GAMER
  ULTRA Estéreo analógico", each titled. In the tray: below (T066). Pass.
- KDE's Record shortcut had no key (T040's note); set to Ctrl+Shift+F10 through kglobalaccel, it
  then starts and stops with the window focused, unfocused or in the tray.

### Check 3: 10 kills (SC-004)

Started by the Record key, `kill -9` 15–52 s later.

| # | Elapsed | Lost | Frames (ffmpeg decoded) |
|---|---|---|---|
| 1 | 16.94 s | 0.94 s | 959 |
| 2 | 22.93 s | 0.36 s | 1320 |
| 3 | 30.93 s | 0.51 s | 1800 |
| 4 | 40.93 s | 0.93 s | 2399 |
| 5 | 18.93 s | 0.93 s | 1079 |
| 6 | 51.92 s | 0.90 s | 3059 |
| 7 | 26.93 s | 0.93 s | 1559 |
| 8 | 35.93 s | 0.93 s | 2100 |
| 9 | 14.93 s | 0.93 s | 839 |
| 10 | 44.93 s | 0.93 s | 2640 |

Every file decodes to its end with no error, at most 0.94 s lost. Pass (players: the
maintainer's look, in the handoff).

### Check 4: levels (SC-009)

The same patches fullscreen in mpv on the PC's HDMI, Color range Auto: preview 0 → 0, 4 → 2, 4, 4,
16 → 14, 17, 15, 255 → 253, 255, 255; the file within 3 levels of the preview. As on Windows. Pass.

### FR-013a: the card leaves and comes back

USB unbind and bind of the ezcap while recording: "disconnected · Waiting for it to come back"
shown, the session reopened about 0.4 s after the card was back, the notice counted 21 s
missing; the file (50.5 s, 3025 frames) is continuous. Pass.

### T042 and check 8: the portal (SC-008)

- **Choose** opens KDE's picker; a screen gives the card "Screen 1920 × 1080"; a restart restores
  the card from the saved permission without the picker; where the permission is no longer valid
  (it was for a closed window) the picker shows and the source stays the saved one until the card
  is clicked (Clarifications 2026-12-04). **Change** → cancel keeps the card; **Change** →
  Dolphin gives "Window 760 × 657". Clicking the device and then the card makes the card the
  source again.
- Closing the shared window sends the card back to **Choose** ("closed by the system") while the
  tab shows; while recording it ends the recording with "Recording saved … · Sharing ended".
- The Record key with a screen source and no permission shows the panel on Screen or window
  (log: "no portal token; showing the Screen or window tab").
- Check 8: the picker the first time, none the second; 60 fps files. KDE's indicator
  **Finalizar** could not be clicked by script: in the maintainer's look.
- Seen: KDE shows CapturaX's icon as a generic "W" in the taskbar and the picker (app-shell, not
  this spec).

### Checks 9, 10, 11: System and app sound (SC-006, ten tries each)

Sources: mpv playing GTA V footage (kept), a 7.3 kHz tone by `pw-play` (excluded), a 3 kHz tone
by `paplay` on the HDMI output into the card (the card's track; also excluded from System).

- Check 9 (with the fix above): System has the music and neither tone; the ezcap track has the
  3 kHz tone about 76 dB above the rest; Mix has all; the microphone is noise at −71 dB. 10 of 10.
- Check 10: mpv added as an app (track 5); the System apps sheet shows it **Own track** with its
  switch off and disabled, System reads "Except paplay, …"; System is digital silence (−240 dB)
  and mpv is in track 5 and the Mix. 10 of 10.
- Check 11: everything locked but the volumes while recording; 10 drags of System between 100 %
  and 29 % with a tone: the file follows within 0.8–4.6 ms (median 2.6 ms), settling at 0.29 and
  0.99–1.00. Pass.

### T061 (Quality, test plan W1–W5)

- W1 (a device the preview does not use): not possible, no second video device on this PC.
- W2: the ezcap's Mode and Color range locked with "In use by the preview"; while recording every
  control is locked. Pass.
- W3: the portal's screen shows **Resolution** "Native (1080p)", 720p and **FPS** "Native",
  120, 60, 30 (the portal gives no frame rate, so every step shows, as
  `quality_rows` tests); 720p and 60: the file is 1280 × 720 at 60 fps (508 frames in 8.6 s).
  Pass.
- W4: Codec H.264 and HEVC, both tagged NVIDIA (no AV1 encoder on the RTX 3050); automatic
  12 Mbps "≈ 5.6 GB per hour", 8 → "≈ 3.8 GB per hour", 400 → 150, "abc" goes back. Pass.
- W5 (check 14, SC-010): with `CAPTURAX_ENCODER=software` Codec lists only H.264 Software; the
  ezcap at 1920 × 1080 30 fps for 64.8 s: `x264enc`, 1942 frames (30.0 fps), `repeated=0
  tapdrop=0 queue=0`. Pass.
- Seen: the codec menu did not close on Esc nor on a click outside it (it closed on an item);
  maybe `ydotool` on Wayland. For the maintainer's look.

### T066: tray (no taskbar badge on Linux, by design)

With Keep in tray on: the icon in KDE's tray, its menu Abrir, Gravar, Sair (pt-BR); left click
opens the window; closing leaves it in the tray; Tray → Gravar shows the window with the panel;
recording, the icon has a red dot and the menu reads Parar gravação; Tray → Parar gravação stops
it with KDE's notification "Gravação salva … · Mostrar"; the Record key starts and stops with the
window in the tray; Tray → Sair while recording quits and the file is finished (7.96 s, decodes,
no fragment left). Pass.

### T068: edge cases and the small window

- Disk full (a 1.6 GB loop filesystem as the folder, 150 Mbps by hand): the recording stopped by
  itself after 85 s, "Recording saved … · Disk full", the file kept as recorded (not copied);
  it decodes to its last, cut fragment. Start again: refused, "Less than 1 GB free in
  /mnt/capx-small" with **Settings**. Pass.
- 640 × 360, dark and light, English and Português: Source (both tabs), Audio (scrolled), Add
  device, Add app, Apps in system audio, Quality (scrolled), Settings and Hotkeys with the new row.
  Every text translated, the rows scroll. Screenshots for the maintainer's look.

### Found outside this spec: the ezcap's 1080p30 is upside down

The ezcap offers 1920 × 1080 at 30 fps only as `XR24` (BGRx), and its frames come bottom-up:
upside down in the preview and in the recording, and in a plain `gst-launch-1.0 v4l2src` too, so
the card sends them so. It cannot be told for sure; the maintainer chose flip buttons as a future
idea (docs/product.md "Future ideas", 2026-12-09). Not fixed here.

### The look left for the maintainer, done by the agent (2026-12-09, afternoon)

The CachyOS PC has no screen nor keyboard of its own, so the agent did the look over SSH
(`ydotool`, `spectacle`), looking at the screenshots itself.

- **Check 8, KDE's Finalizar**: recording a screen (the saved permission, no picker), a click on
  KDE's sharing icon in the panel opens its menu, and **Finalizar** in it ends the recording:
  "Recording saved: CapturaX 2026-12-09 14-48-32.mp4 · Sharing ended" (pt-BR "Compartilhamento
  encerrado"); the file (22.6 s, H.264 1920 × 1080 at 60 fps, three AAC tracks) decodes with no
  error. The next Record key started again with no picker: KDE keeps the permission after
  Finalizar (the system's choice; the spec only asks the recording to end). Pass.
- **Killed files in the players** (kills 1 and 6: `10-56-07`, 17 s, and `10-59-08`, 52 s):
  - mpv: both play to their end ("End of file" at 16.7 s and 51.7 s, no error).
  - Haruna: both play (16 s and 52 s shown) and go on to the folder's next file at their end.
  - Firefox: both play up to about 1 s before the kill (the recorded clock reaches 10:56:23 and
    10:59:59), then show "O vídeo não pode ser executado porque o arquivo está corrompido" over
    the last frame. The cause is the cut last fragment (a `moof` and a partial `mdat`): a copy
    without it (1.5 MB less, cut at its `moof`) plays to 0:16 / 0:16 with no message. SC-004's
    letter is met (it plays to within 2 s of the kill), but Firefox shows an error at the end.
    Edge and Chrome on Windows showed none (check 3 above). Accepted as is, a known Firefox limit
    (maintainer, 2026-12-09). Pass.
- **Codec menu**: opened, it closes on Esc and on a click outside it (in the panel). The earlier
  "did not close" came from the earlier script, not the app. Pass.
- The 640 × 360 screenshots and the tray crops: the maintainer looked at them, ok. Check 9's
  tracks: by their measured levels above.
