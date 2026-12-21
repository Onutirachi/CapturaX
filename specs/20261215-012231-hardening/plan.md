# Implementation Plan: Hardening

**Branch**: `feat/20261215-012231-hardening` | **Date**: 2026-12-15 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/20261215-012231-hardening/spec.md`

## Summary

Faults that OBS Studio and Sunshine survive and CapturaX does not, in features already built
([reference-comparison.md](../20261210-141616-direct-link/reference-comparison.md)). Each fix is
small and sits in the module that owns the path: the device session watches its frames after the
first one and the preview and the source hub reopen a device in **No signal**; the full-rate
Windows capture detects a lost graphics device and the screen hub reopens it, a screen that does
not start falls back to desktop duplication, the window's cursor follows the foreground app, the
yellow border is asked away once; a display hold keeps the screens on while something shows or
runs; the Windows audio streams honor the timestamp-error and discontinuity flags and retry per-app
captures; the recording's mix logs a cut; the Linux portal forgets a token that gives no stream;
NVENC recordings get adaptive quantization. Probes come first where a fault is not yet proven
(torn frames, a window minimized at start, AQ's cost).

## Technical Context

**Language/Version**: Rust 2024 (workspace toolchain)

**Primary Dependencies**: GStreamer 1.28.8 (gstreamer-rs), Slint, `windows` 0.6x (WinRT capture,
Direct3D 11, power requests), `zbus` (Linux D-Bus: portal, screen saver inhibit)

**Storage**: none new (the portal's restore token already lives in the settings)

**Testing**: `cargo test --workspace` (pure models: the preview, the source hub, the screen hub,
the display hold, the audio flag rules, the mix's cut log); probes under `target/` for the torn
frames and AQ; manual checks in [quickstart.md](quickstart.md)

**Target Platform**: Windows 11 (24H2+ for the full-rate capture) and Linux (CachyOS, KDE Wayland)

**Project Type**: desktop app (workspace: `app/` and `crates/*`)

**Performance Goals**: the watchdog adds one atomic store per frame (FR-004); no added latency in
the preview, the recording or the live

**Constraints**: constitution principle IV (OS-specific calls only in `crates/platform`), no new
crate unless needed

**Scale/Scope**: 16 FRs in 6 user stories; about 12 files touched

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **Spec first**: the spec is approved (its Status line); this plan follows it. Pass.
- **Low latency first**: nothing is added in a frame's path but a timestamp store (FR-004); the
  live keeps its encoder settings (FR-016). Pass.
- **Windows and Linux both**: US1, US3 and US4's mix log are common; US2 is Windows-only because
  its faults are (Windows Graphics Capture); US5 is Linux-only (the portal); US6 is NVIDIA on
  both. Pass.
- **Platform layer (IV)**: the display hold, the device-lost check, the cursor's foreground test
  and the border request live in `crates/platform`; the app keeps pure models. Pass.
- **Measure, do not guess**: the torn-frame and minimized-window faults are probed before any fix;
  AQ is measured for real time. Pass.
- **No compensation of outside faults**: a driver that keeps failing is retried, not worked
  around. Pass.

## Project Structure

### Documentation (this feature)

```text
specs/20261215-012231-hardening/
├── plan.md              # This file
├── research.md          # One decision per fault
├── data-model.md        # Watchdog, signal retry, display hold, lost reasons
├── quickstart.md        # Manual and probe checks
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/capture/src/session.rs          # US1: the watchdog after the first frame
app/src/preview.rs                     # US1: No signal reopens the device
app/src/sources.rs                     # US1: the hub reopens a session lost to No signal
app/src/app.rs                         # US1, US3: wiring; the display hold's owners
crates/platform/src/windows/gpu_capture.rs  # US2: sync, device lost, cursor, border
crates/platform/src/capture.rs         # US2: the cursor switch and the lost check, common API
app/src/screens.rs                     # US2: reopen after a device loss, cursor follow
app/src/app/screen_sessions.rs         # US2: the desktop duplication fallback
crates/platform/src/power.rs (new)     # US3: the display hold (Windows power request, Linux inhibit)
crates/platform/src/windows/audio/stream.rs    # US4: timestamp-error and discontinuity flags
crates/platform/src/windows/audio/loopback.rs  # US4: flags and per-app retries
app/src/sound/tap.rs                   # US4: the cut log
crates/platform/src/linux/screencast.rs  # US5: the token that gives no stream
crates/record/src/encoders.rs          # US6: AQ for NVENC recordings
```

**Structure Decision**: the existing workspace; one new platform module (`power.rs`, with its
Windows and Linux halves) for the display hold.

## Complexity Tracking

No constitution violation.
