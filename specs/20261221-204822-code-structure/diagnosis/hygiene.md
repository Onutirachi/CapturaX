# CapturaX code hygiene audit (duplicates, workarounds, dead code)

Repo state: `main` at 8a2fa9d (hardening merged). Read-only audit. Tools: git grep, bash scripts,
`cargo clippy --workspace --lib --bins -- -W unused_crate_dependencies -W unreachable_pub`
(log: scratchpad/clippy.log). `cargo udeps`/`machete` not installed; Python not available.

Findings are ordered by impact on reliability for users on other PCs.

---

## A. High impact (reliability on other PCs)

### A1. Thread panics never reach the log file
- No `std::panic::set_hook` anywhere in the workspace (`git grep panic::set_hook` → nothing).
  `app/src/log.rs` installs the logger only. A panic on any of the ~35 named worker threads
  (`encoder-probe`, `capture-watch`, `live-accept`, `record-still`, audio/pipewire/WASAPI threads,
  clipboard, hotkeys...) goes to stderr only; the log file a user sends has no trace.
- 11 places discard a join result (`let _ = x.join()`), dropping the panic payload:
  `crates/platform/src/audio.rs:428`, `linux/hotkeys/x11.rs:110`, `windows/hotkeys.rs:87`,
  `windows/audio/loopback.rs:359,363,380,383`, `record/src/feeder.rs:351`,
  `record/src/pipeline.rs:651,1318`, `settings/src/store.rs:122`.
- Most worker threads are detached and their owner waits on a callback/channel; a panic means the
  callback never comes. Example: `record::encoders::probe_encoders` (encoders.rs:172) — a panic
  inside `validate_all` means `on_ready` never runs and the Record panel never gets its encoders.
- No `windows_subsystem` attribute / `/SUBSYSTEM` link arg found: today stderr is a console. If
  packaging later hides the console, panics vanish completely.
- Fix: a panic hook in `app/src/log.rs` that logs thread name, message, location (and a short
  backtrace) at error level, then chains the default hook. Small, proven (every desktop app does it).

### A2. Hardware encoder check: 1 s budget includes driver start-up
- `crates/record/src/encoders.rs:165` `CHECK_LIMIT = 1 s`; the clock starts at line 241, before
  element creation, `configure`, pipeline linking and `set_state(Playing)` (which opens the CUDA /
  D3D / VA context). Message at :289 "no key frame within 1 s".
- On a slower PC or a cold driver (first NVENC/AMF/QSV open is often 0.3–1.5 s), a working
  hardware encoder is dropped silently and recording/live fall back to software x264 (CPU load,
  frame drops). Only visible in the log line "encoders: ... in N ms".
- Fix: start the limit after the pipeline reaches Playing (or measure only the encode), and/or a
  larger limit (e.g. 3–5 s); the probe already runs off the main thread.

### A3. Device error resolution relies on a 1 s sleep (Windows)
- `crates/capture/src/session.rs:98` `LISTED_AFTER = 1 s`, used at :707: after a pipeline error the
  thread sleeps 1 s, then re-reads the device list to tell Disconnected from Failed (comment: the
  list still has an unplugged device for a moment, T044 / research R6).
- Timing compensation: on a slower PC or another driver the lag can exceed 1 s and the user gets
  "Failed" instead of "Disconnected" (and no automatic reopen when the device returns).
- Fix: decide on the monitor's `Removed` event (already exists in `capture::monitor`) with the
  sleep as an upper bound, instead of a fixed wait.

### A4. Latency bubble uses constants calibrated on one setup
- `app/src/latency.rs:20` `C_WINDOWS = 6.3 ms`, `:24` `C_LINUX = 16.3 ms` — "card processing and
  the monitor's own delay" from the maintainer's ezcap + monitor (T040 runs). Every PC shows the
  measured part plus these constants. Not a crash risk, but the number shown on other hardware is
  biased by a fixed offset. Options: label it an estimate, or show only the measured part.

