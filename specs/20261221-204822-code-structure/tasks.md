# Tasks: Code Structure

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/feature.md](contracts/feature.md),
[quickstart.md](quickstart.md)

Each code task ends with `cargo fmt --all --check`, clippy with `-D warnings` and
`cargo test --workspace` green (quickstart §1, logs in `scratch/`), then its own commit. At the end
of each plan step, write the test count in the handoff; it never drops. Behavior stays as on
`main` at `8a2fa9d` (FR-001): a fault the diagnosis named keeps a `// #10c:` note and its test.
While a feature has not moved, `App` keeps its old code and a `Msg` for it goes to the old method.

Phases follow the plan's steps, not one story each: the structure (US2) and the merges (US3)
happen as the same code moves, and the regression pass (US1) can only run on the finished code.
Each task carries the story it mainly serves.

Feature folders: `app/src/features/<name>/{logic.rs,io.rs,ui.rs}` (data-model "Feature"; no
`io.rs` or `ui.rs` when the feature has none). Files move with `git mv`. Each feature: its
`Event`, `Command`, `Edit` (with a pure tested `apply`), `impl Logic` (`handle`, `next_wake`,
`publish`, `quit_ready`), its executor `Io::run`, its `ui::bind`/`ui::show`; its old `App` fields
leave the allowed list in `app/tests/feature_boundary.rs`; tests next to the logic cover every
`Event` variant it has.

## Phase 1: Setup

- [x] T001 Record the baseline in `specs/20261221-204822-code-structure/handoff.md`: test count of
  `cargo test --workspace` at `8a2fa9d`, and `App`'s field list (81) for the boundary test

## Phase 2: Foundational (plan steps 1-2)

**Purpose**: hygiene with no structure change, then the contract and the router every feature
moves onto. Blocks every later phase.

- [x] T002 [P] [US4] Remove the four stale `cfg_attr(not(test), allow(dead_code))` in
  `app/src/screens.rs` (141, 442, 448, 459: mark the functions `#[cfg(test)]` or move them into
  the tests) and the unused `Theme.text-xl` and `Theme.radius-l` in `app/ui/theme.slint` (185, 189)
- [x] T003 [P] [US3] One copy of each helper and constant (R2): `typed_mbps` and `chosen_device`
  (today in `app/src/record_panel.rs` and `app/src/stream_panel.rs`) once in
  `app/src/panel_common.rs`; `START_LIMIT` (5 s in both `app/src/recording.rs` and
  `app/src/live.rs`) once; `QUIT_LIMIT` stays two values (recording 5 s, live 3 s: merging would
  change behavior, FR-001), named as such; `who(Consumer)` once (`app/src/app/screen_source.rs`,
  `app/src/app/view.rs`; the `who(Panel)` in `source_portal.rs` is a different function)
- [x] T004 [P] [US3] Glow values check in `app/tests/glow_values.rs`: parse the constants of
  `viewer/src/glow.ts` and compare with `app/src/render/glow.rs`; fails naming the constant
- [x] T005 [US4] `[lints]` in each library crate's `Cargo.toml` (`crates/{audio,capture,live,platform,record,settings}`):
  `rust.unreachable_pub = "warn"`, `clippy.allow_attributes_without_reason = "warn"`; turn the
  `pub` items used only inside their crate into `pub(crate)` (hygiene.md list, 124 items) and give
  every remaining `allow` a `reason`
- [x] T006 Contract types in `app/src/core/mod.rs`: `Logic` (with defaults for `next_wake`,
  `publish`, `quit_ready`), `Out::{Do, Save, Tell}`, `Ctx { now, wall, settings, facts, os }`,
  `Os`, `Facts` (empty fields, grown per reader), `Note` (empty), `Msg` with `Tick`, `Quit` and a
  `Legacy(UserEvent)` variant for unmoved code
