# Handoff: Code Structure

**Updated**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

The diagnosis is done ([diagnosis/](diagnosis/), [research.md](research.md)) and the spec is
approved (2026-12-22). No plan and no code yet.

## Done in the last session

- Six read-only reviews of `main` at `8a2fa9d`: architecture, hygiene, the two roadmap bugs
  (both reproduced), media, audio and platform, live. Reports in diagnosis/.
- Roadmap: #10b narrowed to the structure; new #10c Reliability and #10d Compatibility with the
  decisions below; Design system renumbered #10e (and #17's dependency).
- spec.md, research.md, checklists/requirements.md.
- 2026-12-22: spec approved; clarifications on latency and the regression pass; card location.

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions: reopen only a source
  that had played, **Reconnecting** + **Try again**, 1 s / 2 s / 5 s, preview gives up after 60 s,
  recording and live keep trying; 100 ms late-frame tolerance for file recordings).
- The maintainer (2026-12-22): spec approved as written; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001). The card is on the
  Linux PC now: Linux half first, then the card moves once to Windows.
- The agent: order #10b → #10c → #10d → #10e (the fixes build on the new structure; the design
  system is independent).
- The agent: device and screen hubs stay executor-side services (research R1); behavior,
  faults included, stays as on `main` (FR-001).

## Open questions

- None.

## Next step

`/speckit-plan`. Check the router-pattern sources named in research R1; plan the steps so each
leaves the build and tests green; plan the regression pass with the card on the Linux PC first
(where it is), the Windows half after one move. Take the "before" measurements (glass-to-glass,
frame and drop counts) on `main` early, while the card is on Linux.