### A5. Lock `expect`s on the audio path (inconsistent with the rest of the code)
- `crates/record/src/pipeline.rs:339,380,389,420` `self.state.lock().expect("the parts' lock")`
  in `Parts::add/push/remove`, called from audio capture threads (WASAPI / PipeWire callbacks via
  the taps). The rest of the codebase uses `lock().unwrap_or_else(|e| e.into_inner())`. A poisoned
  lock would cascade panics into the platform audio threads (see A1: unlogged).
- Fix: use the same poison-tolerant pattern.

### A6. Other production `expect`/`unwrap` (28 total outside tests)
Per crate: app 10, record 9, live 6, capture 1, platform 1, settings 1. Most are invariants
("just made", "checked") and are safe. The ones on device/network paths:
- `crates/live/src/server.rs:211` `set_nonblocking(true).expect(...)` and `:232`
  `thread spawn ... .expect("the OS starts the acceptor thread")` — on the main thread at Go live;
  a failure panics the whole app instead of a "live failed" notice. Low probability; easy to map
  to an error (Server::start returning Result).
- `crates/live/src/stun.rs:43`, `crates/live/src/viewers.rs:37`
  `getrandom::fill(..).expect(...)` — network threads / key minting. Very low probability.
- `crates/record/src/pipeline.rs:751,796,1132,365` `static_pad("src").expect` — GStreamer element
  invariants; acceptable.

---

## B. Duplicates

### B1. Recording vs live device source (copy with drift) — medium
`app/src/app/device_source.rs` vs `app/src/app/live_device.rs`:
- `HeldDevice` (device_source.rs:~33) vs `LiveDevice` (live_device.rs:~32): same fields
  (id, waiting, missing) + `native`.
- `record_device` :56 vs `live_device` :48; `prepare_device` :78 vs `prepare_live_device` :77
  (same hold/acquire/`SourceVideo` construction from `Mode`, same waiting logic);
  `device_waiting`/`device_wait_until`/`tick_device` vs `live_device_waiting`/
  `live_device_wait_until`; `recorded_session_event` :178 vs `streamed_session_event` :243
  (same missing/FirstFrame state machine).
- `START_WAIT = 5 s` defined twice (device_source.rs:26, live_device.rs:28).
- Drift already present: live resets `held.missing = false` on prepare (live_device.rs:104),
  recording does not (fine today because prepare runs once per Start, but it is the kind of
  divergence copies accumulate).
- Fix: one `HeldSource` type + generic `prepare_held(consumer, ...)`, consumer-specific parts as
  parameters.

### B2. Two session hubs with the same skeleton — low/medium
`app/src/sources.rs` (device hub) and `app/src/screens.rs` (screen hub): both a generic
`Backend` trait, a `Consumer` enum (two enums: sources.rs:19 and screens.rs:~27),
`acquire/release/close_all/close_entry/tap/untap/tap_dropped/alone/holds/number/playing`.
Differences are real (sizes, window polling, fallback), and both are well tested (14 + 13 tests),
so this is a design note rather than an urgent fix. `app/src/inputs.rs` is a third hub with the
same "taps + reopen on return" idea.

### B3. Record and Stream panels: Slint globals and their Rust bindings — medium
- `Record` (record-panel.slint:56) and `Stream` (stream-panel.slint:31) globals share 55
  property/callback names (audio-sources, app-added, input-added, source-moved, system-toggled,
  quality-*, screens, windows, cast-*, view, viewing, ...).
- Rust binds the Audio callbacks twice with identical bodies: `app/src/app.rs:~2990–3060`
  (record) and `app/src/app/stream_rows.rs:72–140` (`bind_audio`). Same for quality callbacks.
- Slint globals cannot share an interface, so a macro (or a small generic helper taking closures)
  is the usual fix.
