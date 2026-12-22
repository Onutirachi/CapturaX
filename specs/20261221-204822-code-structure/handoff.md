# Handoff: Code Structure

**Updated**: 2026-12-22 (T010-T015) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-2 and plan step 3 are done (T001-T015): the five leaf features live in
`app/src/features/` (`appearance`, `tray`, `power`, `notices`, `settings_panel`), each with its
logic, executor and interface. Everything else still runs in `App` through `Msg::Legacy`.
Earlier sessions: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |

Linux after T005: clippy clean, 1174 passed, 10 ignored (fewer Windows-only tests).
Linux after step 3 (T015, `44f718b`): fmt and clippy clean, 1215 passed, 10 ignored, release
build green; a 12 s release run with the card: system theme read by `appearance`, the card
playing (first frame 0.45 s after open), `display: kept on (preview)` and the screen saver's
hold taken (`power`), no warning or error of ours (the usual `sctk_adwaita` line only).

## Done in the last session (2026-12-22)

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

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions).
- The maintainer (2026-12-22): spec and plan approved; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001); one screen-on
  request on Windows instead of two is accepted (research R9). The card is on the Linux PC now:
  Linux half first, then the card moves once to Windows.
- The agent: order #10b → #10c → #10d → #10e; `QUIT_LIMIT` stays two values; device and screen
  hubs stay executor-side services (R1); behavior, faults included, stays as on `main` (FR-001).
- The agent (T010): executors get `features::Shared` (the `Ui`, the window, the proxy, `--stats`),
  lent by `App` for each message through `features::All::bind`; no state is copied into it.
- The agent (T010-T014): until a reader's feature moves, cross-feature inputs come as event
  payloads or as `Msg::Legacy` in the routing table (`UserEvent::LanguageChanged` for the hotkeys,
  menus and preview state). `power::Event::Seen` is built by `App::update_power` from the preview,
  window, recording and live; `tray::Event::Activity` by `App::show_activity`. They become facts
  when those features move (steps 5, 6, 9, 10).
- The agent (T010): `Facts` has no language or theme yet: no reader needs them (rule "a field only
  with a reader"); the backdrop (step 6) will read the theme.
- The agent (T012): the hold is updated on every old trigger of either rule (the 1 s tick and the
  preview/window changes), so a recording's or live's hold may start up to 1 s earlier than on
  `main`; the screens stay on in the same cases.
- The agent (T014): `SettingChange` keeps the rows of features not moved yet (backdrop, bubbles,
  presentation, volume, ambient, categories, streaming); each leaves with its feature.

## Open questions

- None.

## Next step

Plan step 4: T016 `hotkeys` (bindings and recorder pure, `platform::Hotkeys` to `io.rs`, actions
as notes), then T017 `screenshot`. The card stays on the Linux PC (next Linux check after step 6).
Ask the maintainer for a go before any foreground run.
