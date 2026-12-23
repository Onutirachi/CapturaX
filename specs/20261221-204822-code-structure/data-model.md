# Data Model: Code Structure

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md) | **Contract**: [contracts/feature.md](contracts/feature.md)

This spec stores nothing new: the settings file, its fields and defaults stay as on `main`
(FR-001). The entities here are the code's own: what a feature is made of and what flows between
the features and the router. Names are the ones the code uses.

## Feature

One area of the app, one folder `app/src/features/<name>/`:

| Part | File | Holds | May use |
|---|---|---|---|
| Logic | `logic.rs` (or `logic/` with `tests.rs`) | the feature's state, `Event`, `Command`, `Edit`, `handle`, `next_wake`, `publish`, `quit_ready` | std data types, `settings` types, data types of the other crates, the shared contract (`crate::core`), other features' `logic` data types, `log` |
| Executor | `io.rs` | the handles (threads, pipelines, platform objects, worker channels) | anything the feature's commands need |
| Interface | `ui.rs` | the Slint bindings: callbacks → `Msg`, view model → Slint globals | Slint, the generated UI types |

Only the logic is checked by the boundary test (FR-015). A feature with no I/O has no `io.rs`; a
feature with no interface has no `ui.rs`.

### The features

| Feature | Folder | From (today) | State it takes over from `App` |
|---|---|---|---|
| Window | `window` | app.rs window methods, `placement.rs`, `frame.rs`, `cursor.rs` | placement, fullscreen leave deadline, snapped rect, resize edge, cursor, refresh, monitor, focus, gone/reopen flags, UI pacing |
| Theme and language | `appearance` | `apply_language`, `apply_theme`, `system_theme_changed`, `theme.rs`, `i18n.rs` | system theme, theme switch timing, language stages |
| Tray | `tray` | `sync_tray`, `show_activity`, `tray_labels` | activity, tray available |
| Screens kept on | `power` | `hold_display`, `update_awake` | the current reason (one hold) |
| Notices | `notices` | `notices.rs`, `event_notice`, `notify`, `show_notice` | queue, last event notice and serial, unseen live end |
| Preview | `preview` | `preview.rs`, app.rs preview methods, `tick` relist/wake/access logic | the `Preview` machine, menus cache, monitor access, relist queue and times, wake times, previewed session, source |
| Info bubbles | `bubbles` | `bubbles.rs`, `latency.rs`, `show_info` | info time, info ready, last second's summary |
| Ambient light and backdrop | `backdrop` | `Backdrop`, `watermark`, `shadow_strength`, `set_ambient` | wheel accumulator (the backdrop is read from the settings at each draw) |
| View in preview | `view` | `app/view.rs` | who is viewed, preview feed |
| Preview audio | `preview_audio` | `audio.rs`, the preview part of `sound.rs`, `show_audio`, `audio_picked`, `exclusive_changed`, `set_volume` | the `AudioController`, menu cache, access time, volume wheel |
| Audio inputs (recordings, lives) | `inputs` | `inputs.rs`, the inputs part of `sound.rs`, `sound/tap.rs` | the `InputHub` |
| Event sounds | `sounds` | `sounds.rs` (`Router`, `Queue`; `Sounds` becomes its executor) | router and queue |
| Screenshot | `screenshot` | `screenshot.rs` (counter pure; PNG writing and worker move to `io.rs`), app.rs screenshot methods | counters, every-N time |
| Hotkeys | `hotkeys` | `hotkeys.rs` (bindings and recorder pure; `platform::Hotkeys` to `io.rs`), app.rs hotkey methods | bindings, key recorder, modifiers, reported keys |
| Device sources | `device_source` | `app/device_source.rs` + `app/live_device.rs`, merged | one hold per consumer: id, waiting since, missing, native mode |
| Screen and window sources | `screen_source` | `app/screen_source.rs`, `app/screen_sessions.rs` | one held screen per consumer, its stage and deadlines (handles in `io.rs`) |
| Source tabs | `source_tabs` | `app/source_cards.rs`, `app/source_portal.rs` | card lists, list times, thumbnails wanted, portal ask/answer per panel (handles in `io.rs`) |
| Recording | `recording` | `recording.rs`, `record_panel.rs`, `app/recorder.rs`, `app/record_audio.rs`, `app/record_quality.rs`, `bind_record` | the `Recording` machine, encoder table, window choice, panel caches |
| Live | `live` | `live.rs`, `stream_panel.rs`, `app/streamer.rs`, `app/stream_rows.rs`, `router.rs`, `bind_stream` | the `Live` machine, port, stopping parts, mixed, password, pending, sleep counters, panel caches |
| Link access | `access` | `app/access.rs` | the `Access` state: found addresses, lookups, next gather, row |
| Settings panel | `settings_panel` | `bind_prefs`, `SettingChange`, `Folder`, `folder_ui`, `show_folders` | picking folder, folder rows |