- `RecordButtons` (record-panel.slint:178) vs `StreamButtons` (stream-panel.slint:188): same
  View/Back-to-preview button block; acceptable.

### B4. Small helper copies — low
- `chosen_device`: `app/src/record_panel.rs:39` vs `app/src/stream_panel.rs:312` — identical
  except `settings.recording` vs `settings.live`.
- `typed_mbps`: `record_panel.rs:583` vs `stream_panel.rs:302` — identical except the range
  constant (`RECORD_BITRATE_MBPS` vs `LIVE_BITRATE_MBPS`). Move to `panel_common.rs` with the
  range as a parameter.
- `START_LIMIT`/`QUIT_LIMIT`: `app/src/recording.rs:22,24` and `app/src/live.rs:33,36` (5/5 vs 5/3).
- `bubble_text/bubble_display/bubble_index` in live.rs:826–853 and recording.rs:888–916: parallel
  enum mappings, not a real duplicate (different enums); fine.
- Already shared well: `panel_common.rs` (device rows, audio list ops, cards), `log::civil_from_days`
  reused by screenshot.rs, `recording::elapsed_text` reused by live.rs, `record_audio::typed_app`
  wraps `record_panel::typed_app`.

### B5. Cross-language copy without a sync check — low
`viewer/src/glow.ts:6–22` mirrors `app/src/render/glow.rs:16–36` (TAU 150 ms, MAX_STEP 100 ms,
UPDATE 15 ms, BLUR_SIGMA 2, SATURATION 1.5, LIFT 0.5, ALPHA 0.9, EDGE_GROW 0.05). No test checks
they match. A test in `crates/live/tests` (or app/tests) that greps the TS constants would keep them
in step.

### B6. Platform crate
Windows/Linux pairs (`windows/*.rs` vs `linux/*.rs`) are the façade pattern (lib.rs → os::*); the
neutral logic is already in the façade files (`capture.rs`, `net.rs`, `hotkeys.rs`, `tray.rs`).
Only trivial look-alikes (`log_once` in both notify.rs, `menu_text` in both tray.rs with different
escapes). COM init is in two places with different apartments (audio MTA `windows/audio/mod.rs:31`,
file dialogs STA `windows/files.rs:51,141`) — correct, not a duplicate. Example
`crates/platform/examples/shortcuts_probe.rs:164` copies `linux/portal.rs:37 request_path`
(examples cannot use crate-private items): acceptable.

---

## C. Dead code

### C1. Stale test-only API on a production type — fix
`app/src/screens.rs:141, 442, 448, 459`: `#[cfg_attr(not(test), allow(dead_code))] // the live (T046)`
on `Acquired::number`, `Registry::number`, `Registry::size`, `Registry::holds`. The live is built
(direct link merged) and does not call them (only tests do; the `holds` calls in
device_source.rs/live_device.rs are on the *device* hub `sources.rs`). The comment is stale and the
allow hides genuine dead code. Move them into the test module (or a `#[cfg(test)] impl`).

### C2. Unused Slint properties
- `app/ui/theme.slint:185` `Theme.text-xl`, `:189` `Theme.radius-l` — never read anywhere.
- Every other global property/callback (Record, Stream, Prefs, Texts, WindowState, Menus,
  Tooltips, Grips, Input, AudioRow, BubbleControls, Rows) is used by Rust or Slint; private
  ones (`tokens`, `ids`) are used inside their global. All 97 `Texts` strings are used.

### C3. i18n
`app/lang/pt-BR/LC_MESSAGES/capturax.po` (329 msgids, no obsolete `#~`). `app/tests/i18n.rs:285`
`every_catalog_matches_the_ui` fails on missing/stale/empty/fuzzy entries, so there are none.

### C4. Settings fields
All `pub` fields of `crates/settings/src/model.rs` are read in `app/src` (checked by name).

### C5. Cargo dependencies / features
`-W unused_crate_dependencies` on lib/bin targets: no warnings (dev-dependencies not checked).
No `[features]` sections in any crate.