- [x] T007 Router in `app/src/core/router.rs` and `app/src/core/route.rs`: one FIFO queue drained
  after each input, `Save` applied before the next `Out`, facts rebuilt after each `handle`,
  earliest `next_wake` → `ControlFlow::WaitUntil` and `Tick` to the features due, debug loop guard
  at 10 000 messages naming the last notes, `route(note) -> Vec<Msg>` pure; tests with two fake
  features for each guarantee of contracts/feature.md "Router"
- [x] T008 `App` owns the router in `app/src/app.rs`: the winit proxy carries `Msg`,
  `user_event` drains the queue, `Msg::Legacy` goes to today's `UserEvent` match unchanged;
  `about_to_wait` takes the router's wake time with the old ones
- [x] T009 [US4] `app/tests/feature_boundary.rs` (in the manner of `app/tests/platform_boundary.rs`):
  the deny list for `features/*/logic.rs` and `logic/*.rs` outside `tests.rs` (`slint`, `winit`,
  `platform::` except the allow-listed data types, `std::thread`, `std::fs`, `std::net`,
  `std::process`, `Instant::now`, `SystemTime::now`, `gstreamer`/`gst::`, `capture::Monitor`,
  `record::Recorder`, `live::Server`, `crate::ui`, `super::io`, `super::ui`), event coverage per
  feature, and `App`'s fields against an allowed list that starts with today's 81; each failure
  names the file and line

**Checkpoint**: the app runs exactly as on `main`, all through `Msg::Legacy`.

## Phase 3: Features own their state, one way per thing (plan steps 3-11) — US2 + US3

**Goal**: every feature of FR-002 in its folder with the shared contract; the R2 duplicates merged
as their code moves.

**Independent test**: each feature's logic tests run alone (`cargo test -p capturax features::<name>`);
the boundary test passes with a shorter `App` field list after each task.

### Step 3: leaf features

- [x] T010 [P] [US2] `appearance` in `app/src/features/appearance/`: `apply_language`,
  `apply_theme`, `system_theme_changed` from `app/src/app.rs`, `app/src/theme.rs`,
  `app/src/i18n.rs`; publishes language and theme in effect; `Note::LanguageChanged`
- [x] T011 [P] [US2] `tray` in `app/src/features/tray/`: `sync_tray`, `show_activity`,
  `tray_labels` from `app/src/app.rs`; reads recording, live and language facts
- [x] T012 [US3] `power` in `app/src/features/power/` (R9): one rule, the union of today's two
  (a device plays in a visible window, a viewed source included, or a recording or a live runs),
  from `hold_display` and `update_awake` in `app/src/app.rs`; fold
  `crates/platform/src/awake.rs` into `crates/platform/src/power.rs` (`DisplayHold` takes the
  window to hold the Wayland surface inhibitor while the preview plays in sight; one Windows crate,
  `windows`); tests of the rule for every case of both old rules
- [x] T013 [P] [US2] `notices` in `app/src/features/notices/`: `app/src/notices.rs`,
  `event_notice`, `notify`, `show_notice`; `Note::ShowNotice(EventNotice)` as the way in
- [x] T014 [P] [US2] `settings_panel` in `app/src/features/settings_panel/`: `bind_prefs`,
  `SettingChange`, `Folder`, `folder_ui`, `show_folders`; `prefs.on_opened` sends an event and the
  executor reads autostart (FR-009)
- [x] T015 Linux check over SSH (bundle pull, build, tests, a short preview run with the card);
  write the result in the handoff

### Step 4: hotkeys and screenshot

- [x] T016 [US2] `hotkeys` in `app/src/features/hotkeys/`: bindings and recorder from
  `app/src/hotkeys.rs` in the logic, actions as an enum sent as `Note`s, `platform::Hotkeys` in
  `io.rs`, the hotkey methods of `app/src/app.rs`
- [x] T017 [US2] `screenshot` in `app/src/features/screenshot/`: counters and every-N time pure
  from `app/src/screenshot.rs`, PNG writing and the worker in `io.rs`, the screenshot methods of
  `app/src/app.rs`; whether a screenshot can be taken during a recording or a live decided from
  facts, tested

