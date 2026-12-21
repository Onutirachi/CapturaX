# Measurements: Hardening

Runs of the unattended batch (2026-12-15). Probes are under `target/h-*/` (Windows) and
`~/capx/` (CachyOS).

## Windows (AOC 27G2G4 at 144 Hz, RTX, GStreamer 1.28.8)

| Check | Result |
|---|---|
| Torn frames (T005, FR-005) | 60 s at 1920x1080@144: 8631 frames, 0 mixed (research R3) |
| Window minimized at start (T006, FR-010) | the capture gives 0 pictures while minimized, 60/s from the restore's second; Start waited for a `Playing` that never came: fixed (research R8) |
| Driver restart (T009, FR-006) | Win + Ctrl + Shift + B: the desktop stalls about 4 s, our device survives, the recording plays through (30.05 s); no real device loss could be forced (research R4) |
| Border request (FR-009) | `AppCapabilityAccessStatus(4)`, Allowed |
| Display hold (T011, FR-011) | `display: kept on (preview)` with the ezcap playing, no power request error |
| AQ on NVENC (T016, FR-016) | 2160p 40 Mb/s: 92–148 frames/s with AQ on H.264, HEVC and AV1, no slower than without; sizes +2.5% to +3.7% of the target (research R14) |

## Windows, the maintainer's validation (2026-12-15, build of `bd6ba4c`)

| Check | Result |
|---|---|
| Card signal (US1) | not possible with the ezcap: without a signal it sends its own picture as video, so its frames never stop; covered by the simulated card on CachyOS below |
| Window's pointer (US2, FR-008) | the pointer shows only while the window has the focus |
| Window's start (US2) | Chrome began recording only when the pointer passed over it: 2.1 s and 3.0 s from the first frame to the start sound (the ezcap: 0.05 s); cause and fix in research R15 (T019) |
| Still window, with T019 | 0.05 s from the recorder to the start sound; the maintainer: "it started at once" |
| Window minimized at Start (FR-010) | a maximized Chrome: its picture within 0.1 s of the restore, but with bars (968x812 for 1920x1032): T020 |
| Window minimized while recording | a blown-up corner of the window instead of the last picture: T020 |
| The same two, with T020 | no bars (1920x1032), the last picture held; black frames at a restore while recording: 4 at 144 fps (28 ms), then 3 at 60 fps (50 ms) with the capture's buffers kept at their size (research R16) |
| **View in preview** of a still window | empty until the window changed (research R15); fixed: the picture 2–3 ms after the press, "Window minimized" and the picture again after the restore |
| Screens on (US3, SC-004), screen-off at 1 min, unattended | preview: on through 78 s without input; recording of a screen, preview hidden: on through 122 s; nothing running: off at 62 s; live of a screen, started by the maintainer, preview hidden: on through 122 s |
| Sound (US4, SC-005) | Chrome window, 5 min 19 s, System (without Discord) and Spotify on tracks of their own: no `cut` line; "perfect" |
| Quality (US6) | the same recording, 1920x1032@144 HEVC: "incredible"; not at 2160p |

## CachyOS (KDE Wayland, simulated card: v4l2loopback fed by ffmpeg testsrc2 1080p60)

| Check | Result |
|---|---|
| Watchdog, preview (T002–T003, SC-001) | the writer stopped at :24.78; `no frame for 3.2 s after frames flowed` at :28.15, **No signal**, reopened at once; the writer back at :34.79, Playing at :36.10 (1.3 s) |
| Watchdog, recording (T004, SC-001) | recording running; writer stopped at :17.82, `recording: … missing: NoSignal` at :21.32; writer back at :27.83, `recording: … back` at :29.02; the file is 26.55 s at 60/1 and plays through |
| Display hold (T010–T011, SC-004) | `HasInhibit` true while the preview plays (`power: the screen saver holds the screens on`), false after the app quits; released while the preview shows no picture (`display: idle rules back`) |
| Build and tests (T017) | at `bd6ba4c` (all of T002–T016): fmt clean, clippy `-D warnings` clean, `cargo test --workspace` green (545 app tests, the AQ encoder test included) |
| T019 and T020 build and tests | at `96c25a4`: fmt and clippy clean, `cargo test --workspace` green (546 app tests) |
| Portal token (US5, SC-006) | KCalc picked and recorded, then closed: Record opened the picker once; the screen picked there recorded at once, and the next Record used the new choice with no picker. Closing the picker ended the start quietly, as a first pick's cancel. KDE opened this picker itself on the stale token, so our own retry (R13) was not exercised |
| Display hold, live (US3) | preview hidden: `HasInhibit` false; live started: `display: kept on (live)`, `HasInhibit` true; false again after the app quits |
| Still window (T019) | KCalc, not touched: the start sound 0.2 s after the key |

Note: with no writer, v4l2loopback refuses the open (`Gone`), so after the first reopen the
preview goes **Disconnected** and its 3 s list read opens it again; a real card that loses its
HDMI keeps opening, so its reopens stay **No signal**.

## Windows, after the rebase on `main` (2026-12-21, release build of the rebased branch)

Scripted by the agent (`target/h-check/`), an isolated copy of the app with its own settings.

| Check | Result |
|---|---|
| Build and tests | fmt and clippy `-D warnings` clean, `cargo test --workspace` green (577 app tests) |
| C920 turned off and on (`Disable-PnpDevice` on its USB composite device), preview | **Disconnected, awaiting reconnection** at once; turned on: Playing 0.45 s after `added`, notice "reconnected" |
| Still window (T019, now `main`'s code), recording | a window that never changes, 944×560: the file starts at the start (38.2 s for 38 s of recording), its first frame is the window |
| Still window, View in preview | the window's picture within 1 s; back to the preview and View again: the picture at once both times |

Finding, outside the spec: the first turn-off was refused by Windows (device in use) but broke
the stream; the device stayed listed, so the preview went to **Could not open** with **Try
again** and did not reopen by itself.
