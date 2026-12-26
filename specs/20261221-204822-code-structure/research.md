# Research: Code Structure

**Spec**: [spec.md](spec.md) | **Date**: 2026-12-21 (reviewed 2026-12-25, T054)

The diagnosis read the code on `main` at `8a2fa9d` in six areas, each written up in
[diagnosis/](diagnosis/) with file:line references. This file sums them up and says which spec
handles each finding: R1-R5 by group, R6 technique by technique. Sources marked *(memory)*, or [?]
in R6, were not opened, or the report does not say so; they MUST be checked before #10c or #10d
relies on them. R10 is what building it taught.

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
follow, is the proven pattern here. How Rust GUI projects close to ours route messages, with the
sources: R7.

## R2. Duplicates (this spec)

**Status**: merged; the audit (T045, [handoff-history.md](handoff-history.md)) found none left.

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

**Status**: done; audited with R2 (T045).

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

## R6. Technique by technique (FR-018)

One table per area: what we do, what the reference projects or the system's API do, the verdict and
the spec that handles it. Code references and the full reasoning are in the reports named above
each table.

**Verdict**: *correct* (nothing to do), *gap* (works here, fails or degrades elsewhere or under
load), *fault* (wrong in our own code).
**Handled by**: #10b (this spec), #10c, #10d, or *unplanned* (listed after the tables).
**Source marks**:

- **[E]** in an earlier spec's research or in the direct link's
  [reference-comparison.md](../20261210-141616-direct-link/reference-comparison.md), which name
  their sources.
- **[C]** opened during the diagnosis (2026-12-21), or in the plan (R7).
- **[?]** not yet checked: cited from memory, or the report does not say it was opened. Open it
  before #10c or #10d relies on it.