### C6. Test hooks in the public API — acceptable
`crates/capture/src/test_source.rs:44 test_without_frames`, `:50 test_that_stops`:
`#[doc(hidden)] pub`, used only by `crates/capture/tests/pipeline.rs`. Acceptable for integration
tests; could be behind a `test-support` feature.

### C7. `pub` wider than needed (visibility only, not dead)
124 `pub` items in the library crates are never referenced outside their crate (list:
scratchpad/pubuse_short.txt). Examples: platform `hotkeys.rs:189 windows_mod`, `:206 x11_mask`,
`:302 windows_vk`, `:312 x11_keysym`, `:383 to_portal`, `single_instance.rs:20 TIMEOUT`;
capture `analysis.rs:21 sample_luma`, `RangeDetector`, `frame.rs:183 PlanePool`,
`mode.rs:176 modes_from_caps`, `session.rs:68 ErrorCode`, `tags.rs:49 STANDARDS`;
record `encoders.rs:54 CANDIDATES`, `:349 configure_live`, `feeder.rs:59 Pacer`,
`pipeline.rs:41 MIX_TITLE`; live `viewers.rs` (`Mint`, `Admit`, `admit`, `revoke_all`...),
`upnp.rs` (`Service`, `services`, `GATEWAYS`, `LEASE`), `hls.rs:40 Hls`;
settings `model.rs:11 RECENT_LIMIT`, `:13 DEVICES_LIMIT`, `:966 write_into`.
clippy `unreachable_pub`: platform 126, settings 1, app 1876 (binary crate: meaningless).
Low priority; `pub(crate)` would let the compiler find dead items in these crates.

### C8. `_`-prefixed fields
`_timers` (app/screen_source.rs:209), `_tap` (source_portal.rs:77), `_guard` (render/mod.rs:591),
`_thread` (sound/tap.rs:301, deliberately not joined, documented), `_ended`/`_alive` locals:
all RAII guards, justified.

---

## D. Lint suppressions (all of them)

| Location | Lint | Judgment |
|---|---|---|
| `crates/capture/src/frame.rs:143` | `clippy::too_many_arguments` on `Frame::new` (9 args) | Tolerable; a builder/struct would remove it. Low. |
| `crates/platform/src/capture.rs:134` | `dead_code` (reason: held, stops capture on drop) | Justified (RAII). |
| `crates/platform/src/linux/nvml.rs:40` | `dead_code` (kept for its Drop) | Justified. |
| `crates/platform/src/power.rs:9` | `dead_code` (dropping releases the hold) | Justified. |
| `crates/platform/src/linux/files.rs:67` | `clippy::unnecessary_cast` (statvfs field types differ by target) | Justified. |
| `crates/platform/src/capture.rs:174,182,192,203,231,241,245,251,271,282,319,338,350,361,373` | `cfg_attr(not(windows), allow(dead_code))` | Justified: pure helpers compiled everywhere so Linux CI tests them. `cfg(any(windows, test))` is the stricter alternative. |
| `crates/platform/src/net.rs:101,123` (`not(linux)`), `:152` (`not(windows)`) | same | Justified, same reason. |
| `crates/platform/src/screencast.rs:123,138,164,176` | same pattern | Justified. |
| `crates/platform/src/tray.rs:139,150` | same, with reason | Justified. |
| `crates/platform/src/activation.rs:16` | `not(linux)` dead_code | Justified. |
| `app/src/screens.rs:141,442,448,459` | `cfg_attr(not(test), allow(dead_code)) // the live (T046)` | **Not justified** (C1): stale, hides dead code. |
| `app/tests/platform_boundary.rs:199` | inside a string fixture | n/a. |

No `#![allow]` at crate level, no `#[expect]`, no `clippy::` allows other than the two above.

---

## E. Workarounds, sleeps, polling, magic numbers

