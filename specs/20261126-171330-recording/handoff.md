# Handoff: Recording

**Updated**: 2026-12-01 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Spec approved and committed (`docs: add the recording spec`). Plan written on 2026-12-01
(plan.md, research.md, data-model.md, contracts/, quickstart.md), not yet reviewed by the
maintainer and not committed. No code yet.

## Done in the last session

- `/speckit-plan`. Quick probes run while researching (research.md, top): the GStreamer elements
  registered on Windows and CachyOS; `mp4mux` writes per-track titles (`trak/udta`) and a killed
  fragmented recording keeps its fragments; the KDE portal's ScreenCast version and modes.
- Key decisions: device shared through a `tee` tap + source hub (R1); one monotonic clock with a
  rate follower per audio source (R2); `mp4mux` `first-moov-then-finalise` (R3); encoder table
  validated at start, order "presenting GPU's vendor, then NVIDIA, AMD, Intel", software H.264
  only (R4); recordings always limited range (R6); WGC through `d3d12screencapturesrc` (R7);
  the feeder repeats the last frame (R8); the portal with a restore token on Linux (R9); Windows
  System = one process-loopback include stream per app, summed (R10); Linux System = an
  app-owned virtual sink linked to the apps (R11). New crate `crates/record`.

## Decisions

All recorded in spec.md (Clarifications), product.md, and now plan.md / research.md. Small visual
issues found later go to roadmap #17 (UI review), not back to the mockup (maintainer,
2026-11-26).

## Open questions

None. Decided on 2026-12-01 and written into the spec's Clarifications, FR-010, FR-011a, FR-041,
SC-011 and product.md F5: no own X11 list (the "not available" state where the desktop has no
picker; X11 out of the acceptance); windows recorded without title bar by default with a **Title
bar** switch on the Windows tab; Windows system sounds in no track.

## Next step

Maintainer validates the plan; then commit it (`docs: add the recording plan`) with the spec and
product.md changes and this handoff, then `/speckit-tasks`. The first tasks are
the probes P1–P6 (quickstart.md), before the code that depends on them.