### Device capture ([tech-media.md](diagnosis/tech-media.md), [bugs.md](diagnosis/bugs.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| GStreamer pipeline per device, newest frame only, declared color matrix | Device preview R4, R5 [E] | correct | - |
| Watchdog: 3 s without frames is No signal, then reopened | Hardening R1, R2 [E] | correct | - |
| A device that fails while still listed is never reopened (preview, recording, live) | GStreamer `fallbacksrc` restarts every 5 s [?]; Chromium `VideoCaptureDeviceMFWin` restarts a bounded number of times [?]; OBS win-dshow does not recover either [?] | fault | #10c |
| Disconnected or Failed told apart after a fixed 1 s wait | None cited; our own monitor already reports the removal | fault | #10c |
| Linux: a node with no read permission shows No device, not the blocked state (found by T048) | None cited | fault | #10c |
| Windows: Media Foundation devices only | Chromium adds the DirectShow-only ones (`AugmentDevicesListWithDirectShowOnlyDevices`) [C]; OBS uses DirectShow for all [?] | gap | #10d |
| Modes with a size range are dropped | OBS linux-v4l2 lists common sizes for them [?] | gap | #10d |
| Matrix taken as declared; Auto range goes to Full and never back | UVC 1.5 defaults to BT.601 when nothing is declared [?]; OBS has both as per-device choices [?] | gap | #10d |
| `videoconvert` on one thread | None cited (GStreamer's `n-threads`) | gap | #10d |
| HDR capture cards (P010, PQ) converted with no tone map | None cited | gap | unplanned |

### Screen and window capture ([tech-media.md](diagnosis/tech-media.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| Windows: WGC at the full rate, client crop, lost-device watcher, cursor rule, borderless | OBS winrt-capture.cpp, Sunshine display_wgc.cpp; direct link R21, hardening R3-R7 [E] | correct | - |
| Linux: ScreenCast portal, types and cursor taken from what it offers | Recording R9 [E] | correct | - |
| WGC falls back to desktop duplication, but not the reverse | OBS picks WGC on hybrid laptops (duplicator-monitor-capture.c:250-278) [E] | gap | #10d |
| BGRA8 pool: HDR content is clipped | OBS (winrt-capture.cpp:96-109) and Sunshine use a float pool [E] | gap | #10d |
| Portal frames in system memory only | OBS negotiates DMA-BUF and falls back (pipewire.c:343-362) [E] | gap | #10d |
| Client crop of a DPI-unaware window | OBS computes it the same way (`get_client_box`) [?] | correct, untested at 150 % | unplanned |

### Preview rendering ([tech-media.md](diagnosis/tech-media.md), [hygiene.md](diagnosis/hygiene.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| Own render thread, Mailbox or Immediate, one frame of latency | Stack spike R13, R15; app shell R4 [E] | correct | - |
| YUV to RGB in the shader, coefficients recomputed in the review | Device preview R4 [E] | correct | - |
| High-performance GPU for the preview, default adapter for the capture | OBS uses the monitor's adapter (d3d11-subsystem.cpp) [?]; Chromium and Firefox the default one [?] | gap | #10d |
| Surface format: the first that is not sRGB | None cited | gap (HDR surfaces) | #10d |
| Latency bubble: constants measured on one setup | None cited | gap | #10d |
| 4:2:0 chroma sampled as centered, video sources are left-sited | None cited | gap (half a pixel) | unplanned |
| The viewer page's glow repeats the app's values | - | duplicate, now tested (`app/tests/glow_values.rs`) | #10b |

### Audio ([tech-audio-platform.md](diagnosis/tech-audio-platform.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| WASAPI shared and exclusive opening, MMCSS, COM per thread, device monitor | Preview audio R2, R6, R7, R17 [E] | correct | - |
| PipeWire node group, format, default output, reconnect after a loss | Preview audio R3 [E]; PipeWire's own loopback module [?] | correct | - |
| Preview bridge and recording follower | Preview audio R4, R16; recording R2 [E] | correct | - |
| Per-app sound: process loopback; PipeWire null sink per app | Recording R10, R11; hardening R11 [E]; obs-pipewire-audio-capture [?] | correct | - |
| Windows: an endpoint that reports itself invalid while active waits for Try again | Microsoft "Recovering from an Invalid-Device Error" [C]; OBS win-wasapi.cpp retries every 3 s [C] | fault | #10c |
| Exclusive output writes a whole buffer after a timed-out wait | Microsoft "Exclusive-Mode Streams" [C] | fault | #10c |
| Linux: the first PipeWire connection is not retried | Our own reconnect after a loss | fault | #10c |
| `expect` on the locks of the audio path | The rest of our code recovers a poisoned lock | fault | #10c |
| Linux: with the device gone, another device's Auto row names its input (found by T048) | None cited | fault | #10c |
| PulseAudio-only systems get an empty list | OBS uses the PulseAudio API [?]; Ubuntu 22.04 and Mint 21 defaults [?] | gap | #10d |
| Per-app sound silent before Windows 10 2004 | Microsoft's process loopback requirement [?] | gap | #10d |
| Catmull-Rom for every rate | PipeWire, Chromium: windowed sinc [?]; `rubato`, listed in preview audio R4 [E] | gap, measure first | #10d |
| Channels mapped by index, LFE mixed in | FFmpeg `rematrix.c`, PipeWire `channelmix`: by position, normalized [?] | gap | #10d |
| PipeWire quantum of 128 for the whole graph | None cited | gap on weak PCs, unproven | #10d |

### Encoding and recording ([tech-media.md](diagnosis/tech-media.md), [bugs.md](diagnosis/bugs.md), [hygiene.md](diagnosis/hygiene.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| Encoder table checked at start, order by the presenting GPU | Recording R4 [E] | correct | - |
| Fragmented MP4 copied to plain MP4, AAC priming removed | Recording R3 [E] | correct | - |
| Feeder on grid deadlines | OBS obs-video.c, Sunshine display_base.cpp [E] | correct | - |
| NVENC adaptive quantization, live VBV on NVENC and x264 | Hardening R14; reference-comparison §5 [E] | correct | - |
| A file recording drops a frame that comes about 10 ms late | OBS and Sunshine also repeat and skip [?]; a file has no latency to protect | fault | #10c |
| The recording's sync tests run on the wall clock | None cited; reproduced under load | fault (tests) | #10c |
| Any error at Start removes the encoder until the app restarts | OBS and Sunshine read the encoder's limits first [?] | fault | #10c |
| The encoder check's 1 s includes opening the driver | None cited | fault | #10c |
| `set_property_from_str` panics on a value the system does not know | gstreamer-rs 0.25.4 source [C] | fault | #10c |
| H.264 above 4096 px wide | NVIDIA, AMD and Intel limits [?] | gap | #10d |
| Intel low-power and second-GPU encoders are not candidates | GStreamer `vah264lpenc` page, Intel forum [?]; gst-plugins-rs `webrtcsink` discovers them [?] | gap | #10d |
| AMD and Intel encoders get frames through the CPU | GStreamer amf and qsv take D3D11 memory [?] | gap | #10d |
| Live rate control: no buffer limit on AMD and Intel | Sunshine: constant rate, one-frame buffer (nvenc_base.cpp:258-280) [E] | gap | #10d |
| No warning when the encoder cannot keep up | OBS "Encoding overloaded" [?] | gap | #10d |
| Color signaling in the file not checked per encoder | None cited | unknown | unplanned |
| The mix drops audio more than 200 ms late | OBS grows its buffer to about 1 s [?] | gap, never seen | unplanned |

### The live's server ([tech-live.md](diagnosis/tech-live.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| `httparse`, 5 s for a request's head, fixed routes, security headers, read only | Direct link R6 [E]; hyper, Go, Apache, nginx limits [?] | correct | - |
| One thread per connection, 128 at most; a bounded queue per viewer, skip to a key frame | Direct link R6 [E]; OBS rtmp-stream.c, MediaMTX [?] | correct | - |
| Password compared in constant time, wait after 3 failures per address | Direct link R9 [E] | correct per address | - |
| Limits counted by full IPv6 address; a full table refuses new viewers | Mastodon `rack_attack.rb`, RFC 6177: by /64 [?] | fault | #10c |
| No global limit on wrong passwords | Jellyfin locks the account [?] | fault | #10c |
| Unlimited streams per viewer key | MediaMTX counts each reader [?] | fault | #10c |
| Two addresses can hold every slot | Apache `mod_reqtimeout` shortens the wait under load [?] | fault | #10c |
| `expect` when the server starts | - | fault | #10c |

### The viewer page ([tech-live.md](diagnosis/tech-live.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| ManagedMediaSource, then MSE, then native HLS | Direct link R5, R7 [E]; WebKit's Safari 17.1 post [?] | correct | - |
| A seek over the gap a skip leaves; media released in a hidden silent tab | Direct link R7 [E] | correct | - |
| One append per network read | hls.js, mpegts.js, dash.js append whole fragments [?] | gap | #10d |
| A full buffer refetches the stream | hls.js trims and retries (buffer-controller.ts) [?] | gap | #10d |
| Fixed 0.3 s target | WebRTC's jitter buffer and dash.js adapt [?] | gap | #10d |

### Reaching the PC ([tech-live.md](diagnosis/tech-live.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| UPnP with a lease renewed and cleaned after a crash | Direct link R14 [E] | correct | - |
| STUN after the setting and the router | Direct link R15 [E]; RFC 8489, tested with RFC 5769's vectors | correct | - |
| The first router that answers is used | miniupnpc `UPNP_GetValidIGD`, libtorrent upnp.cpp [C] | gap | #10d |
| One search, refused mappings not retried during a live | libtorrent resends and retries [C] | gap | #10d |
| A 718 answer on renewal is taken as another PC's mapping | libtorrent tries another port [C] | gap | #10d |
| Address changes during a live leave the old mapping | None cited | gap | #10d |
| An IPv6 link with no pinhole has no tag | None cited | gap | #10d |
| CGNAT seen only from the router's own address | libp2p AutoNAT, Syncthing compare with the outside address [?] | gap | #10d, needs a constitution change |

### Platform code ([tech-audio-platform.md](diagnosis/tech-audio-platform.md), [hygiene.md](diagnosis/hygiene.md))

| What we do | References | Verdict | Handled by |
|---|---|---|---|
| Global hotkeys: `RegisterHotKey`, X11 grabs, the GlobalShortcuts portal | Screenshot R6, R7, R9 [E]; Microsoft, ShareX [?] | correct | - |
| Single instance, autostart, theme, snap layouts, window placement | App shell R5, R8, R10, R11 [E]; Chromium [?] | correct | - |
| Clipboard thread, folder picker on Windows, app lists | Screenshot R4, R12; recording R13 [E] | correct | - |
| Two mechanisms kept the screens on | R9 | duplicate, now one | #10b |
| OS code only in the platform crate | Constitution IV | correct, tested | - |
| A thread's panic never reaches the log | None cited (Rust's panic hook) | fault | #10c |
| Windows: the tray menu held open stalls the main loop, then reads as a wake (found by T053) | The system's suspend and resume events, to study in #10c | fault | #10c |
| Linux tray checked once at start | tray-icon re-adds itself on Windows [C]; Chromium watches the tray service [?] | gap | #10d |
| Linux keep-awake: one fallback | Firefox WakeLockListener.cpp tries six [C] | gap | #10d |
| Linux folder picker needs the FileChooser portal | rfd falls back to zenity [?] | gap | #10d |
| Linux without global shortcuts (Sway): the notice does not say why | xdg-desktop-portal-wlr has none [?] | gap | #10d |