No `TODO`, `FIXME`, `XXX`, `HACK`, "workaround", "for now"(as a plan) comments in production code
(`until` hits are behavioral descriptions). Production `thread::sleep` (9):

| Location | What it compensates | Proper fix possible? |
|---|---|---|
| `crates/capture/src/session.rs:707` `LISTED_AFTER` 1 s | Windows device list lags an unplug | Yes — see A3. |
| `crates/capture/src/session.rs:642/655` `wait_for_signal` polls every 50 ms / 250 ms on a thread per session | No-signal (5 s) and stall (3 s) watchdog | Works; a `Condvar`/`recv_timeout` on first-frame would avoid the poll. Low. |
| `crates/live/src/server.rs:1166` `ACCEPT_POLL` 10 ms | Non-blocking `accept` loop so the server can stop and linger refused sockets | Works (100 wakeups/s while live). Blocking accept + self-connect to wake, or `poll` on the socket. Low. |
| `crates/platform/src/windows/gpu_capture.rs:418` `WATCH_EVERY` 250 ms | Polls `GetDeviceRemovedReason` and foreground window for cursor | OBS polls the same way; fine. |
| `crates/record/src/pipeline.rs:593` `STILL_WAIT` 1 s | Timeout thread for the recording screenshot | Fine (timeout, not sync). |
| `app/src/render/mod.rs:730` | Occluded window: non-blocking acquire would spin the render loop | Justified; floor = half a frame. |
| `app/src/router.rs:107` | Quit waits ≤2 s for the UPnP cleaner thread by polling `is_finished` every 10 ms | Channel `recv_timeout` would be cleaner. Low. |
| `crates/platform/src/lib.rs:272,281` / settings `store.rs:202,217` / others | test code | — |

Other timing/magic constants worth knowing (105 `Duration` consts in total):
- `record/encoders.rs:165 CHECK_LIMIT 1 s` — A2.
- `app/latency.rs:20,24` — A4.
- `app/render/mod.rs:177 HOLD_LIMIT 100 ms` + `hold_for_resize` (:347) — KWin placed the window
  wrongly leaving fullscreen if an old-size frame was committed (research R5). Compositor
  compensation, documented, bounded. Fine.
- `app/render/mod.rs:680 STALL 250 ms` — treats a long acquire as "compositor not presenting".
  Heuristic; on a heavily loaded PC an acquire >250 ms drops Follow-the-monitor mode until the
  window is shown again. Worth watching in logs ("an acquire waited N ms").
- `platform/windows/audio/loopback.rs:57–61` `ACTIVATION_LIMIT 2 s`, `RETRY_EVERY 3 s`,
  `RETRIES 5` — per-app audio retry; cause and OBS reference in hardening research R11. Justified.
- `platform/windows/camera.rs:18 ANSWER_WITHIN 500 ms`, `windows/thumbnails.rs:38 FRAME_TIMEOUT
  500 ms` — bounded waits on OS answers; on slow PCs may give "unknown"/no thumbnail. Low.
- `capture/session.rs:101 NO_SIGNAL_AFTER 5 s`, `:105 STALL_AFTER 3 s` — spec'd (hardening FR-001).

---

## F. Error handling smells

- `unwrap`/`expect` in production: 28 (A6). Tests use them freely (fine).
- `let _ =` total 195. On I/O: `app/src/log.rs:80,94` (log rotation `rename`), `:124` flush;
  `screenshot.rs:186,198,238` (cleanup of partial files: fine); `live/server.rs:1224–1225`
  (refusal answer write/shutdown: fine); `record/pipeline.rs:1432,1469` (remove part file: fine);
  `settings/file.rs:110` `dir.sync_all()` (fine on Windows where it fails by design).
  `set_state(Null)` results discarded in ~15 teardown places: normal GStreamer practice.
  Join results discarded: see A1.
- Panics in threads: see A1 (no hook) and A5 (lock expects on audio threads).

---

