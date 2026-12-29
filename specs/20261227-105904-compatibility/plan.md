# Implementation Plan: Compatibility

**Branch**: `feat/20261227-105904-compatibility` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Status**: Approved (2026-12-27)

**Input**: Feature specification from `specs/20261227-105904-compatibility/spec.md`

## Summary

Each finding gets the smallest fix that established projects support, in the structure there is. The sources the
diagnosis cited from memory were opened: 14 claims were wrong, and three requirements shrink or fall with them
(below). The black first frame has its cause: the capture and the pipeline use two Direct3D devices. Decisions and
sources: [research.md](research.md); records: [data-model.md](data-model.md); rules: [contracts/](contracts/).

## Answers of the maintainer (2026-12-27; in the spec)

| # | Requirement | Finding | Decided |
|---|---|---|---|
| 1 | FR-011, older interface | GStreamer already lists and opens those devices; the app shows one today | prove it, list its limits, no source of our own |
| 2 | FR-028, graphics memory only | no desktop does it | drop |
| 3 | FR-027, larger buffer on Linux | 2 gaps only at 8 times the processors' load | drop |
| 4 | FR-002, a live's largest picture | viewers also limit the height | 4096 on the longest side and the area of 4096 × 2304 |

## Technical Context

**Language/Version**: Rust 1.99, edition 2024; TypeScript for `viewer/`

**Primary Dependencies**: as on `main`. No new dependency. `ksni` 0.3 → 0.4; more features of `windows` (DXGI,
display configuration) and `x11rb` (`screensaver`).

**Storage**: settings gain `color_standard` per device

**Testing**: `cargo test --workspace`, the viewer's tests, pipeline tests with GStreamer's sources, simulated
routers, session bus and registry

**Target Platform**: Windows 10 and 11, Linux (tested on CachyOS, KDE Wayland)

**Project Type**: desktop app (Cargo workspace: `app` and `crates/*`) with a viewer page

**Performance Goals**: preview medians within 1 ms of `main` (SC-003); 0 frames lost between cards (SC-002)

**Constraints**: nothing waits in the preview's frame path; the sound gains at most 0.3 ms

**Scale/Scope**: 31 requirements over every crate; one new setting, two warnings, no new screen

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
|---|---|---|
| I. Preview latency | Budget: medians within 1 ms of `main`, alone and with a recording (quickstart §2). Video: only a matrix value and, for formats converted today, more threads. Sound: +0.27 ms computed. | Pass |
| II. Simple by default | One option, decided in the roadmap for a need no detection covers. No choice of card or encoder is added. | Pass |
| III. One native pipeline | One shader of ours for HDR: no GStreamer element keeps both normal content and highlights (research R6). | Pass, justified |
| IV. Platform layer | Cards, HDR, desktop services, gateway in `crates/platform`. | Pass |
| V. Private and safe | The lookup follows 1.5.0: same request, same moments. Router requests stay on the local network. | Pass |
| VI. Portable | The setting is in the same file. | Pass |
| VII. Tested and readable | A test per fix (FR-032); no new dependency. | Pass |

Re-check after design: pass.

## Project Structure

### Documentation (this feature)

```text
specs/20261227-105904-compatibility/
├── spec.md, research.md, data-model.md, plan.md, quickstart.md, handoff.md
├── contracts/       # interfaces.md, router.md, viewer-delay.md
├── measurements.md  # written during the final checks
└── tasks.md         # /speckit-tasks
```

### Source Code (repository root)

