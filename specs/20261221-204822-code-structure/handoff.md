# Handoff: Code Structure

**Updated**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

The diagnosis is done ([diagnosis/](diagnosis/), [research.md](research.md)) and the spec is
approved (2026-12-22). The plan is written ([plan.md](plan.md), [data-model.md](data-model.md),
[contracts/feature.md](contracts/feature.md), [quickstart.md](quickstart.md), research R7-R9),
approved (2026-12-22). Tasks written ([tasks.md](tasks.md), T001-T056). No code yet.

## Baseline (T001, `8a2fa9d`)

- `cargo test --workspace`: 1191 passed, 0 failed, 11 ignored (Windows).
- `App` fields (81): options, process_start, store, ui, notices, window, video, inbox,
  video_started, window_gone, reopen_fullscreen, awake, test_video, preview, menus, audio_menus,
  record_devices, record_audio, record_quality, record_apps, stream_rows, monitor_devices,
  monitor_access, relisting, relist_queued, tick_at, info_at, display_hold, info_ready, tick_wall,
  screenshots, screenshot_at, screenshot_worker, hotkeys, picking_folder, relist_at, wake_over_at,
  audio_access_at, sources, screens, previewed, preview_feed, viewing, source, second, scene,
  backdrop, last_ui, refresh, monitor_refresh, monitor, resize, cursor, grab_cursors,
  placement_changed, awaiting_size, leave_fullscreen_at, snapped_rect, instance, tray, activity,
  tray_available, snap, snap_button, switch, language_stages, system_theme, focused,
  event_notice, unseen_end, event_notice_serial, sound, volume_wheel, ambient_wheel, recordings,
  lives, access, cards, portals, proxy, exit_code.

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
