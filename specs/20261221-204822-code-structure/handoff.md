# Handoff: Code Structure

**Updated**: 2026-12-25 (T055 done; only T056, the pull request, is left) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Everything is built and checked on both systems (T001-T055); only the pull request (T056) is left.
Tests on Windows: 1191 before, 1512 now, 11 ignored. Twenty-one features live in
`app/src/features/` (`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`,
`screenshot`, `window`, `preview`, `bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`,
`sounds`, `device_source`, `screen_source`, `source_tabs`, `recording`, `live`, `access`), each
with its logic, executor and interface where it has one; the shared services are in
`app/src/services/` (audio, apps, pipelines, cast, sources, screens), the panels' shared code in
`app/src/panels/`. The quit is one router step (T041). `App` (`app/src/app.rs`, 585 lines, no
`app/src/app/` folder) is the router: the queue and the facts, the features with their executors,
the window, its video thread, the shared services, the single-instance handle, the start sequence
and the router's own work (`Msg::Shell`: show the window, let it go, write the settings). `UserEvent`
and `Msg::Legacy` are gone; `app/src/ui.rs` keeps the Slint bridge and generic helpers. The
boundary test's `APP_FIELDS` is the final list, each field with its reason (SC-003). Earlier
sessions, the decisions of T010-T042 and the test count per step: [handoff-history.md](handoff-history.md).

## Done in the last session (2026-12-25)

- T055: the findings with no spec placed in the roadmap (below), `AGENTS.md` status, #10b done in
  the roadmap, this handoff shortened (the rest is in the history).

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions).
- The maintainer (2026-12-22): spec and plan approved; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001); one screen-on
  request on Windows instead of two is accepted (research R9).
  Linux half first, then the Windows half: both done, the card moved to the Windows PC.
- The maintainer (2026-12-22): the uncommitted `docs/roadmap.md` changes (UI review decisions,
  #19) are not part of this spec: never stage them here; they are committed with the UI review.
- The agent: order #10b → #10c → #10d → #10e; `QUIT_LIMIT` stays two values; device and screen
  hubs stay executor-side services (R1); behavior, faults included, stays as on `main` (FR-001).
- The maintainer (2026-12-25), the findings with no spec: into #10c the device *missing* mark that
  only the live clears and the shorter head wait when the server is nearly full; into #10d the reason
  in the window-only hotkeys notice and the larger PipeWire quantum on gaps; the "nice" ones stay in
  [research.md](research.md) (end of R6), in no spec.

## Open questions

None.

## Next step

T056, only when the maintainer asks: push, pull request, CI green on both systems (the flaky tests
listed in #10c may be rerun), squash merge per the project rules. The uncommitted UI review changes
in `docs/roadmap.md` are never staged here. After the merge, the next spec is #10c Reliability.

The card stays on the Windows PC. The maintainer's own settings file may still hold the card's old
HDMI input `{6a35270e-…}`; Windows now lists it as `{738879dd-9943-4095-9df1-6721bf0873bb}` (add the
input again in the panels).