### Step 5: window

- [x] T018 [US2] `window` in `app/src/features/window/`: placement, fullscreen and its leave
  deadline, snap, resize edge, cursor, refresh, monitor, focus, gone/reopen, UI pacing from
  `app/src/app.rs`, `app/src/placement.rs`, `app/src/frame.rs`, `app/src/cursor.rs`; publishes
  visible, minimized, focused

### Step 6: preview and its extras

- [x] T019 [US2] `preview` in `app/src/features/preview/`: the `Preview` machine from
  `app/src/preview.rs`, the preview methods of `app/src/app.rs`, the menus cache, monitor access,
  relist queue and times and wake times out of `tick` (FR-007); publishes state, device, hidden
- [x] T020 [P] [US2] `bubbles` in `app/src/features/bubbles/`: `app/src/bubbles.rs`,
  `app/src/latency.rs`, `show_info`; when the info bubbles appear, tested
- [x] T021 [P] [US2] `backdrop` in `app/src/features/backdrop/`: `Backdrop`, `watermark`,
  `shadow_strength`, `set_ambient`, the wheel accumulator (`shadows.rs` stays: handoff history)
- [x] T022 [P] [US2] `view` in `app/src/features/view/`: `app/src/app/view.rs`; publishes who the
  preview shows
- [x] T023 [US2] Router tests for R8 case 2 (device list to the hub before the preview), case 3
  (the preview joining a session handles its event at once, same end state) and the tick part of
  case 7 moved so far, in `app/src/core/route.rs` tests
- [x] T024 Linux check over SSH (as T015); results: handoff history, 2026-12-22 T023-T024

### Step 7: sound split (FR-013)

- [x] T025 [US2] `app/src/services/audio.rs`: the audio platform monitor and bridge out of
  `app/src/sound.rs`, given to executors through `Shared` (decision: handoff, T025)
- [x] T026 [US2] `preview_audio` in `app/src/features/preview_audio/`: `AudioController` from
  `app/src/audio.rs`, the preview part of `app/src/sound.rs`, `show_audio`, `audio_picked`,
  `exclusive_changed`, `set_volume`; publishes its output; R8 case 5 test (pick saved, then the
  event that uses it) (decisions: handoff, T026)
- [x] T027 [P] [US2] `inputs` in `app/src/features/inputs/`: `InputHub` from `app/src/inputs.rs`,
  the inputs part of `app/src/sound.rs`, `app/src/sound/tap.rs` in `io.rs` (decisions: handoff, T027)
- [x] T028 [P] [US2] `sounds` in `app/src/features/sounds/`: `Router` and `Queue` from
  `app/src/sounds.rs` in the logic, `Sounds` as its executor; reads the preview audio output fact;
  `Note::PlaySound(Effect)` as the way in; `app/src/sound.rs` gone (decisions: handoff, T028)

### Step 8: sources

- [x] T029 [US2] Hubs to `app/src/services/`: `git mv` `app/src/sources.rs` and
  `app/src/screens.rs` with their tests, unchanged in design (R1); executors call them, synchronous
  answers return as events
- [x] T030 [US3] `device_source` in `app/src/features/device_source/`: `app/src/app/device_source.rs`
  and `app/src/app/live_device.rs` merged, one hold per consumer (id, waiting since, missing,
  native mode), one `START_WAIT`; the live's reset of `missing` on prepare (live_device.rs:104)
  kept for the live consumer only, with a `// #10c:` note; tests for both consumers
  (results: handoff, then handoff-history.md "step 8, device source")
- [x] T031 [US3] `screen_source` in `app/src/features/screen_source/`:
  `app/src/app/screen_source.rs` and `app/src/app/screen_sessions.rs`, the paired per-consumer
  methods (`recording_screen_gone`/`live_screen_gone`, ...) as one method taking the consumer;
  stages and deadlines in the logic, handles in `io.rs`; the screen waiting tested
  (results: handoff, then handoff-history.md "step 8, screen source")
