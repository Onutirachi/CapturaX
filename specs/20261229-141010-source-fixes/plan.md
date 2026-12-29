# Implementation Plan: Source Fixes

**Branch**: `feat/20261229-141010-source-fixes` | **Date**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Status**: Approved (maintainer, 2026-12-29)

**Input**: Feature specification from `specs/20261229-141010-source-fixes/spec.md`

## Summary

Every item was read again in its source and in our code; five faults were made to happen on purpose (research R0) and none was proven false. Each gets the
smallest fix in the structure there is: mostly one more case in a rule that exists. The exceptions in size are FR-010 (windows before 11 24H2 change
their way of capture) and FR-011 (the preview's drawing order, measured before any code). Decisions and sources: [research.md](research.md);
values: [data-model.md](data-model.md); changed rules: [contracts/rules.md](contracts/rules.md).

## Questions for the maintainer

Answered on 2026-12-29, all as recommended; written into the spec.

| # | Question | Answer |
|---|---|---|
| 1 | FR-012: from how much is an input's time wrong? Our tracks cut sound over 200 ms late, so with Chromium's 500 ms a device wrong by 200 to 500 ms stays silent | 200 ms |
| 2 | FR-010: windows before 11 24H2 change to our own capture, never tried there. With GStreamer's as the way back when ours does not start? | yes, with the way back |
| 3 | FR-007: the first app closes or dies while a second start waits: does the second open? | yes |
| 4 | Found beside FR-017: the screenshots' cleanup can delete a recording's copy still being written, when both use one folder. Here? | yes |
| 5 | Found beside FR-020: a router that restarts with another control address is not searched again in that live, and an opening it calls another's is asked for at every start. Here? | yes |

## Technical Context

**Language/Version**: Rust 1.99, edition 2024; TypeScript for `viewer/`

**Primary Dependencies**: as on `main`; versions updated by FR-023. No new dependency.

**Storage**: the settings file, unchanged in form

**Testing**: `cargo test --workspace`, `node --test` for the viewer, simulated routers, lookup servers, portal and dialogs

**Target Platform**: Windows 10 and 11, Linux (tested on CachyOS, KDE Wayland)

**Project Type**: desktop app (Cargo workspace: `app` and `crates/*`) with a viewer page

**Performance Goals**: preview medians within 1 ms of `main` (SC-006); no more lost frames at 1080p60 and 4K60 (SC-004)

**Constraints**: raw pictures waiting ≤ 200 MB, and ≤ 0.25 s in a live; address lookup ≤ 3 s; quitting waits ≤ 1 s for the clipboard

**Scale/Scope**: 26 requirements over most crates; no new setting; one new notice text and one line in the app sound sheet

## Proof

What each fix rests on, with file, line and quote, is under its item in [research.md](research.md). What is **assumed**:

| What | Ours | Proof | If it is false |
|---|---|---|---|
| Our window capture works on Windows 10 and 11 23H2 | FR-010 | assumed | windows could not be recorded there; question 2's way back covers it |
| Late frame of up to one refresh at 60 Hz (about 17 ms) | FR-011 | assumed, measured first | FR-011 is dropped, no code |
| Raw pictures: 200 MB, 0.25 s | FR-016 | assumed; equal to OBS's 16 pictures at 4K, and inside its 6 to 16 at 60 FPS | frames lost in short stalls at 1440p and 4K; SC-004 shows it |
| A live's first frame comes in under 0.25 s | FR-016 | assumed, measured in step 6 | a false "encoder overloaded": the first fill leaves the lost count |
| Lost app sound returns within 10 s | FR-002 | assumed, measured on the Linux PC | the steps change |
| A duplex device links by its serial number | FR-013 | WirePlumber 0.5.8's source; assumed for the PC's version | the wrong input would be recorded: duplex left out |
| A gateway answers when asked directly | FR-019 | Tailscale's remark; assumed for the maintainer's router | nothing lost: the search of today goes on |
| Read tries of 2 s, save tries every 5 s, accept pause of 1 s | FR-005 to FR-007 | assumed | a longer hold shows the notice; nothing is lost |
| Two sends and 1.5 s for each lookup server | FR-021 | assumed; the RFC's 39.5 s is too long for a link | the address stays unknown on worse networks, as today |
| 0.5 s alive on Wayland after a copy | FR-022 | assumed, tried on the Linux PC | the copy may be lost, as today |
| Windows refuses a capture option; a device has wrong times | FR-009, FR-012 | assumed: only other projects' code says so | a guard never used |
| 31 and 77 Mbps over 60 frames a second | FR-018 | assumed, today's proportion | larger or smaller files at 120 FPS |

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
|---|---|---|
| I. Preview latency | Budget: medians within 1 ms of `main`, alone and while recording, by the app's own `--stats` (quickstart §4). Only FR-011 touches the frame path, and only if it lowers it. | Pass |
| II. Simple by default | No option. The new texts are one notice and one line. | Pass |
| III. One native pipeline | Limits of an existing queue; our own window capture exists since #10a. | Pass |
| IV. Platform layer | Pipes, portal, clipboard and audio stay in `crates/platform`. | Pass |
| V. Private and safe | The lookup keeps its moments, servers and content; it may be sent twice. A public gateway is never asked. | Pass |
| VI. Portable | The settings file is written less often when in doubt, never moved. | Pass |
| VII. Tested and readable | A test per fix (FR-026); no new dependency. | Pass |

Re-check after design: pass.

## Project Structure

### Documentation (this feature)

```text
specs/20261229-141010-source-fixes/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, handoff.md
├── contracts/rules.md
├── measurements.md  # written during the checks
└── tasks.md         # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.lock, deny.toml, .github/workflows/ci.yml   # FR-023 to FR-025
app/src/
├── main.rs                      # order of claim and load, clipboard at quit
├── features/device_source/, preview/     # FR-001
├── features/inputs/             # FR-002
├── features/live/router.rs      # FR-020
├── features/screen_source/, services/screens.rs, panels/   # FR-009, FR-010
├── features/recording/, live/, notices/, screenshot/       # FR-015, FR-017, texts
└── render/                      # FR-011, if measured
app/ui/, app/lang/pt-BR/
crates/
├── settings/src/                # file.rs, store.rs
├── platform/src/                # single_instance.rs, clipboard.rs, screencast.rs, files.rs, windows/, linux/
├── record/src/                  # pipeline.rs, name.rs, bitrate.rs
├── capture/src/screen.rs        # FR-009
└── live/src/                    # upnp.rs, stun.rs
viewer/src/                      # new retry.ts; player.ts, main.ts; dist/ rebuilt
```

**Structure Decision**: no new crate or feature; one new file, `viewer/src/retry.ts`.

## Design decisions

1. **A new record after No signal** (R1), not the old one: the preview keeps its 60 s limit.
2. **The app reopens lost System and app sound** (R2) with the steps devices use, on the same track, so silence fills the gap by the existing rule.
3. **One wait rule for the page** (R3), for the stream and the updates; the status is asked before the updates open again.
4. **Unreadable is not damaged** (R6), and then the app uses its existing memory-only mode.
5. **An unsaved change stays marked** (R7), with a pause between tries.
6. **Only quitting releases the instance's name** (R8); the claim comes before the settings are read.
7. **Exclusive mode falls back for every error but a device that left** (R15), which has its own reopening, still exclusive.
8. **One limit in bytes and time for waiting pictures** (R17), so that common sizes keep their second.
9. **A partial copy goes only by its exact name, beside its recording, after 60 s without writes** (R18).
10. **Update first, add when refused** (R20): the renewal that works does not change.
11. **An advisory check of its own, red, not required** (R24).

## Steps

Each step builds, passes clippy and every test, and is one commit or a few. Texts, contracts and docs come with their step.

| # | Step | Covers |
|---|---|---|
| 1 | Dependencies, `deny.toml`, the check | FR-023 to FR-025 |
| 2 | Settings and single instance | FR-005, FR-006, FR-007 |
| 3 | Device after No signal; lost app sound | FR-001, FR-002 |
| 4 | Viewer page | FR-003, FR-004 |
| 5 | Router and lookup | FR-019, FR-020, FR-021 |
| 6 | Recording: waiting pictures, partial copies, bitrate | FR-016, FR-017, FR-018 |
| 7 | Sound: wrong times, virtual inputs, exclusive mode, file dialog | FR-012 to FR-015 |
| 8 | Screens and windows: portal, refused options, pointer | FR-008, FR-009, FR-010 |
| 9 | Clipboard at quit | FR-022 |
| 10 | Linux checks over SSH; Windows checks without the maintainer | SC-001, SC-004, SC-007 |
| 11 | Foreground session: FR-011 measured on today's build, built if it is worth it, then the rest | FR-011, SC-006 |
| 12 | Independent reading against the sources; whole checks; push; pull request; CI | SC-008 |

In step 8 the refused options come before the pointer. Steps 2 to 9 depend on none of the others. Step 11's first measurement can be made at any time.

## Risks

| Risk | Answer |
|---|---|
| Windows before 11 24H2 lose window capture | The way back of question 2; listed as not tried. |
| 4K recordings lose frames in short stalls | SC-004 compares with `main`; if worse, the limit grows and the spec says so. |
| FR-011 harms the preview | Built only after the measurement; kept only by SC-006. |
| The exclusive mode's notice is titled "Device in use" for other reasons too | Kept, as FR-014 asks; its detail, "Exclusive mode unavailable", is right. |
| A second start stays unseen for up to 20 s when the first hangs while loading | Accepted, as Chromium: it never opens a second app. |
