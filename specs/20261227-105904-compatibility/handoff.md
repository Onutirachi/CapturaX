# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Spec and plan approved, tasks written ([tasks.md](tasks.md), T001 to T058). No code yet.

## Done in the last session

- The maintainer's four answers are in the spec: FR-011 (GStreamer's path proven, limits listed), FR-027 and FR-028
  dropped, FR-002 (a live's limit by side and by area). Plan set to Approved.
- Brought from the plan into the spec: no tag on an IPv6 link when the router's firewall is off (FR-022); an encoder
  whose bitrate cannot be held is left out (FR-003).

## Decisions

- In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
  distorting, HDR white at 240 of 255, Color standard shared by preview and Record.
- The comparison of the two graphics cards moved from the plan's step 4 to after step 5, to share one foreground
  session with HDR (T021).

## Open questions

None. T003's mockup will ask where the size warning and **Color standard** go.

## Next step

The maintainer's go for the implementation, then T001 to T005 in the background. The Linux PC must be on for T001 and
T002. T006 is the first foreground test (it captures the screen): ask first.
