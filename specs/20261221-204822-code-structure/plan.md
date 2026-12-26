# Implementation Plan: Code Structure

**Branch**: `feat/20261221-204822-code-structure` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **Status**: Approved (2026-12-22)

**Input**: Feature specification from `specs/20261221-204822-code-structure/spec.md`

## Summary

`App` (81 fields, ~10,700 lines, 8 tests) becomes a router. Each feature moves into
`app/src/features/<name>/` with a pure logic part (`handle(event, &Ctx) -> Vec<Out>`,
`next_wake`, `publish`, `quit_ready`), an executor that keeps its handles, and an interface part
that binds Slint. Features talk only through notes the router routes and facts it publishes; one
first-in-first-out queue replaces today's nested calls. The duplicates are merged on the way, the
dead code and stale exceptions removed, and a boundary test keeps the logic free of I/O. Behavior
stays as on `main` (FR-001); the video path is untouched. Design: [contracts/feature.md](contracts/feature.md),
[data-model.md](data-model.md); sources and decisions: [research.md](research.md) R1, R7-R9.

## Technical Context

**Language/Version**: Rust 1.99 (edition and toolchain as on `main`)

**Primary Dependencies**: as on `main` (winit, Slint, wgpu, GStreamer, the workspace crates). No
new dependency.

**Storage**: the settings file as on `main`, written only by the router (FR-006)

**Testing**: `cargo test --workspace`; unit tests next to each feature's logic; router tests in
`core`; `app/tests/feature_boundary.rs` for the boundary, event coverage and `App` fields

**Target Platform**: Windows 11 and Linux (CachyOS KDE Wayland for the acceptance)

**Project Type**: desktop app (Cargo workspace: `app` binary + `crates/*` libraries)

**Performance Goals**: preview glass-to-glass median at 1080p60 no more than 2 ms above `main`
(SC-002); the router adds no work to the video thread

**Constraints**: every step leaves the build, clippy and every test green, one commit per step;
behavior, texts, settings, logs the tools read, files and network traffic unchanged (FR-001)

