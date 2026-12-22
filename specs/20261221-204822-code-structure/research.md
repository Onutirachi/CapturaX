# Research: Code Structure

**Spec**: [spec.md](spec.md) | **Date**: 2026-12-21

The diagnosis read the code on `main` at `8a2fa9d` in six areas, each written up in
[diagnosis/](diagnosis/) with file:line references. This file sums them up and says which spec
handles each finding. Sources marked *(memory)* were cited by the reviewer without opening them;
they MUST be checked before #10c or #10d relies on them.

| Report | Area |
|---|---|
| [architecture.md](diagnosis/architecture.md) | `App`, its fields, the event flow, the existing state machines, a target layout |
| [hygiene.md](diagnosis/hygiene.md) | duplicates, dead code, lint exceptions, workarounds, unwraps, platform boundary, tests |
| [bugs.md](diagnosis/bugs.md) | the flaky record sync tests and the device that fails while listed, both reproduced |
| [tech-media.md](diagnosis/tech-media.md) | device and screen capture, preview rendering, encoding and recording |
| [tech-audio-platform.md](diagnosis/tech-audio-platform.md) | WASAPI, PipeWire, resampling, hotkeys, tray, keep-awake, single instance, pickers |
| [tech-live.md](diagnosis/tech-live.md) | the live's server, viewer page, UPnP, STUN, IPv6 |

## R1. The structure (this spec)