```text
app/src/
├── features/
│   ├── recording/, live/     # fitted size and its warning, overload, capture's card
│   ├── live/router.rs        # choice, tries, address changes
│   ├── access/               # lookup, two new rows
│   ├── preview/              # Color standard
│   ├── screen_source/        # the other way of capture; the card
│   ├── hotkeys/, tray/, bubbles/, notices/   # reason, late panel, tooltip, texts
├── panels/                   # the warning; unavailable sound
├── services/screens.rs       # fallback both ways
└── render/gpu.rs             # surface format, cards in the log
app/ui/, app/lang/pt-BR/
crates/
├── audio/src/                # resample.rs (sinc), new layout.rs
├── capture/src/              # screen.rs, session.rs, mode.rs, analysis.rs, device.rs
├── record/src/               # encoders.rs, pipeline.rs, new fit.rs
├── live/src/                 # upnp.rs, links.rs
├── platform/src/windows/     # gpu_capture.rs, new hdr.rs, new cards.rs, audio/
├── platform/src/linux/       # power, tray, files, hotkeys, pipewire, net
└── settings/src/model.rs
viewer/src/                   # edge.ts, player.ts; dist/ rebuilt
```

**Structure Decision**: no new crate or feature.

## Design decisions

1. **One device for capture and pipeline** (R1). First its effect on a real screen is counted, then fixed.
2. **One function fits sizes** (R2); the warning, the notice and the encoder use its result.
3. **Encoders come from the registry** (R3), the best one per format as today.
4. **The capture works on the encoder's card** (R3), kept only if measured better than on the screen's.
5. **Each way of capture falls back to the other, once** (R4).
6. **HDR is turned into standard range inside the capture** (R6): nothing after it changes.
7. **Color standard belongs to the card** (R8): one value, shown in both places.
8. **Sound: a short sinc that grows with the ratio, and a matrix by position that cannot distort** (R9). Surround
   heard in stereo gets quieter: 7.7 dB for 5.1.
9. **The page's delay grows by stalls and shrinks by quiet** (R11).
10. **The router's keeper is one loop**: search, ask, renew, move, each with its next time (R11).
11. **Linux services are asked by what they export**, not by the desktop's name (R10).

## Steps

Each step builds, passes clippy and every test, and is one commit or a few on the branch.

| # | Step | Covers |
|---|---|---|
| 1 | The black frame: count on a real screen (foreground), the test with real pictures, the shared device | FR-009, SC-004 |
| 2 | Encoders from the registry with card and limit; rate per maker | FR-001, FR-003, FR-007 |
| 3 | Fitted size, warning, notice; overload | FR-002, FR-002a, FR-008 |
| 4 | Capture on the encoder's card, no processor copy for AMD, fallback both ways | FR-004, FR-005, FR-006 |
| 5 | HDR and the preview's surface | FR-010 |
| 6 | Devices: older interface proven, ranges, threads | FR-011, FR-012, FR-015 |
| 7 | Color standard and the steadier range | FR-013, FR-014 |
| 8 | Resampler, channels | FR-023, FR-024 |
| 9 | Sound unavailable, both systems | FR-025, FR-026 |
| 10 | Viewer page | FR-016, FR-017 |
| 11 | Router and links | FR-018 to FR-022 |
| 12 | Linux desktops; hotkeys' reason; latency tooltip | FR-029, FR-031, FR-030 (rest) |
| 13 | Linux half of the final checks | SC-003, SC-010, SC-011 |
| 14 | Windows half, foreground part grouped | SC-001 to SC-006, SC-011 |
| 15 | CI green; push; pull request | |

Step 4 needs 1 and 2; 3 needs 2; 5 needs 4. Steps 6 to 12 depend on none of these nor on each other, except 7
after 6. Texts come with their step.

## Risks

| Risk | Answer |
|---|---|
| A real screen shows no black frame, so step 1 fixes only a hidden fault | The fix stays: it also removes older pictures shown late; the count goes to the measurements. |
| Capturing on the encoder's card loses frames for a screen of the other | Measured after step 5, in one foreground session with HDR: the card is chosen in one place, and HDR works on either. If it loses frames, the screen's card. |
| `videoconvert` restarts the encoder on a new color | Tested first in step 7; else the change waits for the next recording, and the spec says so. |
| All threads busy delay the preview | At most 4 there; SC-003 decides. |
| Quieter surround is taken for a fault | Told here and in the pull request. |
| Intel, old Windows and other desktops are only simulated | Listed as not tried (FR-032). |
| GitHub's machines have no graphics card | GPU tests skip there, as today, and run on the maintainer's PC. |