**Scale/Scope**: ~11k lines move (app.rs and app/*.rs), splits of screenshot.rs, hotkeys.rs,
sounds.rs and sound.rs; ~22 features; +1.5k-2.5k lines of tests

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
|---|---|---|
| I. Preview latency | The capture thread, mailbox and renderer thread are not changed; only the code that decides what feeds them moves. Budget: median +2 ms at most, glass-to-glass on both systems, `main` and the branch back to back (quickstart §3.1). Recording and live with the preview measured for 10 min (§3.2). | Pass |
| II. Simple by default | No interface, text or setting changes. | Pass |
| III. One native pipeline | Media path and crates keep their design (spec Out of Scope). | Pass |
| IV. Platform layer | The platform boundary test stays; the feature boundary test adds a stricter rule for the logic. The two screen-on mechanisms become one platform type keeping each OS technique (R9). | Pass |
| V. Private and safe | No network change; the live server is not touched. | Pass |
| VI. Portable | Settings file and location unchanged. | Pass |
| VII. Tested and readable | This spec's goal; no new dependency; each step tested. | Pass |

Re-check after design: pass. No deviation to justify.

## Project Structure

### Documentation (this feature)

```text
specs/20261221-204822-code-structure/
├── spec.md, research.md, diagnosis/, checklists/
├── plan.md              # this file
├── data-model.md        # features, events, commands, edits, notes, facts
├── contracts/feature.md # the feature and router contract, the checks
├── quickstart.md        # automated checks, measurements, regression pass
├── measurements.md      # written during the regression pass
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
app/src/
├── main.rs, cli.rs, log.rs, stats.rs, present_log.rs, icon.rs
├── app.rs                 # App: the router (winit ApplicationHandler, inputs → Msg, executors)
├── core/                  # Logic trait, Ctx, Facts, Out, Note, Msg, route(), the queue; tests
├── services/              # device hub (sources.rs), screen hub (screens.rs), audio monitor/bridge
├── panels/                # what the Record and Stream panels share (from panel_common.rs + R2)
├── features/
│   ├── window/            # logic.rs, io.rs, ui.rs (placement, frame, cursor folded in)
│   ├── appearance/        # theme and language
│   ├── tray/  power/  notices/
│   ├── preview/  bubbles/  backdrop/  view/
│   ├── preview_audio/  inputs/  sounds/
│   ├── screenshot/  hotkeys/
│   ├── device_source/  screen_source/  source_tabs/
│   ├── recording/  live/  access/
│   └── settings_panel/
├── render/                # unchanged (video thread)
└── ui.rs                  # generic Slint helpers only

app/tests/
├── platform_boundary.rs, i18n.rs, contrast.rs   # unchanged
└── feature_boundary.rs                           # new (FR-015, FR-016, SC-003)

crates/platform/src/power.rs   # awake.rs folded in (R9)
```

**Structure Decision**: one folder per feature under `app/src/features/`, each with
`logic.rs`/`io.rs`/`ui.rs` (data-model "Feature"). Existing files move with `git mv` so history
follows. The library crates keep their layout; only the platform's screen-on code and the
visibility of their items change.

## Design decisions

1. **Contract** ([contracts/feature.md](contracts/feature.md), research R7): `handle(event, &Ctx)
   -> Vec<Out<Command, Edit>>`, `Out::{Do, Save, Tell}`; time, settings, facts and OS in `Ctx`.
2. **One queue** (R7, R8): first in, first out, drained after each input; no re-entrancy; the
   router never calls a feature from inside another. Today's nested orders are kept by the routing
   table and tested (R8).
3. **Hubs stay services** (R1, option A): the device and screen hubs keep their design and tests,
   called by executors; their synchronous answers come back as events.
4. **Settings** only through `Save(Edit)` applied by the router in order (FR-006); `Edit::apply`
   is pure and tested.
5. **Timers** only through `next_wake` + `Tick` (FR-007); the 1 s tick becomes `Tick` to the
   features that ask for a 1 s wake (recording, live, power, preview), in today's order (R8 case 7).
6. **Interface**: `ui.rs` binds callbacks that only build an event (FR-009); the two that do more
   today (`prefs.on_opened` reading autostart, `record.on_source_moved` editing the model) move
   the work into an executor and the logic. The Record and Stream panels' shared callbacks are
   bound by one macro in `panels/` (Slint globals cannot share an interface; hygiene B3).
7. **Sound split** (FR-013): `Sound` becomes three executors (preview audio, inputs, event
   sounds) sharing the audio monitor and bridge in `services/`. The preview's output reaches the
   event sounds as a fact.
8. **Device source merged** (FR-012): one hold per consumer, one `START_WAIT`; the live's reset of
   `missing` on prepare (live_device.rs:104) is kept for the live only, behind the consumer, so
   behavior stays as on `main`, with a note to #10c.
9. **Screen source**: paired per-consumer methods become one method taking the consumer.
10. **Screens kept on** (R9): one feature, union rule, one platform type.
11. **Quit** (FR-010): `Msg::Quit` to every feature; exit when all `quit_ready()`; recording and
    live keep their limits as wake times. Order: recording first, then live (R8 case 6).
12. **Visibility and lints** (FR-014): `[lints]` in the library crates with `unreachable_pub =
    "warn"` and clippy `allow_attributes_without_reason = "warn"` (CI runs `-D warnings`);
    `pub(crate)`/`pub(super)` inside `app`. The four stale `allow(dead_code)` in screens.rs and the
    two unused theme values go.
13. **Faults kept** (FR-001, spec Edge Cases): a moved fault keeps a `// #10c:` comment naming the
    diagnosis entry, and its test (where one exists) stays as it is.

## Steps

Each step builds, passes clippy and every test, and is one commit (or a few) on the branch. Tests
move with their code; the test count is written in the handoff after each step.

| # | Step | Covers |
|---|---|---|
| 1 | Hygiene with no structure change: stale `allow`s (screens.rs), unused theme values, `typed_mbps`/`chosen_device`/`START_LIMIT`/`QUIT_LIMIT`/`who()` once, the glow values test, `[lints]` and `pub(crate)` in the library crates | FR-012 (part), FR-014 |
| 2 | `core/`: `Logic`, `Ctx`, `Facts`, `Out`, `Note`, `Msg`, `route`, the queue and its tests; `App` gets the router with no feature yet; `feature_boundary.rs` (boundary, coverage, fields; fields list starts with today's and shrinks each step) | FR-003, FR-008, FR-015 |
| 3 | Leaf features: `appearance`, `tray`, `power` (with the platform merge), `notices`, `settings_panel` | FR-002, FR-009, FR-012 (screen-on) |
| 4 | `hotkeys` (actions become an enum; `platform::Hotkeys` to io), `screenshot` (PNG and worker to io) | FR-002, FR-011 |
| 5 | `window` (placement, fullscreen, snap, cursor, UI pacing) | FR-002 |
| 6 | `preview`, `bubbles`, `backdrop`, `view`; relist, wake and access timing out of `tick` | FR-002, FR-007, R8 cases 2-3, 7 |
| 7 | Sound split: `preview_audio`, `inputs`, `sounds`; `services/` audio | FR-013 |
| 8 | `device_source` (merged), `screen_source`, `source_tabs`; hubs to `services/` | FR-012, R8 cases 1, 4 |
| 9 | `recording` with its panel; `panels/` gets the shared audio and quality code | FR-002, FR-012 |
| 10 | `live` and `access` with the Stream panel on the shared panel code; one stats shape | FR-002, FR-012 |
| 11 | Quit as a router step; the last `App` fields and methods go; `App` field list = the allowed one | FR-008, FR-010, SC-003 |
| 12 | Coverage pass: every `Event` variant tested, every R8 order tested; the scratch check (quickstart §2) | FR-016, SC-004, SC-006 |
| 13 | Linux half (card on the Linux PC): measurements §3 and regression pass §4 | SC-001, SC-002 |
| 14 | The card moves to the Windows PC; Windows half: §3 and §4 | SC-001, SC-002 |
| 15 | CI green; push; pull request | SC-007 |

Steps 3-11 follow the diagnosis's order (architecture.md §5.6): leaves first, then the features
others depend on, then the two largest (recording, live). While a feature has not moved yet,
`App` keeps its old code beside the router: a `Msg` for an unmoved feature goes to the old method,
so the app works after every step.

Development happens on the Windows PC (the maintainer's, with no card) with the Linux PC checked
over SSH at the end of steps 3, 6, 8 and 10 (build, tests, a short preview run with the card),
so a Linux-only break shows early.

## Risks

| Risk | Answer |
|---|---|
| A nested order changes a result | R8 lists them; each has a router test written before the move (step 2 or the step that moves it). |
| A step grows too large to review | The step may be split into commits per feature; each still builds and tests green. |
| A moved fault is "fixed" by accident | The `// #10c:` note and the regression pass against `main`, fault included. |
| The Linux build breaks unseen | SSH checks after steps 3, 6, 8, 10; CI on both systems at the end. |
| The boundary test is too strict for a data type | The allow list in the test names the type and why. |

## Complexity Tracking

No constitution violation; nothing to justify.
