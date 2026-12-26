# Implementation Plan: Reliability

**Branch**: `feat/20261225-232827-reliability` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md) | **Status**: Approved (2026-12-25)

**Input**: Feature specification from `specs/20261225-232827-reliability/spec.md`

## Summary

Each fault gets the smallest fix that removes its cause, inside the structure of the last spec. One
rule reopens a lost device for the preview, the recording and the live, with the same steps for Windows
audio. A file recording waits 100 ms for a late frame. Tests run on simulated time. Known failures are
logged and survived, the live's server counts networks instead of addresses, and the tray menu and
sleep no longer depend on the main loop. Decisions and sources: [research.md](research.md); records and
states: [data-model.md](data-model.md); rules: [contracts/](contracts/).

## Technical Context

**Language/Version**: Rust 1.99, edition 2024

**Primary Dependencies**: as on `main` (GStreamer 1.28, gstreamer-rs 0.25, winit, tray-icon, Slint,
windows, pipewire). No new dependency.

**Storage**: none new; settings unchanged

**Testing**: `cargo test --workspace`; pure logic beside each feature; pipeline tests on simulated time;
server tests against the running server

**Target Platform**: Windows 11 and Linux (CachyOS, KDE Wayland)

**Project Type**: desktop app (Cargo workspace: `app` and `crates/*`)

**Performance Goals**: preview and live delays within 1 ms of `main` (SC-004)

**Constraints**: nothing added to the preview's frame path; feature logic stays pure; every step leaves
build, clippy and tests green

**Scale/Scope**: 27 requirements over `app` and all crates but `settings`; no new screen, two new
audio states and one new preview state

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
|---|---|---|
| I. Preview latency | Budget: medians within 1 ms of `main`, measured on both systems, alone, with a recording and with a live (quickstart §3). The 100 ms wait is in the file recording's own branch, after the tap. | Pass |
| II. Simple by default | No new option. New states name the device and the next action. | Pass |
| III. One native pipeline | One session per device stays, now also while reopening. No custom media code. | Pass |
| IV. Platform layer | Sleep, blocked nodes, tray and audio errors stay in `crates/platform`. Both systems covered. | Pass |
| V. Private and safe | No new traffic; internal errors go to the local log only. Server limits get stricter. | Pass |
| VI. Portable | No change. | Pass |
| VII. Tested and readable | A test per fault that fails without its fix (FR-027); no new dependency. | Pass |

Re-check after design: pass. No deviation to justify.

## Project Structure

### Documentation (this feature)

```text
specs/20261225-232827-reliability/
├── spec.md, research.md, data-model.md, plan.md, quickstart.md, handoff.md
├── contracts/       # reconnection.md, server-limits.md, interfaces.md
├── measurements.md  # written during the final checks
└── tasks.md         # /speckit-tasks
```

### Source Code (repository root)

```text
app/src/
├── log.rs                        # panic hook
├── core/backoff.rs               # new: the pure steps, shared by video and audio
├── core/route.rs                 # the order of one try; Try again as its own event
├── services/sources.rs           # reopen only if lost; tap depth per consumer
└── features/
    ├── device_source/            # Reconnection records; missing from the real state
    ├── preview/                  # Reconnecting; Blocked on Linux; sleep
    ├── preview_audio/, inputs/   # Reconnecting, Unavailable; Auto row
    ├── recording/, live/         # skip an encoder once; sleep; server that cannot start
    └── view/                     # texts of the new states
app/ui/texts.slint, app/lang/pt-BR/LC_MESSAGES/capturax.po
crates/
├── capture/src/                  # session.rs, monitor.rs (Removed ends the wait), tap.rs
├── record/src/                   # feeder.rs, pipeline.rs, encoders.rs; tests/pipeline.rs
├── live/src/                     # server.rs, viewers.rs
└── platform/src/                 # windows/{audio/stream,tray}.rs, linux/pipewire.rs, sleep, blocked nodes
```

**Structure Decision**: no new crate or feature. The only new file shared by features is
`core/backoff.rs`.

## Design decisions

1. **One owner for retries** (R1): `device_source` keeps the timer; the hub reopens only a device that
   is still lost. The preview gives up at 60 s; the recording and the live do not.
2. **The system's list decides** disconnected or failed (R2); 1 s is only the longest wait.
3. **Reset is not In use** (R3): a running Windows stream that is reset is reopened, each side alone.
4. **The 100 ms are the file's only** (R4), with a deeper tap for the file and a Stop that waits at most
   the same 100 ms.
5. **Simulated time in tests** (R5), behind a dev-only feature; one smoke test in real time.
6. **An unknown encoder failure counts as passing** (R6); **Try again** skips it once. Opening gets
   10 s, encoding 1 s.
7. **PipeWire is retried from the first connection** (R7), with its state shown.
8. **Internal errors are logged where they happen** (R8), and four locks stop spreading a panic.
9. **Past 20 wrong passwords a minute, answers are late, not refused** (R9), so nobody can lock friends
   out. 16 of the 128 places are kept for viewers with a key.
10. **Linux names a blocked device** from what the system leaves readable (R10, checked).
11. **The tray gets its own thread, and the system says when it slept** (R11).

## Steps

Each step builds, passes clippy and every test, and is one commit or a few on the branch.

| # | Step | Covers |
|---|---|---|
| 1 | Simulated time in the feeder and the four tests; the smoke test; 50 runs under load | US6, FR-026 |
| 2 | Panic hook, server start, properties, locks | FR-010 to FR-013 |
| 3 | `mp4mux` with late video proven by a test, then the 100 ms tolerance, the file's tap and Stop | US2, FR-008, FR-009 |
| 4 | `Backoff`; the end of the fixed wait; Reconnection for video; texts | FR-001 to FR-003, FR-005 to FR-007, FR-025 |
| 5 | Windows audio: `Reset`, both sides, exclusive output; the inputs' pace | FR-004, FR-017 |
| 6 | Encoders: repeats or passing, **Try again**, the check's limits | FR-014, FR-015 |
| 7 | PipeWire's first connection and its state | FR-016 |
| 8 | The live's server limits | US4, FR-018 to FR-022 |
| 9 | Blocked on Linux, Auto row, missing mark | FR-023, FR-024 (part) |
| 10 | Tray thread; sleep from the system | FR-024 |
| 11 | Linux half of the final checks | SC-001, SC-004, SC-008, SC-009 |
| 12 | Windows half of the final checks, foreground part grouped | SC-002 to SC-005, SC-007 to SC-009 |
| 13 | CI green; push; pull request | |

Step 1 comes first because steps 3 and 4 rely on those tests. Steps 5 to 10 do not depend on each
other, except that 5 uses step 4's `Backoff` and its **Reconnecting** texts.

## Risks

| Risk | Answer |
|---|---|
| `mp4mux` writes on without the late video, or the sound's queue fills | Step 3 begins with the test that shows it; the source reports its added wait. If that is not enough, the plan changes before the code. |
| 100 ms of 4K frames use memory on a busy PC (about 75 MB) | Only during a stall, and the tap has a limit of 32 frames. |
| The tray on another thread loses an update or stays after exit | Updates go through one queue; dropping the tray waits for its thread; checked with the menu open. |
| An encoder text not seen before is misread | It counts as passing: one more failed try at worst; the log keeps the text. |
| Voicemeeter needs longer than expected after a restart | The tries go on for 60 s; SC-002 counts from when the device is usable. |
| Modern standby cannot be tested here | The registration follows Chromium; noted as not tested in the pull request. |