### Findings with no spec

Findings no spec had when the tables were written. None stops the app. Placed by the maintainer
(2026-12-25): the first two groups in #10c, the third in #10d, and the last, rated "nice", in no
spec: it stays only here.

- **In our own code (#10c)**: preparing a device again clears its *missing* mark for the live and not for
  the recording. It came from two copies that drifted, and the merge kept both behaviors on purpose
  (FR-001). The code marks it `#10c` (`app/src/features/device_source/logic.rs`).
- **The live's server under load (#10c)**: a shorter wait for a request's head when most slots are taken
  (the other half of the slots finding).
- **Rated "should" or "measure" (#10d)**: the reason in the window-only hotkeys notice; a larger PipeWire
  quantum when the output reports gaps.
- **Rated "nice" (no spec)**:
  - Video: HDR capture cards, chroma position, color signaling per encoder, a DPI-unaware window
    at 150 %, late audio in the mix.
  - Audio: silence written before the output starts, a lock-free bridge, event sounds clipped on
    Bluetooth, an endpoint renamed while the app runs.
  - Desktop: `_NET_WORKAREA`, the GTK theme fallback, a parent for the Wayland folder dialog.
  - Live: two more security headers, refusal counters in the log, the event stream reopened after
    a 403, ManagedMediaSource's streaming events, a STUN resend, another external port on a real
    conflict, PCP and NAT-PMP, double NAT told from CGNAT, a README line on carriers that throttle
    plain HTTP.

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

## R10. What the moves taught (T006-T053)

- **The shape held.** Every feature fits `handle(event, &Ctx) -> Vec<Out>` (R7) on the event
  loop; threads stayed in the executors and the services. The seven orders of R8 each have a router test.
- **Queued instead of nested was safe.** Reactions that ran inside others now run later in the same
  drain. The regression pass on both systems found no behavior different from `main`, only some log
  lines in another order. Each accepted difference is in [handoff-history.md](handoff-history.md).
- **Some events need a reading of the system.** The logic cannot take it (it is pure), and taking it
  on every event is waste. `features::Bound::handle` reads it only for the events that decide with it
  (camera access, the PC's addresses, `panels::source::Found`) and hands it over with the event.
- **A fact is for reading, a note is for acting.** A fact holds only the latest state, so a feature
  that reads it later can skip one in between. Where every change must act, such as the preview's
  output opening and closing for the event sounds, it goes as a note.
- **The router keeps a little work of its own**: showing the window, letting it go, writing the
  settings (`Msg::Shell`).
- **Copies hide drift.** Merging the recording's and the live's device code showed one difference
  nobody had chosen (R6, "Findings with no spec").
- **Latency did not change** (SC-002, [measurements.md](measurements.md)), glass to glass, median:
  Linux 30.5 ms on `main` and 29.9 ms on the branch; Windows 29.2 ms and 29.7 ms.
- **The regression pass found three faults the diagnosis had missed**, all the same on `main` and all
  in the roadmap's #10c: the Linux blocked state, the Auto audio row, the Windows tray menu.
- **Limits of the system, not ours**: through the Linux portal, a closed window reads as the sharing
  being stopped, a minimized window keeps sending frames, and a monitor turned off gives black frames
  (KDE). The capture card gives no frames after the Windows PC sleeps, with CapturaX closed too.