Shared code that is not a feature:

| Module | Holds |
|---|---|
| `core` | the contract: `Ctx`, `Facts`, `Note`, `Out`, `Msg`, the router queue and its tests |
| `panels` | what the Record and Stream panels share: device rows, audio list edits, quality rows, `typed_mbps`, `chosen_device`, one `QualitySource`/`QualityRows`, and one Slint binding macro for the shared callbacks (from `panel_common.rs` and the duplicates in research R2) |
| `services` | the device hub (`sources.rs`), the screen hub (`screens.rs`), the portal cast handed between the source tabs and the screen source (`cast.rs`), the audio platform monitor and bridge (`audio.rs`), the apps both Audio lists offer (`apps.rs`), the recording's and the live's pipelines that run, built and dropped by their own executor and fed by the sources' executors (`pipelines.rs`, T038): executor-side services several executors share (research R1) |
| `render`, `log`, `cli`, `stats`, `present_log`, `ui` (generic Slint helpers; `shadows.rs`, the raised surfaces' images its `Theme.surface` makes)  | unchanged in role |

The plan may merge or split features when a step shows a reason (FR-002); the reason goes in the
handoff and this table.

## Event

Something that happened, addressed to one feature: a user action (from `ui.rs`), a thread's message
(from `io.rs`), a `Tick`, a `Quit`, or a note from another feature turned into this feature's event
by the router. Each feature has one `Event` enum. Every variant is covered by at least one test of
the logic (FR-016, checked by a test, see the contract).

## Command

Something the feature asks to be done, for its own executor: open a device, write a file, show a
view model, start a server. One `Command` enum per feature. A command may give back events: the
executor returns them and the router queues them.

## Edit

A change to the settings, as data: one `Edit` enum per feature that saves settings, with a pure
`apply(&Edit, &mut Settings)` tested in the logic. The router applies it at once, in order
(FR-006).

## Out

What `handle` returns, in order:

| Variant | Meaning | Who runs it |
|---|---|---|
| `Do(Command)` | the feature's own input/output | the feature's executor |
| `Save(Edit)` | a settings change | the router, through the settings store |
| `Tell(Note)` | a message for other features | the router, through the routing table |

## Note

A cross-feature message, one enum for the whole app (`core::Note`), each variant named for what
happened, not for who listens (`RecordingStarted`, `SourceReady(Consumer)`, `LanguageChanged`,
`ShowNotice(EventNotice)`, `PlaySound(Effect)`, `OpenPanel(Panel)`...). The router's routing table
(`core::route(note) -> Vec<Msg>`, pure and tested) turns it into the listening features' events, in
a fixed order. The order of today's nested reactions is kept there (research R7).

## Facts

A small read-only snapshot, rebuilt by the router after each `handle` from each feature's
`publish(&self, &mut Facts)`, passed to every feature in `Ctx`. Initial content (grows only with a
reader that needs it):

| Fact | Published by | Read by (examples) |
|---|---|---|
| preview state and device shown, hidden | preview | power, view, bubbles, screenshot, preview_audio |
| window visible, minimized, focused | window | power, notices, preview, hotkeys |
| a recording runs; its device, screen or window | recording | screenshot, tray, power, preview (toolbar lock), source tabs |
| a live runs; its device, screen or window | live | screenshot, tray, power, preview (toolbar lock), access |
| who the preview shows (preview or a consumer) | view | power, preview, bubbles |
| preview audio output | preview_audio | sounds |
| language and theme in effect | appearance | tray, hotkeys, notices |

## Ctx

What `handle` may read: `now: Instant` (the event's time, taken by the router), `wall: SystemTime`
(only where a wall-clock gap is the decision: sleep detection, today's `WAKE_GAP` and the live's
sleep check), `settings: &Settings`, `facts: &Facts`, `os: Os` (Windows or Linux, today's
`platform::IS_WINDOWS`, so both branches run in tests).

## Msg

What the router queues: `(feature, event)`, one variant per feature
(`Msg::Preview(preview::Event)`, ...), plus `Msg::Tick` and `Msg::Quit` sent to every feature. It
replaces today's 52-variant `UserEvent`; the winit proxy carries `Msg`.

## State transitions kept

The state machines move as they are (FR-001): preview, preview audio, recording, live keep their
transitions; the ones written today as `App` methods (screen hold stages, link access gathering,
source cards timing, portal ask/answer, device hold waiting/missing, view) move into their logic
with the same transitions and get tests. Their faults stay, with a note pointing to #10c where the
diagnosis named one.