**Finding**: `App` (app/src/app.rs:447) has 81 fields; `UserEvent` 52 variants in one 376-line
match; about 10,700 lines of `impl App` across app.rs and app/src/app/*.rs with 8 tests. Preview,
recording, live, screens, panels, tray and window share and write each other's state (`store` is
written in ~65 places, `recordings` reached from 10 files, recording and live write into the
preview machine). Decisions living in `App`: preview relist and wake timing, info bubbles,
screenshot eligibility, hotkey dispatch on strings, the live's sleep detection, the screen hold
state machine, the whole link-access machine, source cards and portal flows, view, notice
delivery, window rules (architecture.md §2.2).

**Existing pattern**: preview.rs, audio.rs, recording.rs and live.rs already follow
`handle(event) -> Vec<Command>` and are pure (83, 54, 52, 43 tests). The others differ in naming
(Action, Change, Acquired, string actions), signature (`&Settings` vs `now` vs per-method APIs) and
return types, and screenshot.rs, hotkeys.rs and sounds.rs mix their I/O with their state
(architecture.md §3).

**Decision**: one module per feature, each with a pure decision part (`handle(event, &Ctx) ->
Vec<Command>`, `next_wake()`), an executor that keeps the handles and does the I/O, and an
interface part that turns its view model into Slint and Slint callbacks into events. `App`
becomes a router: translate inputs to a feature-tagged message, run commands through one queue in
order, route cross-feature messages, publish facts, collect wake times. The device and screen hubs
stay as executor-side services (option A of architecture.md §5.5: less churn, already tested over
a `Backend` trait). The video thread and its mailbox are unchanged.

**Why not another shape**: an actor per feature on its own thread (as some GUI apps do) would add
threads, ordering problems and locking for state that is touched only from the event loop; the
single queue on the event loop keeps today's threading and makes the order testable. The Elm
architecture (state, message, update returning commands), which the existing pure modules already
follow, is the proven pattern here. The plan checks how Rust GUI projects close to ours (iced,
Slint's examples, Zed's GPUI) route messages and names the sources.

## R2. Duplicates (this spec)

From architecture.md §4.2 and hygiene.md "Duplicates":

- app/src/app/device_source.rs and live_device.rs: near copies, already drifted (live resets
  `missing` on prepare, recording does not); `START_WAIT` twice.
- screen_source.rs: paired methods per consumer (`recording_screen_gone`/`live_screen_gone`, ...).
- Record and Stream panels: audio and quality UI code (`record_audio_ui`/`stream_audio_ui`,
  `show_record_quality`/`show_stream_quality`), `typed_mbps`, `chosen_device`, the
  `QualitySource`/`QualityRows` types, the Slint callbacks bound twice.
- Two screen-on mechanisms: `platform::keep_displays_on` (awake.rs) and `platform::DisplayHold`
  (power.rs), both active (app.rs:1013, 1888).
- Recording and live: the event loops, `Running` structs, `print_*_stats`, `START_LIMIT` and
  `QUIT_LIMIT`.
- `who()` three times; viewer/src/glow.ts repeats app/src/render/glow.rs with no check.

The two hubs (sources.rs, screens.rs) share a skeleton but are well tested; merging them is not
required.

## R3. Dead code and lint exceptions (this spec)

- Stale `cfg_attr(not(test), allow(dead_code)) // the live (T046)` on four functions in
  app/src/screens.rs (141, 442, 448, 459): only tests use them.
- Unused `Theme.text-xl` and `Theme.radius-l` (theme.slint:185, 189).
- 124 `pub` items used only inside their crate (hygiene.md, `unreachable_pub`).
- Every other lint exception has a reason; i18n keys, settings fields and dependencies are clean.

## R4. Faults in our own code (#10c Reliability)

Kept as they are in this spec; listed in the roadmap's #10c entry with the decisions taken.
Main ones: a source that fails while listed never reopens (video, bugs.md; Windows audio on
`AUDCLNT_E_DEVICE_INVALIDATED`, tech-audio-platform.md, sources: Microsoft "Recovering from an
Invalid-Device Error", OBS win-wasapi.cpp `RECONNECT_INTERVAL`, gst-plugins-rs `fallbacksrc`);
the feeder's tolerance costs frames on a busy PC and the sync tests run on the wall clock
(bugs.md, reproduced under load); no panic hook; the 1 s encoder check budget; the fixed 1 s
`LISTED_AFTER` wait; `expect`s at Go live and on audio locks; `set_property_from_str` panics on
unknown values; an encoder dropped for the run on any Start failure; PipeWire's first connection
not retried; exclusive output writes after a timeout; the live server keys IPv6 by full address
(one /64 can fill the 4096-address table), no global password budget, unlimited streams per key.

## R5. Other PCs, systems and networks (#10d Compatibility)

Listed in the roadmap's #10d entry. Main ones: H.264 above 4096 px wide *(limit from memory)*;
Intel VA-API low-power encoder names (Intel forum, GStreamer vah264lpenc docs); hybrid-GPU
adapters; DirectShow-only cards (Chromium `AugmentDevicesListWithDirectShowOnlyDevices`, checked);
size ranges; color matrix and Auto range; DMA-BUF-only portals; HDR; AMF/QSV without D3D12;
Windows before 2004; the resampler and surround mapping *(PipeWire and FFmpeg sources from
memory)*; PulseAudio-only Linux *(distro defaults from memory)*; Linux tray, keep-awake (Firefox
WakeLockListener.cpp, checked) and folder picker; the viewer's appends, quota and target (hls.js,
mpegts.js, dash.js *(memory)*); router choice and retries (miniupnpc `UPNP_GetValidIGD` and
libtorrent upnp.cpp, checked); the 718 answer; address changes; CGNAT detection needing a
constitution change.

## R6. Correct as built

The reviews found the code doing what the earlier research decided, and these techniques match the
references: the device pipeline and watchdog, color conversion coefficients, the WGC capture with
its device-lost watcher, the portal's type and cursor choice, the encoder table and AQ, range
mapping, the fragmented MP4, the feeder on grid deadlines, the Windows timer opt-out (media);
WASAPI shared and exclusive opening, the bridge, the device monitor, PipeWire node grouping and
reconnect, the recording's follower, per-app loopback, COM apartments and MMCSS, `RegisterHotKey`,
X11 grabs, the GlobalShortcuts portal, single instance, autostart, the display power request, snap
layouts, the clipboard thread, the app lists (audio and platform); the HTTP parsing with
`httparse` and its limits, the head deadline against slowloris, fixed routes, constant-time
password compare, per-viewer bounded queues, the chunker, HLS fallback, STUN (RFC 5769 vectors),
the player order with ManagedMediaSource (live). The platform boundary holds and is tested.

## R7. How the router and features talk (plan, 2026-12-22)

Checked from the projects' sources and documentation (no code copied):

| Project | What it does | Source | Ours |
|---|---|---|---|
| iced | A screen's `update` returns an `Action` the parent interprets; child messages are wrapped (`Message::Contacts(m)`, `Task::map`). Timers are declared from state (`subscription()`, `time::every`). | docs.rs `iced` "Scaling Applications"; squidowl/halloy `src/screen/dashboard.rs`, `src/main.rs` (update returns `(Task, Option<Event>)`) | Same split: `Out::Do` for the feature, `Out::Tell` for the parent to route. `next_wake` is derived from state like `subscription()`. Halloy passes `&mut` shared resources into `update`; we pass a read-only `Ctx`. |
| Relm4 | Components with `Input`/`Output`/`CommandOutput`; the parent forwards a child's output with a converter (`forward(sender, convert)`). `update` performs effects through its sender. | relm4.org book, "Child components", "Commands" | Same converter idea in one place (`route`). Our `handle` performs no effect, so it tests without a runtime. |
| Zed GPUI | `cx.emit`/`cx.notify` push to a queue of effects flushed first-in-first-out when the outermost update ends: "run-to-completion semantics without reentrancy bugs". `executor.now()` gives fake time in tests. | zed.dev/blog/gpui-ownership; docs.rs `gpui` | The router's one queue is this rule. Time comes in `Ctx`. GPUI lets an entity read another directly; we use a facts snapshot. |
| Crux (Red Badger) | `update(event, &mut model) -> Command<Effect, Event>`: effects are data the shell executes; tests assert on the effects and feed results back, "no fakes, mocks, or stubs". Timers are effects (`NotifyAt`). | redbadger/crux README; book "Effects"; docs.rs `crux_core::command::Command` | Closest design. Our `Vec<Out>` is simpler than Crux's async commands (no futures to drive); timers are `next_wake` instead of timer effects, so nothing to cancel. |
| Slint | Keep business logic in Rust and the UI in `.slint`; hold a `Weak` handle to the window in callbacks. No guidance for large apps. | docs.slint.dev "Best practices"; Slint tutorial "game logic" | "Callbacks only send an event" is our convention (FR-009), consistent with Slint's split. |

**Decision**: the contract in [contracts/feature.md](contracts/feature.md): `handle(event, &Ctx) ->
Vec<Out>` with `Out::{Do, Save, Tell}`, one first-in-first-out queue drained to the end after each
input (GPUI), one routing table, `next_wake` from state (iced), tests that assert on returned
values (Crux). A debug-only loop guard catches cycles between features (GPUI drains to quiescence
the same way). Not verified from source: iced's ordering between concurrent tasks; Relm4 0.11
signatures (its docs.rs build failed; the book was used).

## R8. Orders that matter today (plan)

Today some reactions run nested inside others. The routing table keeps the observable order, and a
router test covers each case (spec Edge Cases):

1. A device session event fans out to recording, then live, then preview (`session_event`,
   app.rs:2030-2041).
2. A new device list goes to the device hub before the preview (`UserEvent::Monitor`, app.rs:3498).
3. The preview joining a session handles its session event at once (`joined` → `session_event` →
   `preview_event`).
4. A screen that becomes ready starts the recording or the live in the same turn
   (`screen_ready` → `start_recording`/`live_source_ready`, screen_source.rs:1106-1109).
5. A pick saved before the event that uses it (`audio_picked` writes, then sends; app.rs:1292):
   now `Save` then the event, the same order.
6. Quit: the recording, then the live (`quit`, recorder.rs:400-402); exit when both are done.
7. The 1 s tick: recording tick, live tick, display hold, sleep detection, relist (`tick`,
   app.rs:958-1009): `Msg::Tick` reaches features in the same order.

Breadth-first queuing changes only when a nested reaction ran relative to the rest of its caller.
Where a caller read state after the nested call (case 3 and 4), the caller's remaining work moves
into the reaction's own handling or into a note back, and the test shows the same end state.

## R9. One way to keep the screens on (plan)

Today `platform::keep_displays_on` (awake.rs: Windows display request; Linux Wayland idle
inhibitor on the window's surface, else the freedesktop screen saver inhibit) runs while a device
plays in a visible window, and `platform::DisplayHold` (power.rs: Windows display + system request;
Linux freedesktop screen saver inhibit) runs while a device plays in a visible preview, a recording
runs or a live runs. On Windows the second covers the first in every case (a viewed source only
plays while its recording or live runs). On Linux the Wayland surface inhibitor is a different
technique that some compositors honor when the bus inhibit is not offered.

**Decision**: one feature (`power`) with one rule, the union of the two (a device plays in a
visible window, including a viewed source, or a recording or a live runs), and one platform type
(`DisplayHold`) that keeps each OS technique that runs today: given the window while the preview
plays in sight, it also holds the Wayland surface inhibitor. awake.rs is folded into power.rs, and
the platform crate keeps one Windows crate for it (today awake.rs uses `windows-sys`, power.rs
`windows`). The effect is the same as on `main`: the screens stay on and the system does not
sleep in the same cases. The one visible difference is that Windows lists one request in
`powercfg /requests` where it listed two while a preview plays (FR-012 asks for one mechanism; accepted by the maintainer, 2026-12-22).
