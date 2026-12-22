# Handoff: Code Structure

**Updated**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

The diagnosis is done ([diagnosis/](diagnosis/), [research.md](research.md)) and the spec is
approved (2026-12-22). The plan is written ([plan.md](plan.md), [data-model.md](data-model.md),
[contracts/feature.md](contracts/feature.md), [quickstart.md](quickstart.md), research R7-R9),
approved (2026-12-22). Tasks written ([tasks.md](tasks.md), T001-T056). No code yet.

## Done in the last session

- Six read-only reviews of `main` at `8a2fa9d`: architecture, hygiene, the two roadmap bugs
  (both reproduced), media, audio and platform, live. Reports in diagnosis/.
- Roadmap: #10b narrowed to the structure; new #10c Reliability and #10d Compatibility with the
  decisions below; Design system renumbered #10e (and #17's dependency).
- spec.md, research.md, checklists/requirements.md.
- 2026-12-22: spec approved; clarifications on latency and the regression pass; card location;
  plan, data model, contract, quickstart, research R7-R9 (router sources checked).
- 2026-12-22: tasks.md from the plan's 15 steps (56 tasks).

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions: reopen only a source
  that had played, **Reconnecting** + **Try again**, 1 s / 2 s / 5 s, preview gives up after 60 s,
  recording and live keep trying; 100 ms late-frame tolerance for file recordings).
- The maintainer (2026-12-22): spec approved as written; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001). The card is on the
  Linux PC now: Linux half first, then the card moves once to Windows.
- The maintainer (2026-12-22): plan approved; one screen-on request on Windows instead of two is
  accepted (research R9).
- The agent: order #10b → #10c → #10d → #10e (the fixes build on the new structure; the design
  system is independent).
- The agent (tasks): `QUIT_LIMIT` stays two values (recording 5 s, live 3 s; one would change
  behavior); only `START_LIMIT` (5 s in both) becomes one.
- The agent: device and screen hubs stay executor-side services (research R1); behavior,
  faults included, stays as on `main` (FR-001).

## Open questions

- None.

## Next step

`/speckit-implement` from T001 (baseline test count and `App` field list), then Phase 2
(T002-T009). Measurements and the regression pass come at the end, Linux half first with the card
where it is (T046-T049), then the card moves once (T050), then the Windows half (T051-T053).