## G. Platform boundary (constitution IV)

- No `windows::`, `windows_sys`, `libc::`, `#[cfg(windows|unix|target_os)]` or `cfg!(...)` in
  `app/` or the non-platform crates. Enforced by `app/tests/platform_boundary.rs` (checks direct
  dependencies against an OS-crate list and every platform `cfg` in sources).
- Runtime branches on `platform::IS_WINDOWS` (a `const` from `crates/platform/src/lib.rs:49`):
  ~25 uses outside platform (app.rs 6, app/source_cards.rs 8, audio.rs 3, screens.rs 3,
  source_portal.rs 1, hotkeys.rs 1, latency.rs 1, ui.rs 1, bubbles.rs 1). Judgment: acceptable
  and testable (both branches compile and run in tests), and they are product decisions (Win vs
  Super label, Screens/Windows tabs exist only on Windows), not OS API calls.
- `crates/capture` and `crates/record` pick GStreamer elements by name (`d3d12screencapturesrc`,
  `d3d12upload/convert/download`, `pipewiresrc`, `nvjpegdec`, `d3d12mjpegdec`, `nvh264enc`,
  `qsvh264enc`, `vah264enc`, Media Foundation plugin load in encoders.rs:~229) and choose by
  `ElementFactory::find`, not by `cfg`. GStreamer is the portability layer, so this is within the
  rule's letter; OS knowledge does live outside platform, which is reasonable for media.
  `capture/session.rs:46` `context.windows` flag (passed from app) changes error mapping only.

---

## H. Tests

Per crate (`#[test]` count, includes integration tests; ignored in parentheses):
app 587 (1), settings 86, platform 160 (1), capture 81, audio 79, record 67 (8: GPU/encoders),
live 174 (1: public STUN).

app/src per file (tests / lines):
- **0 tests**: `app/screen_sessions.rs` 151, `app/device_source.rs` 270, `app/live_device.rs` 284,
  `app/record_quality.rs` 325, `app/access.rs` 381, `main.rs` 434, `app/record_audio.rs` 479,
  `app/source_cards.rs` 492, `app/recorder.rs` 565, `app/stream_rows.rs` 575,
  `app/source_portal.rs` 651, `app/streamer.rs` 945.
- Thin: `app.rs` 2/4022, `app/screen_source.rs` 4/1372, `ui.rs` 5/914, `notices.rs` 5/617,
  `sound.rs` 6/1159, `app/view.rs` 2/280, `present_log.rs` 1/175.
- Well covered: preview.rs 83, audio.rs 54, recording.rs 52, live.rs 43, record_panel.rs 34,
  stream_panel.rs 20, screenshot.rs 19, hotkeys/stats/render 18 each, inputs 17.

The untested `app/app/*` files are the glue (`impl App` methods wiring hubs, pipelines and UI), about
5.4k lines; the decisions are mostly delegated to the pure, tested modules. Pure helpers in the glue
that could be tested cheaply: `record_quality.rs:289 codec_name`, `:298 vendor_name`;
`source_cards.rs:464 every`, `:472 shown_name`, `:482 size`; `record_audio.rs:451
move_shown_source` (track numbers stay with places); `source_portal.rs:135 who`, `:143 consumer`.
The riskiest untested logic is the state handling duplicated in B1 (device_source/live_device:
waiting, missing, release) and `streamer.rs` (Go live / Apply / server restart sequencing).

---

## Suggested order

1. Panic hook (A1) — small, makes every other failure on users' PCs diagnosable.
2. Encoder check budget (A2).
3. `LISTED_AFTER` → monitor event (A3); lock expects (A5); server start `expect`s (A6).
4. Remove the stale screens.rs allows (C1) and the two unused Theme properties (C2).
5. Merge device_source/live_device (B1), Audio binding macro (B3), small helpers (B4).
6. Latency constants decision (A4); `pub(crate)` pass (C7); glow sync test (B5).
