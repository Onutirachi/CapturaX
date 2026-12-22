# Handoff history: Code Structure

Finished sessions moved out of [handoff.md](handoff.md).

## 2026-12-21 to 2026-12-22: diagnosis, spec, plan, tasks

- Six read-only reviews of `main` at `8a2fa9d`: architecture, hygiene, the two roadmap bugs
  (both reproduced), media, audio and platform, live. Reports in diagnosis/.
- Roadmap: #10b narrowed to the structure; new #10c Reliability and #10d Compatibility with the
  decisions in the handoff; Design system renumbered #10e (and #17's dependency).
- spec.md, research.md, checklists/requirements.md.
- 2026-12-22: spec approved; clarifications on latency and the regression pass; card location;
  plan, data model, contract, quickstart, research R7-R9 (router sources checked).
- 2026-12-22: tasks.md from the plan's 15 steps (56 tasks).

## 2026-12-22: steps 1-2 (T001-T009)

- T001 baseline (`8a2fa9d`: 1191 passed, 11 ignored; `App` 81 fields, listed in
  `app/tests/feature_boundary.rs`).
- T002 stale allows and theme values; T003 `typed_mbps`/`chosen_device` in `panel_common.rs`,
  `START_LIMIT` once in `recording.rs` (re-exported by `live.rs`), `QUIT_LIMIT` two values with a
  note, `screens::Consumer::name()` for `who()`; T004 `app/tests/glow_values.rs`; T005 `[lints]`
  in the six library crates, 263 items to `pub(crate)`/`pub(super)`, Windows and Linux.
- T006-T008: `core/{mod,router,route,proxy}.rs`, router tests with two fake features,
  `features::All`, `App::dispatch` + `App::legacy_event`, the router's wake time in
  `about_to_wait`. T009 `app/tests/feature_boundary.rs` (deny list, event coverage, `App` fields).
- Release build green; manual run on Windows after step 2 (maintainer): normal, no warning or error.
- Decisions of that session: the router is generic over a `Features` trait so its tests use fakes;
  `Msg::Tick`/`Msg::Quit` are spread into each feature's message and queued; `Turn::step` is the
  one way a feature's outs are carried out; `core::Proxy` wraps winit's proxy (`send_event` takes
  any `Into<Msg>`); `mod core` keeps `#[expect(dead_code, reason)]` until the contract is used
  whole; `Note::Probe`/`Facts::probe` only under `cfg(test)`; `Os::CURRENT` reads
  `platform::IS_WINDOWS`; `APP_FIELDS` must shrink.

## 2026-12-22: step 3, leaf features (T010-T015)

- T010 `appearance`: `theme.rs`, `i18n.rs` moved to `features/appearance/logic/` (their system
  reads, `sys_locale` and `platform::theme`, to `io.rs`); theme pick, system theme and language
  pick as events; the language switch's stage timing in `io.rs`, the "switch to first image"
  timing on `Ui` (`time_switch`, `take_switch`, `time_language_stages`).
- T011 `tray`: icon create/remove, labels, activity (tray icon and taskbar button); publishes
  `Facts::tray_shown` (read by `App::close` and the hidden start).
- T012 `power`: one rule (`power::logic::want`), the union of `hold_display` and `update_awake`,
  tested for every case of both; `crates/platform/src/awake.rs` and its two OS files folded into
  `power.rs` (`DisplayHold::new(reason)` + `keep_surface(window)`; Linux: bus inhibit plus the
  Wayland surface inhibitor, which keeps its window alive until it is destroyed; Windows: one
  power request, `windows` crate only; `windows-sys` lost its `Power` and `SystemServices`
  features).
- T013 `notices`: `notices.rs` moved to `features/notices/logic.rs`; settings notices are data
  (`Notice` enum) and their texts, like the event notices', are read in `ui.rs`; focus, the event
  notice shown, its serial and the unseen live end live in the feature; `Note::ShowNotice` is the
  way in (App's `event_notice` tells it).
- T014 `settings_panel`: Start in fullscreen, Start with the system (the executor reads autostart
  when the panel opens, FR-009), notification position, the Folders rows and dialog. The Language
  and Theme selects are bound by `appearance::ui::bind`, Keep in tray by `tray::ui::bind`.
- `App::drain` runs at the end of `about_to_wait`, so a message queued outside a drain (window
  events, timers) is handled before the loop waits.
- Boundary test: `PLATFORM_DATA` now matches whole paths (`tray::Activity`, the one entry).
- T015 Linux (`44f718b`): fmt and clippy clean, 1215 passed, 10 ignored, release build green; a
  12 s release run with the card: system theme read by `appearance`, the card playing (first
  frame 0.45 s after open), `display: kept on (preview)` and the screen saver's hold taken
  (`power`), no warning or error of ours (the usual `sctk_adwaita` line only).
