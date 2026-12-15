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

## CachyOS (KDE Wayland, simulated card: v4l2loopback fed by ffmpeg testsrc2 1080p60)

| Check | Result |
|---|---|
| Watchdog, preview (T002–T003, SC-001) | the writer stopped at :24.78; `no frame for 3.2 s after frames flowed` at :28.15, **No signal**, reopened at once; the writer back at :34.79, Playing at :36.10 (1.3 s) |
| Watchdog, recording (T004, SC-001) | recording running; writer stopped at :17.82, `recording: … missing: NoSignal` at :21.32; writer back at :27.83, `recording: … back` at :29.02; the file is 26.55 s at 60/1 and plays through |
| Display hold (T010–T011, SC-004) | `HasInhibit` true while the preview plays (`power: the screen saver holds the screens on`), false after the app quits; released while the preview shows no picture (`display: idle rules back`) |
| Build and tests (T017) | at `bd6ba4c` (all of T002–T016): fmt clean, clippy `-D warnings` clean, `cargo test --workspace` green (545 app tests, the AQ encoder test included) |
| Portal token (T015, FR-015) | not forced: the stale-token retry is covered by the build and review only; the maintainer's check is in the handoff |

Note: with no writer, v4l2loopback refuses the open (`Gone`), so after the first reopen the
preview goes **Disconnected** and its 3 s list read opens it again; a real card that loses its
HDMI keeps opening, so its reopens stay **No signal**.
