# Handoff: Code Structure

**Updated**: 2026-12-22 (T001-T009) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1 and 2 are done (T001-T009, plan steps 1-2): the hygiene, the contract (`app/src/core/`),
the router in `App` with every event still going through `Msg::Legacy`, and the boundary test.
No feature has moved yet. Earlier sessions: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |

Linux after T005: clippy clean, 1174 passed, 10 ignored (fewer Windows-only tests).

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

## Done in the last session (2026-12-22)

- T001 baseline; T002 stale allows and theme values; T003 `typed_mbps`/`chosen_device` in
  `panel_common.rs` (taking the range or the source), `START_LIMIT` once in `recording.rs`
  (re-exported by `live.rs`), `QUIT_LIMIT` two values with a note, `screens::Consumer::name()`
  for `who()`; T004 `app/tests/glow_values.rs` (checked to fail on a changed value); T005
  `[lints]` in the six library crates, 263 items to `pub(crate)`/`pub(super)` by the compiler's
  fix, Windows and Linux (the Linux half applied over SSH, then the clone synced).
- T006-T008 in one commit (the contract has no user before the router and `App` take it):
  `core/{mod,router,route,proxy}.rs`, router tests for every guarantee with two fake features,
  `features::All` (empty), `App::dispatch` + `App::legacy_event` (today's `user_event` body,
  moved unchanged), the router's wake time in `about_to_wait`.
- T009 `app/tests/feature_boundary.rs`: deny list, event coverage, `App` fields (83 = the
  baseline's 81 + `router`, `features`); checked to fail on a scratch feature (file and line).
- Release build green. Manual run on Windows after step 2 (maintainer, 2026-12-22): live of a
  screen, recording of a screen, preview hidden and shown (C920), two screenshots, quit; normal to
  the maintainer, no warning or error in the log.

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
- The agent (T006-T008): the router is generic over a `Features` trait (`spread`, `handle`,
  `publish`, `next_wake`, `quit_ready`) so its tests use fakes; `Msg::Tick`/`Msg::Quit` are
  spread into each due/every feature's own message and queued (FIFO), so facts are rebuilt after
  each feature's handle. `App::dispatch` pops the queue and hands `Msg::Legacy` to the old code,
  everything else to `router.handle`. `Turn::step(logic, event, ctx, run, wrap)` is the one way a
  feature's outs are carried out.
- The agent: `core::Proxy` wraps winit's proxy with the same `send_event` (any `Into<Msg>`, so
  every old call site is unchanged) and a small `Closed` error (clippy `result_large_err`).
- The agent: `mod core` carries `#[expect(dead_code, reason)]` until the features use the whole
  contract, and the `Tell` arm an `expect(unreachable_code)` while `Note` has no variant outside
  tests; both fail the build once nothing is left to expect, so they cannot go stale. `Note::Probe` and
  `Facts::probe` exist only under `cfg(test)`. `Os::CURRENT` reads `platform::IS_WINDOWS`
  (`cfg!` is not allowed outside the platform crate).
- The agent: the boundary test's `PLATFORM_DATA` allow list starts empty; a feature that needs a
  platform data type adds it with its reason. `APP_FIELDS` must shrink: a field gone from `App`
  fails until it leaves the list.

## Open questions

- None.

## Next step

Phase 3, step 3 (leaf features): T010 `appearance`, then T011 `tray`, T012 `power`, T013
`notices`, T014 `settings_panel`; at the end of step 3 the Linux check over SSH (build, tests,
a short preview run with the card) and the test count in the table above. Ask the maintainer
for a go before any foreground run.