- [x] T032 [US2] `source_tabs` in `app/src/features/source_tabs/`: `app/src/app/source_cards.rs`
  and `app/src/app/source_portal.rs`; card lists, list times, thumbnails wanted, portal ask/answer
  per panel in the logic, handles in `io.rs` (results: handoff, then handoff-history.md "step 8,
  source tabs")
- [x] T033 [US2] Router tests for R8 case 1 (a session event to recording, then live, then
  preview) and case 4 (a ready screen starts the recording or the live in the same drain, same end
  state); results: handoff, 2026-12-22 T033
- [x] T034 Linux check over SSH (as T015); results: handoff history, 2026-12-22 step 8 Linux check

### Step 9: recording

- [x] T035 [US3] `app/src/panels/` from `app/src/panel_common.rs`: device rows, audio list edits,
  one `QualitySource`/`QualityRows`, `typed_mbps`, `chosen_device`, and one Slint binding macro for
  the callbacks the Record and Stream panels share (hygiene B3); Record and Stream use it; results:
  handoff, 2026-12-22 T035
- [x] T036 [US2] `recording` in `app/src/features/recording/`: the `Recording` machine from
  `app/src/recording.rs`, `app/src/record_panel.rs`, `app/src/app/recorder.rs`,
  `app/src/app/record_audio.rs`, `app/src/app/record_quality.rs`, `bind_record`; encoder table,
  window choice, panel caches; `record.on_source_moved` sends an event and the logic edits the
  model (FR-009); free space and screen list come in as event payloads (`StartFacts`); publishes
  that it runs and its source; results: handoff history, 2026-12-22 and
  2026-12-23 T036

### Step 10: live and access

- [x] T037 [US3] One recorder/live shape: one event loop, one `Running` struct and one stats
  printer shared by recording and live (R2), in `app/src/stats.rs` or `app/src/panels/`;
  results: handoff history, 2026-12-23 T037
- [x] T038 [US2] `live` in `app/src/features/live/`: the `Live` machine from `app/src/live.rs`,
  `app/src/stream_panel.rs` on the shared panel code, `app/src/app/streamer.rs`,
  `app/src/app/stream_rows.rs`, `app/src/router.rs`, `bind_stream`; port, stopping parts, mixed,
  password, pending, sleep counters (`wall` from `Ctx`), panel caches; publishes that it runs and
  its source;
  results: handoff history, 2026-12-23 T038 (each commit), and handoff.md
- [x] T039 [P] [US2] `access` in `app/src/features/access/`: `app/src/app/access.rs`; link
  gathering, lookups, next gather as a wake time, the row; `public_address_valid` binds a pure
  function of the logic;
  results: handoff history, 2026-12-23 T039, and handoff.md
- [x] T040 Linux check over SSH (as T015); results: handoff history, 2026-12-23 steps 9 and 10
  Linux check (T040)

### Step 11: the router alone

- [x] T041 [US2] Quit as a router step (FR-010): `Msg::Quit` to every feature, exit when every
  `quit_ready()` holds, recording and live keep their `QUIT_LIMIT` as a wake time; R8 case 6 test
  (recording, then live); decisions: handoff, T041
- [x] T042 [US2] The last `App` fields and methods go from `app/src/app.rs` and `app/src/app/`;
  `Msg::Legacy` and `UserEvent` removed; `app/src/ui.rs` keeps generic Slint helpers only; the
  boundary test's field list equals the allowed one (SC-003); decisions: handoff, T042

**Checkpoint**: `App` is the router; every feature in its folder; R2 list merged.

## Phase 4: The structure stays clean (plan step 12) — US4, US3

- [x] T043 [US4] Coverage pass: every `Event` variant of every feature written in its tests,
  every R8 case tested in `app/src/core/route.rs` (FR-016, SC-004); fill the gaps
  (results: handoff history, "step 12, coverage pass")
- [x] T044 [US4] Scratch check (quickstart §2): `Instant::now()`, `use slint::ComponentHandle;`
  and an untested `Event` variant each make `cargo test -p capturax --test feature_boundary` fail
  naming file and line; edit the scratch change back (SC-006); result in the handoff
  (results: handoff, "Done in the last session")
- [x] T045 [US3] Audit SC-005: search for each R2 duplicate, `allow` without a reason and unused
  Slint values; zero left; result in the handoff
  (results: handoff, "Done in the last session")

## Phase 5: Everything works as before (plan steps 13-14) — US1

**Goal**: SC-001 and SC-002 on both systems. Linux half first with the card there; the card moves
once.

- [x] T046 [US1] Linux: build `main` at `8a2fa9d` and the branch side by side over SSH, the same
  settings file in each (quickstart §3); [measurements.md](measurements.md)
- [x] T047 [US1] Linux §3.2 unattended: preview + recording of the card + live of the portal
  screen, 10 min, twice per build, `--stats`, ffprobe and viewer chunks; results in
  `specs/20261221-204822-code-structure/measurements.md` (done: pass)
- [X] T048 [US1] Linux §4 regression pass, agent part over SSH (ydotool, spectacle, KWin scripts,
  null sinks, logs), each earlier spec's steps; results in `measurements.md`
  (done: every step the same as `main`; measurements.md, "Regression pass")
- [X] T049 [US1] Linux maintainer sitting (announced before it starts): §3.1 glass-to-glass clips
  of both builds, picture, sound, tray, C920 unplug; analysis with `tools/latency` into
  `specs/20261221-204822-code-structure/measurements/` (done: pass; measurements.md, "Maintainer sitting")
- [X] T050 [US1] The card moves to the Windows PC (maintainer, once)
- [X] T051 [US1] Windows: both builds side by side and §3.2 unattended (live of a screen), as T046-T047 (done: pass; measurements.md, "Windows")
- [X] T052 [US1] Windows §4 regression pass, agent part (logs, files, the viewer page in a headless
  browser); results in `measurements.md` (done: pass; "Regression pass, agent part (T052, §4)")
- [X] T053 [US1] Windows maintainer sitting: §3.1 clips, picture and sound on `Voicemeeter VAIO3
  Input`, tray, global hotkeys, C920 unplug; analysis into `measurements/`

## Phase 6: Techniques recorded — US5

- [x] T054 [US5] Check `specs/20261221-204822-code-structure/research.md` against FR-018: every
  area has finding, sources, verdict and the spec handling it, unchecked sources marked; add what
  the moves taught (R6, R10)

## Phase 7: Polish (plan step 15)

- [x] T055 Docs: `AGENTS.md` status, `docs/roadmap.md` #10b built, the spec's `handoff.md`
- [ ] T056 When the maintainer asks: push, open the pull request, CI green on both systems
  (SC-007; flaky #10c tests rerun), squash merge per the project rules

## Dependencies

- T001 → Phase 2 (T002-T005 in any order, then T006 → T007 → T008 → T009) → Phase 3.
- Phase 3 steps in order 3 → 11 (leaves first, then what others depend on, then recording and
  live). Within a step, `[P]` tasks touch different folders and may go in any order; each still
  builds and commits alone. T035 before T036; T037 before T038; T041-T042 last.
- Phase 4 after Phase 3. Phase 5 after Phase 4: T046-T049 (Linux) → T050 → T051-T053 (Windows).
- T054 any time after Phase 3; T055-T056 last.

## Implementation strategy

There is no smaller deliverable than the whole: the app must behave as on `main` after every task,
so the branch can stop at any step with a working app, but the spec's outcome (US2's `App` as a
router) is reached only at T042. Linux checks after steps 3, 6, 8 and 10 catch a Linux-only break
early. The foreground work is grouped into one maintainer sitting per system (T049, T053).
