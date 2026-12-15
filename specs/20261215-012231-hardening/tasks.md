# Tasks: Hardening

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [quickstart.md](quickstart.md)

Each task ends with `cargo fmt --check`, clippy with `-D warnings` and `cargo test --workspace`
green, then its own commit (unattended batch, the maintainer validates at the end).

## Phase 1: Setup

- [X] T001 Add Hardening to `docs/roadmap.md` after Direct link, and the spec's `handoff.md`

## Phase 2: User Story 1 — a card that loses its signal comes back (P1)

- [X] T002 [US1] Watchdog after the first frame in `crates/capture/src/session.rs` (R1): the last
  frame's time per frame, 3 s → `NoSignal`; test with the test video stopped mid-stream if the
  session tests allow it, else a unit test of the stall rule
- [X] T003 [US1] The preview reopens a device in No signal in `app/src/preview.rs` (R2): state
  kept `NoSignal` while the reopen opens; tests
- [X] T004 [US1] The source hub reopens an entry lost to No signal in `app/src/sources.rs`
  (`retry_signal`, `acquire` on a lost entry) and its call in `app/src/app.rs`; tests

## Phase 3: User Story 2 — screen and window capture survive Windows (P1)

- [X] T005 [US2] Probe torn frames (R3) in `target/h-torn/`; fix only if frames mix
- [X] T006 [US2] Probe a window minimized at start (R8) in `target/h-min/`; fix only if needed
- [X] T007 [US2] The capture's watcher in `crates/platform/src/windows/gpu_capture.rs`: device
  removed → the feed's error (R4); the window's cursor follows the foreground app (R6); the
  borderless request once (R7)
- [X] T008 [US2] The screen hub reopens a window whose session failed while it exists (R4), and a
  monitor that failed before its first frame opens with desktop duplication (R5), in
  `app/src/screens.rs` and `app/src/app/screen_sessions.rs`; tests
- [X] T009 [US2] Check a driver restart (Win + Ctrl + Shift + B) during a screen and a window
  recording (SC-002)

- [X] T019 [US2] A source that does not change starts at once with its last picture (FR-010a,
  research R15), also in **View in preview**, in `crates/capture/src/tap.rs`,
  `crates/capture/src/screen.rs`, `app/src/app/screen_source.rs` and `app/src/app/view.rs`; tests
- [X] T020 [US2] A maximized window minimized at Start records at its maximized size, and a window's
  minimized caption is never captured (FR-010b, research R16) in
  `crates/platform/src/windows/capture.rs` and `gpu_capture.rs`

## Phase 4: User Story 3 — the screens stay on (P2)

- [X] T010 [US3] `platform::power::DisplayHold` (Windows power request, Linux screen saver
  inhibit) in `crates/platform/src/power.rs` and its OS halves (R9)
- [X] T011 [US3] The app holds it while wanted (`app/src/app.rs`), with a pure `wanted` rule and
  its tests

## Phase 5: User Story 4 — sound survives faults (P2)

- [X] T012 [US4] Timestamp-error and discontinuity flags in `stream.rs` and `loopback.rs` (R10),
  the time rule pure and tested
- [X] T013 [US4] Per-app retries every 3 s, up to 5, in `loopback.rs` (R11), the schedule pure and
  tested
- [X] T014 [US4] The cut log in `app/src/sound/tap.rs` (R12); test

## Phase 6: User Story 5 — a stale Linux choice asks again (P3)

- [X] T015 [US5] A token that gives no stream: forget it and open the picker once
  (`crates/platform/src/linux/screencast.rs`, the app's token handling) (R13); check on CachyOS

## Phase 7: User Story 6 — AQ on NVENC recordings (P3)

- [X] T016 [US6] Probe AQ's cost at 2160p60 (`target/h-aq/`), then `spatial-aq` and `temporal-aq`
  for NVENC recordings in `crates/record/src/encoders.rs` (R14); tests

## Phase 8: Polish

- [X] T017 CachyOS: build, tests, and the Linux checks (display hold, portal)
- [X] T018 Handoff, acceptance notes and the maintainer's validation list
