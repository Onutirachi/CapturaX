# Handoff: Direct Link Live

**Updated**: 2026-12-10 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

## State

The spec is committed. `/speckit-plan` wrote plan.md, research.md (R1–R20, probes P1–P6),
data-model.md, contracts/ (http, live, platform, settings-file, stats) and quickstart.md, and
changed spec FR-008 (Linux portal casts) and SC-007 (UPnP tested on a fake router); all
committed after the maintainer's review. Also committed on this branch: the constitution
amendment 1.3.0 and the recording's wasapi2sink note. `/speckit-tasks` wrote tasks.md (78 tasks,
T001–T078), not yet committed. Nothing is pushed.

## Done in the last session

- `/speckit-tasks`: tasks.md in the recording's format. Choices made there: UPnP lands in US3,
  so US1 runs on the maintainer's network shape (STUN address, amber No UPnP tag); the Stream
  panel reuses the Record panel's rows through a shared module `app/src/panel_common.rs`; the
  server probe (SC-008) is a Python script in `tools/live-probe`; sleep is detected by a
  wall-clock jump between ticks (no OS call); probe P4 is the collection of router descriptions
  and SOAP answers into `crates/live/tests/data/upnp/`.

## Done in the session before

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

## Open questions

- Whether to commit the spike's code on `spike/live-delay` (reference only, never merged) or drop
  the worktree `D:\Arquivos\Projetos\CapturaX-spike`; the plan took what it needed. Keep it at
  least until probe P1b (T005), which reuses its server and page.

## Next step

The maintainer reviews tasks.md; then commit it, `/speckit-analyze`, and, after explicit
approval, `/speckit-implement` from T001 (probes T004, T006, T008, T009 by the agent; T005, T007
and T010 need the maintainer).
