# Handoff: Direct Link Live

**Updated**: 2026-12-10 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

## State

The spec is committed. `/speckit-plan` wrote plan.md, research.md (R1–R20, probes P1–P6),
data-model.md, contracts/ (http, live, platform, settings-file, stats) and quickstart.md, and
changed spec FR-008 (Linux portal casts) and SC-007 (UPnP tested on a fake router); all
committed after the maintainer's review. Also committed on this branch: the constitution
amendment 1.3.0 and the recording's wasapi2sink note. `/speckit-tasks` wrote tasks.md (78 tasks,
T001–T078), committed. Nothing is pushed.

## Done in the last session (2026-12-10, `/speckit-implement` T001 and the agent's probes)

- T001: `crates/live` (empty modules), workspace member, `app` dependency, the platform boundary
  test covers it; fmt, clippy, tests pass on Windows and CachyOS; `cargo deny` passes.
- T008 (P4): 38 UPnP files in `crates/live/tests/data/upnp/` (folder `-text` in
  `.gitattributes`). T009 (P5): address dumps in `crates/platform/tests/data/net/`; no global
  IPv6 on either PC, so the IPv6 pick has only a synthetic input; R13 and contracts/platform.md
  gained "not tentative".
- T004 (P1a) and T006 (P2) run and recorded in [measurements/probes.md](measurements/probes.md).
  P1a failed (`mp4mux streamable` writes one `moof` per track); the maintainer chose
  `isofmp4mux` (2026-12-10): research R2, R3, R20, plan, contracts/live.md and tasks T005, T014,
  T015 updated. AMF in `ultra-low-latency` ignores `gop-size` and relies on `isofmp4mux`'s key
  requests (R3). The CachyOS test PC got a full `pacman -Syu` and `gst-plugin-isobmff`.
- T002 (`windows-sys` network features) and T003 (the `viewer/` project: TypeScript 5.9, `tsc`
  into `viewer/dist` (committed, `!/viewer/dist/` in `.gitignore`), CI job `checks` builds it and
  fails on uncommitted compiled files, new ones included, with `git status`, not `git diff`).
- Committed: `feat(live): add the live crate`, `docs(direct-link): record probes P1a, P2, P4 and
  P5`, and the muxer decision.

## Done in the session before (tasks)

- `/speckit-tasks`: tasks.md in the recording's format. Choices made there: UPnP lands in US3,
  so US1 runs on the maintainer's network shape (STUN address, amber No UPnP tag); the Stream
  panel reuses the Record panel's rows through a shared module `app/src/panel_common.rs`; the
  server probe (SC-008) is a Python script in `tools/live-probe`; sleep is detected by a
  wall-clock jump between ticks (no OS call); probe P4 is the collection of router descriptions
  and SOAP answers into `crates/live/tests/data/upnp/`.

## Done two sessions before

- `/speckit-plan`. Checked on the PCs: `isofmp4mux` (the spike's muxer) is in the Windows
  GStreamer but **not packaged for CachyOS**, so the plan uses `mp4mux streamable` (already used
  by the recording) and probe P1 confirms it; `isofmp4mux` is the fallback.

## Decisions (confirmed by the maintainer, 2026-12-10)

- UPnP is tested only against a fake router in the automated tests: no network with a UPnP
  router is available (spec SC-007, quickstart §5, research R14 and P4 updated).
- Changes during a live need Apply (short pause, pages resume by themselves); only volumes
  apply at once (spec D8, kept).
- Live = the recording's pipeline with a stream output (`crates/record`), one mixed AAC track at
  128 kb/s; the server and network code in a new crate `crates/live` (R1–R3).
- Server on std threads with `httparse` and one dual-stack socket (`socket2`) (R6).
- Password: one `POST /api/key` route mints a viewer key carried as `?k=` (R9); the only non-GET
  route, justified.
- Viewer page: TypeScript in `viewer/`, compiled by `tsc`, output committed, CI checks it (R7).
- Own small UPnP client (IPv4 mapping and IPv6 pinhole, leases, cleanup list in
  `capturax.toml`) and own STUN request (R14, R15).
- A lower live resolution or frame rate is made in the live's pipeline; the device keeps the
  preview's mode (R10). Live bitrate table: about 6 Mbps at 1080p60 (R10).
- Screens and windows on Windows shared through a new screen hub; Linux portal casts are not
  shared (spec FR-008 updated) (R12).

- `/speckit-analyze` findings fixed (2026-12-10): Access cards show their next action as one
  button only where the app can fix it (**Settings** on Port closed and the red No UPnP; CGNAT
  none, its next action is the selector) (spec Clarifications, FR-013, constitution II); the
  router openings never delay Go live's 2 s (FR-019, R14, R16); the popover's Copy link runs
  Access's check when the address is unknown (FR-002); a second consumer of a shared screen
  session gets the session's size as Native, never scaled up (R12); notice texts in FR-033 and
  FR-036; the server probe is a Rust example, not Python.
- No server is built into the app: the Server link choice, the CGNAT card's Server button and
  every server action appear only once the user sets a server that accepts them; hidden, not
  grayed; the settings' server fields are always visible (product.md F36, roadmap #12).

## Open questions

- Whether to commit the spike's code on `spike/live-delay` (reference only, never merged) or drop
  the worktree `D:\Arquivos\Projetos\CapturaX-spike`; the plan took what it needed. Keep it at
  least until probe P1b (T005), which reuses its server and page.

## Next step

1. The maintainer's grouped session: T005 (P1b: the spike's `isofmp4mux` page in Chrome, Edge,
   Firefox and on the iPhone, MMS then forced HLS) and T007 (P3, Windows firewall prompt); T010
   (P6, captures the screen) in the same sitting if possible.
2. Phase 2 from T011 (T011, T012, T016, T019, T020 do not wait for the probes left).
