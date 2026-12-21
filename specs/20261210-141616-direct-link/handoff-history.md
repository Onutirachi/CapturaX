<!-- The old handoff.md, copied whole and unchanged on 2026-12-17. Not read at the start of a session: search it when a detail is missing. What still holds is in handoff.md. -->

# Handoff: Direct Link Live

**Updated**: 2026-12-16 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

## State

US1 is built and committed through T042, T079 and T080–T083 (local only, nothing pushed).
T043 part 1 (the maintainer with the ezcap, the PS5 and the iPhone, 2026-12-13) found the issues
fixed by T080–T083; the maintainer checked them running on 2026-12-14 (Stream panel Quality,
bubble and footer, Record FPS tag, the page's dock, popovers, settings and ambient light on the PC
and the iPhone, the comeback after Stop and Go live): all work. Committed as a25f374 (app) and the
viewer commit after it; the two cover four tasks because several files mix them. T043 part 2
(SC-001 on Windows, 2026-12-14) passed and is committed (2ff3250). T043's CachyOS part ran the same
day with a simulated capture device (maintainer's choice: the ezcap stayed on Windows) and passed;
it found T084 (the port refused for a minute after Stop on Linux), fixed. **T043 is done; US1 is
complete.** US2 started: T044 (the screen hub's pure core), T045 (the hub in the app) and T046
(the live's screen and window source) are done. T047 (the Source tabs) is done: checked on
CachyOS and Windows, validated by the maintainer and committed. T048 (Quality for a screen or window) is done and committed. T085 (full-rate Windows capture) is
done: checked with the maintainer on the AOC at 144 Hz (measurements/acceptance.md), validated and
committed. T049 (per-app sound for the live) is done: checked on CachyOS by the agent and on
Windows by the maintainer (two apps, volumes, the ezcap's input, Discord off), validated and
committed. T050 (View in preview for the live) is done: checked by the maintainer on Windows
(device, screen and window, the preview's device, recording and live together, a minimized
window, Stop), validated and committed. T051 (US2's scenarios on Windows with the maintainer)
passed; its finding (empty output slots) and a code comparison with OBS and Sunshine
([reference-comparison.md](reference-comparison.md)) led to T086 (the feeder on grid deadlines,
which also fixes video stamped one frame late when the source is faster than the output), T087
(the live's VBV) and T088 (each viewer's send buffer), done unattended on 2026-12-15 with the
maintainer's go and committed. The rest of the comparison went to a new spec (hardening, its own
branch stacked on this one). US3 started: T053 (the UPnP messages, pure)
T054 (the client and the fake router), T055 (the live's router openings), T056 (the IPv4 states), T057 (the IPv6 link), T058 (the password), T059 (the viewer limit), T090 (the limits for
viewers behind one router), T091 (one tab per browser) and T060 (port held by another program) are done. T052 waits for the iPhone (not available on
2026-12-15). T061 (the server probe) is done on both systems. T062 (the maintainer's network) is done: **US3 is complete**; US2 still waits for T052 (iPhone). US4 started: T063 (pending changes, pure) is done; T064 (Apply in the streamer) is done; T065 (the dots and Apply in the panel) is done; T066 (the port locked during a live) is done; T067 (two viewers on Windows, SC-005) passed: **US4 is complete**. US5 started: T068 (the Live keys) T069 (the dock's popover), T070 (the tray), T071 (the taskbar) and T072 (the live screenshot) are done; T073 (US5's scenarios) passed on both systems: **US5 is complete**. T074 (edge cases) is done, its two Windows checks left to T077. T075 (docs) is done. T076 (the long runs): the Windows half passed; its CachyOS half waits for the ezcap there. T077 (browsers and look) is started: the page and the app at 640 × 360 are checked; the phones are not.

## Done in the session before (2026-12-21, T077's Android phone and SC-001 on Balanced)

- SC-001 again on the Balanced plan, windowed, 5 min without and with a live: +0.1 ms at the median and the
  p95, **pass** (measurements/latency.md, `target/t076/run-r.ps1`).
- Chrome on the maintainer's Android phone, on 5G through the public address: everything works (play, sound,
  volume, fullscreen, settings, themes and languages, password, "Live ended"); the 5G is too slow for 6 Mbps
  (measurements/acceptance.md "Browsers and the page's look").
- Before the run the ezcap did not open (OBS had held it). `pnputil /restart-device` was refused ("waiting
  for a system restart"); a disable and enable of the controller (`Disable-PnpDevice`, `Enable-PnpDevice` as
  administrator, its instance id `PCI\VEN_1B73&DEV_1100&SUBSYS_11001B73&REV_10\6&9197FF2&0&00000011`, only the
  ezcap under it) was run and the card opened; its output was lost, so whether it did it is not certain.
- The settings backup had `presentation = "lowest-latency"`: the maintainer's Follow monitor was already lost
  before this run.

## Done in this session (2026-12-16, T077 started)

- The page plays in Chrome, Edge and Firefox on Windows and Firefox on CachyOS, with sound after the click; its
  look is checked (measurements/acceptance.md "Browsers and the page's look").
- Fixed: the page's settings cut **Video shadow** at 640 to 766 px and under 388 px wide (viewer/style.css;
  FR-027 changed: compact under 800 × 520, as the app). Viewer and `capturax-live` tests pass.
- The app at 640 × 360: three faults fixed (popovers under the bubbles, settings categories that did not scroll, the
  LIVE bubble's eye), the first two in parts shared with Record and the settings (acceptance.md "The app at 640 × 360").
  fmt, clippy and `cargo test --workspace` pass on Windows; built and run on CachyOS.
- A second column for the bubbles that do not fit in one (preview extras FR-017, approved by the maintainer):
  info-bubbles.slint `column-fits`, `in-second`, `column-y`.
- The Windows PC ran on the High performance plan from 2026-11-14 to 2026-12-16 (FL Studio set it), T076 included; it is
  now on Balanced, the maintainer's choice. Repeat one short latency run (5 min) on it with the next Windows checks.
- **The displays stay on while a device's preview plays on screen** (device preview FR-035, research R19, approved by
  the maintainer): platform `keep_displays_on`, app.rs `update_awake`. fmt, clippy and `cargo test --workspace` pass on Windows; on
  CachyOS checked with a 30 s timeout (acceptance.md "Displays kept on"). On Windows accepted by the maintainer with the
  PS5 playing (38 min, the timeout at 15).
- **Left**: Chrome and Edge on Linux (not installed on CachyOS); the iPhone and the Android phone; on Windows, Go
  live with a closed window and the PC's sleep during a live.
- `~/capx/t055src` on CachyOS has this session's changed files, but not c2aa14d.
- `~/capx/t055.sh` deletes the app's log and restarts the simulated camera each time it is sourced.

## Done in the session before (2026-12-16, T076's Windows half)

- Passed: SC-001's preview part (PS5, measurements/latency.md), SC-002 and SC-010 (measurements/acceptance.md "The
  long run on Windows").
- SC-001's glass to glass passed: the live adds nothing (34.1 and 33.2 ms with it, 33.5 without, read at the
  screen's top), and the PS5 filmed as in T033 gives 29.7 ms (29.0 then). Follow monitor: 35.1 ms.
- SC-003: the page filmed is at −35 to −43 ms (limit ±45), the sound early; after 30 min only
  estimated, −40 to −48 ms. Accepted by the maintainer.
- SC-001 runs with the default presentation: the maintainer's own setting is Follow monitor.
- **Left: CachyOS's half** (no Windows check left that needs the card): it starts with T043's open check.
- Scripts in `target/t076/` (viewer.mjs: headless Chrome, Edge or Firefox measured inside the page).
- The viewer page does nothing to keep a phone's screen on (no Wake Lock: it needs HTTPS).

## Done in the session before (2026-12-16, a still screen's recording)

- Found by the maintainer, a commit of its own (by its code the defect is also on `main`, Record): recording
  a still screen or window failed with "no frame within 5 s". Its only frame came some 40 ms before the
  recorder was built and only the live kept it. screen_source.rs `Sink` now keeps the last frame for both, and
  `ScreenSession::tap` begins with the session's last one, for a consumer joining an open session.
- Checks: two new tests (each fails without its fix), fmt, clippy and `cargo test --workspace` on Windows.
  Accepted by the maintainer on Windows (a still screen, a still window, the live's own still screen); nothing was
  run on CachyOS.

## Done in the session before (2026-12-16, T075)

- README: the Live section (panel, keys, viewer page), "Opening the port", "When the link does not
  open" (No UPnP, CGNAT, Port closed, the firewall on both systems), the viewer page's build.
- AGENTS.md status, product.md's Spec column, roadmap #10 "done" with T052 and T076–T078 named pending.
- product.md texts brought to what the specs decided: F28 "Live ended", F38 the page starts muted,
  F50 the Live and Record keys start with the saved choices (they do not open the panel).
- Found, not changed: roadmap #14's command still says Ctrl+Shift+F9 / F10 open the panel as a
  compact window; its spec decides, as today the keys start without a window.

## Done in the session before (2026-12-16, T074)

- The PC's sleep ends the live: platform `uptime` (sleep included), `live::slept`, read in
  streamer.rs `live_event` before each event. Neither rule first planned works (research R16
  "Sleep"): the wall clock cannot tell a sleep from a clock adjustment, and Linux does not count
  suspend-to-idle as time asleep.
- The other edge cases needed no code: a router test for a changed address was added; Apply with
  nothing different was checked in T064, the router's address in T056.
- Checks: fmt, clippy and `cargo test --workspace` on Windows; clippy, the app's and the platform's
  tests and the app on CachyOS, suspended for real (measurements/acceptance.md "Edge cases";
  `target/t074/`).
- **Left for T077, on Windows**: the sleep during a live, and Go live with a closed window.
- Found, not changed (device preview, also on `main`): app.rs `tick` takes a clock adjustment of more than
  10 s for a wake and opens the preview's device again; `platform::uptime` would tell them apart.

## Done in the session before (2026-12-16, US5: T073)

- US5's scenarios: 1 to 3 by the agent on CachyOS, 1 to 4 by the maintainer on Windows, all passed
  (measurements/acceptance.md "User Story 5"). No code changed.
- `~/capx/t055src` on CachyOS holds 3755cb8 (files copied, not a clone), built in release.

## Done in the session before (2026-12-16, US5: T072)

- app.rs `request_output_screenshot(output)` and `output_still`: the recording's and the live's
  screenshot in one path, through the running `Recorder::still`; `UserEvent::OutputStill` and
  `screenshot::Image::Still` say which output. `EventNotice::NotLive` is the notice "Not live".
- While a live starts the key says "Not live", as the recording's does. Between an Apply's two pipelines
  nothing is taken, logged only (a missing click, as for any frame that does not come); not run in the app.
- `Worker::write` returns whether it queued the job (clippy: the job it gave back was too large an error).
- Checks: fmt, clippy and `cargo test --workspace` on Windows; clippy, the app's and the record
  crate's tests and the app on CachyOS (measurements/acceptance.md "The live screenshot"); accepted by the
  maintainer on Windows.
- **KDE runs one action per key** (maintainer, 2026-12-16; recording FR-036, direct link FR-031, a commit of
  its own): under the Wayland portal each hotkey has its own key, so US5's scenario 4 is for Windows and X11.
  KDE itself asks to reassign a taken key, between two CapturaX actions too; hotkeys.rs `registered`
  proposes a shared key for its first action only. Checked on CachyOS (acceptance.md "One key per action").
- Found while checking it, a commit of its own (the defect is also on `main`, Record): the recording and
  the live read a device's colors by its height and not in the matrix it declares, so the C920 (BT.601 at
  1080p) came out with shifted hues. `Plan::input_matrix` (from `SessionEvent::Playing`), None for a
  screen or window; the output stays BT.709 from 720p up (recording FR-027, research R6). Measured on
  CachyOS (measurements/acceptance.md "The device's color matrix").

## Done in the session before (2026-12-16, US5: T070, T071)

- platform tray.rs: `Activity` and `set_activity` replace `set_recording`; `create` takes the icons of
  the four activities; the menu has **Live** / **Stop live** (pt-BR "Ao vivo" / "Parar transmissão").
- icon.rs `tray_icons(activity)`: the dots drawn once; the live's is blue (maintainer; the accent
  orange is the X's own color); with both, the live's behind the recording's, half a dot to its
  left (maintainer, from `target/t070/layouts.png`).
- T071, changed by the maintainer: the taskbar button shows the tray's icon instead of Windows' overlay
  badge (platform `set_taskbar_icon`; spec FR-037, research R17). The badge's animation goes with it.
- app.rs `show_activity`, called by the recording's and the live's status, sets the tray and the taskbar.
- While a live starts the tray still reads Live and shows the panel (live.rs): it does not cancel.
- Fixed on the way: the tray turned on during a recording showed the plain icon and Record; on Linux
  Record did not hand the click's activation token to the window.
- Checks: fmt, clippy and `cargo test --workspace` on Windows; clippy, the app's and the platform's
  tests and the app on CachyOS (measurements/acceptance.md "The tray").
- Accepted by the maintainer on Windows, the lost badge animation included.

## Done in the session before (2026-12-16, US5: T069)

- popover-button.slint (NEW): the Record button's popover taken out of record-button.slint, its
  buttons the children; record-button.slint and live-button.slint (NEW) are built on it. Opening one
  popover closes the other.
- stream-panel.slint `StreamButtons`: the footer's buttons, shared with the popover (`popover`: Copy
  link also without a live). `go-live(bool)` and `stop(bool)` say whether the popover asked.
- access.rs: `LinkRow.unknown` (no lookup has answered yet) keeps the popover's Copy link on; it runs
  the check and copies when it ends (`copy_waits`). Opening the popover reads the settings, the port
  and the PC's addresses again and asks nothing outside the PC. "Link copied" now follows the
  clipboard (`Stream.link-copies`), in the footer too.
- After a lookup that failed, the popover's Copy link stays off until Access shows, a live starts or
  the Streaming settings change (FR-002: off with the card's text).
- Checks: fmt, clippy and `cargo test --workspace` on Windows; clippy, the app's tests and the app on
  CachyOS (measurements/acceptance.md "The dock's Live popover"; files copied to `~/capx/t055src`);
  accepted by the maintainer on Windows.

- Found by the maintainer, a commit of its own (the defect is also on `main`, Record): **View in
  preview** of a screen or window that does not change stayed empty until it changed (1.7 to 5.6 s in
  their log). A screen session keeps its last frame (tap.rs `Taps::keep`) and the view's tap begins
  with it; view.rs `view_changed` makes that tap, after the video thread takes the session. Two new
  tests in crates/capture; on CachyOS the picture comes 2 ms after the click (a portal screen);
  accepted by the maintainer on Windows. Not run by the agent:
  an Apply with the view on.

## Done in the session before (2026-12-16, US5: T068)

- hotkeys.rs: `live_screenshot` and `live` in the table; app.rs: the Live key is
  `go_live(GoFrom::Hotkey)`; main.slint `live-key`, passed to the Stream panel, for the tooltips.
- A start by the key (or the popover, T069) with a portal source and nothing picked shows the Stream
  panel (`show_live_cast_tab`); from the panel's own Go live it stays the notice.
- The task said a refused start shows the window; FR-033 and recording FR-035b say the notice alone,
  its button showing it. The spec was followed, the task's text corrected.
- **Live screenshot** has its row and key but does nothing until T072.
- Found and fixed, a commit of its own (the defect is also on `main`, Record): a button that went away
  under the pointer left its tooltip on screen. main.slint hides it when a panel opens or closes and
  when a recording or a live starts or ends.
- Checks: fmt, clippy and `cargo test --workspace` on Windows; clippy, the app's tests and the app
  on CachyOS (measurements/acceptance.md "The Live key"); accepted by the maintainer on Windows. CachyOS's clone was not used: the files were
  copied to `~/capx/t055src`.

## Done in the session before (2026-12-16, US4: T067)

- SC-005 10 of 10 and US4's scenarios 1 to 4, all passed (measurements/acceptance.md "Changing the live
  with two viewers"). No code changed.
- For later measurements with a phone: `target/t067/proxy.mjs` (port 8790, in front of 8787) adds a
  timing script to the page, so any browser reports by itself; `run.mjs` drives the app through the
  hook (`target/t064/hook.rs`, built from a copy in `target/t067/src`).

## Done in the session before (2026-12-16, US4: T066)

- settings-panel.slint: `FieldRow.locked-tip` (as the select's): the field grayed, the lock beside it,
  what was being typed dropped when the lock comes. `Prefs.streaming-port-locked`, set in
  streamer.rs `show_live` from the wait for the source until the server has closed.
- `LockMark` moved from record-panel.slint to lock-mark.slint (NEW), unchanged.
- Checks: fmt, clippy and `cargo test --workspace` on Windows; the app on CachyOS
  (measurements/acceptance.md "The port locked during a live"; `target/t066/`). Not run in the app on
  Windows (T067, scenario 4).

## Done in the session before (2026-12-16, US4: T065)

- stream-panel.slint: `Stream.pending` (four bools, the categories' order), `can-apply`, `apply()`.
  panel-shell.slint: `category-marked(index)` draws the dot (the other panels leave it unset).
  icon-button.slint: `text` makes it a text button with its icon. The mockup's look.
- streamer.rs `show_pending`: after each Stream panel choice, when the device rows are shown again, and
  each second during a live. `live::Live::pending` is empty while an Apply runs.
- screen_source.rs `own_fps`: a screen opened at a lower FPS keeps its own rate, so a higher FPS is
  pending (found by the maintainer, checked by them on Windows; validated).
- Checks: fmt, clippy and `cargo test --workspace` on Windows; the app on CachyOS
  (measurements/acceptance.md "The panel's dots and Apply"; `target/t065/`).

## Done in the session before (2026-12-16, US4: T064)

- streamer.rs: `apply_live`, `live_pending() -> live::Pending`, `swap_sources`, `live_source_ready` (a source that
  opened: Go live or the Apply goes on). The rules are in data-model.md "Live" ("The swap").
- live_device.rs: a device only the live holds opens again in the mode its Resolution and FPS ask
  for, and the Quality rows start from its largest mode. screen_source.rs: `reopen_live_screen`, the
  portal's pick known by its token (`HeldScreen.token`), the live's last frame kept (`Sink.last`).
- Checks: fmt, clippy and `cargo test --workspace` on Windows; CachyOS with two pages
  and Windows with a window, a screen, the ezcap and the C920 (measurements/acceptance.md "Apply in
  the streamer"). The hook and scripts are in `target/t064/`.
- **To decide with the maintainer** (from before T064): a webcam with no Resolution or FPS chosen
  streams in its largest mode even when that is 2 fps (the C920: 2304×1536), and at 480p in 5 fps
  (`live::open_mode`, `stream_panel::largest_mode`, FR-010).
- Found, not changed: after an Apply that removes the password, a page already on the password
  screen stays there until the viewer acts.

## Done in the session before (2026-12-16, US4: T063)

- app/src/live.rs, pure, not wired (`allow(dead_code)` with T064 on what T064 calls; remove it
  then): `Choices { live, streamed, native }`, `Streamed::chosen`, `pending(saved, applied)` →
  `[Source, Audio, Quality, Access]`, and on the machine `set_applied`, `pending` (nothing
  without a live), `volume_applied`. The comparison rules are in data-model.md "Live".
- `Event::Apply { changed, source }`; `Command::Restart` became `RestartServer`, `DropPipeline`,
  `SwapSources` (answered by `Event::SourcesReady`), then `BuildPipeline` and `OpenSources`.
  Agent's readings, told to the maintainer: Apply with its source gone is refused and the live goes
  on; a new pipeline that serves nothing for 5 s ends the live.
- **For T064**:
  - The streamer answers `SwapSources` with `SourcesReady` at once, the sources unchanged: do the
    swap there (`live_source`, whose wait comes back through `go_live`, must hand in
    `SourcesReady` while applying, and a wait that fails a `SourceError`: today
    `live_source_not_playing` hands in a Go live, ignored during a live, and
    `cancel_live_wait` expects a start).
  - Call `set_applied` in `build_live_pipeline`: after the source is ready, so the portal token
    the live's own session renewed is already saved and lights no dot. `live_volume` calls
    `volume_applied`.
  - `native` is the source's own size and rate. For a device only the live holds it must be the
    largest mode: `show_stream_quality` takes the mode the session runs in, so during such a live
    the Quality rows would offer nothing above the size the live opened it in (from reading the
    code, not seen running).
  - A held screen keeps the size it was opened at (`prepare_screen` returns it when the target is
    the same): a Quality change on the same screen must reopen it or be scaled in the pipeline.
- Checks: fmt, clippy and `cargo test --workspace` on Windows. Not run on CachyOS (no Linux code).

## Done in the session before (2026-12-15, US3: T062)

- The maintainer's network, all of it passed (measurements/acceptance.md "The maintainer's network").
  SC-006 used a TCP relay in place of Wireshark (not installed).
- The maintainer's 5G is poor (1.6 to 7.0 Mbps): the live opens there but stutters even at 1.5 Mbps.
  It proves the link from the internet, not smoothness.
- T061's reconnection once a minute does not happen in a page in front at 35 Mbps (5 min, local).
- The Bitrate field (Stream and Record panels) saves each edit, as FR-010 says: before, a value typed
  without Enter was lost on **Go live**. Checked by the maintainer in the app on Windows; not run on
  CachyOS. A commit of its own: the defect is also on `main` (Record).
- For later, in docs/roadmap.md: the viewer quality (#18), the Bitrate row and the stretched frame on
  restoring the window (#17).
- Scripts in `target/t062/`: wire.mjs (SC-006), front.mjs (`PW=<password> node front.mjs <seconds>`:
  pauses, media requests, Mbps and dropped frames of the app's running live).

## Done in the session before (2026-12-15, US3: T092)

- viewer/src/background.ts (NEW): `Background` (pure) and `startBackground`; main.ts stops the
  player (`Player.release`) and keeps the event stream. viewers.rs: `events_opened`,
  `events_closed`; a counted key keeps its place while its events are open, so a short reconnection
  of the media no longer plays the viewer sounds. events.rs: a quiet event stream looks every 0.5 s
  whether its page is still there (it took up to 15 s).
- Checks: workspace tests, 71 Node tests, clippy and fmt on Windows; headless Edge
  (measurements/acceptance.md "Stopped in the background"; `target/t061/`: bg-make.mjs,
  bg2-make.mjs). The test feed of `target/t429/tmp_tabs.rs` freezes the picture about 10 s in, where
  its 10 s clip repeats, with or without this change. Accepted by the maintainer in the app on
  Windows. Not run on Firefox, Safari or a phone (look at it in T062 and T052).

## Done in this session (2026-12-15, US3: T061)

- crates/live/examples/probe.rs (NEW): about 16 s; exits with 1 on anything but the refusal of
  contracts/http.md. No server code changed. A 1 MB head may also end in a reset without the 431
  (the server closes with the rest unread): the probe accepts both.
- Checks: workspace tests, clippy and fmt on Windows; the app on CachyOS with `strace` (installed
  there) and `--stats`, and on Windows with Process Monitor (measurements/acceptance.md "Server
  probe"; `target/t061/`: t061.sh, win.ps1, elevated.ps1, win.mjs; Process Monitor in procmon/).
- **Found, left as it is unless it shows in a tab in front** (the maintainer: links are open on many
  PCs, tabs left behind are expected): a viewer's page that reconnects about once a minute at 35 Mbps, likely a
  background tab whose buffer fills (acceptance.md, the same section). Not reproduced on purpose.

## Done in the session before (2026-12-15, US3: T060)

- crates/live/examples/hold_port.rs (NEW): holds 127.0.0.1:8787 (or the given port) until killed;
  the loopback is enough to hold the port (P3) and brings no firewall question. The states and the
  refusal were already built (T035, T056): no app code changed. A test in app/src/live.rs takes a
  port really held through `platform::net::listen` to the refusal.
- **Port closed** is checked when Access shows, at Go live and when the settings change: freeing the
  port with Access open does not clear the tag by itself, but Go live works.
- Checks: workspace tests, clippy and fmt on Windows; the app on CachyOS
  (measurements/acceptance.md "Port held by another program"; `target/t060/`). Not run in the app on
  Windows: T062 has it.

## Done in the session before (2026-12-15, US3: T090, T091)

- T091, approved by the maintainer: viewer/src/tabs.ts (NEW), the `elsewhere` screen (screens.ts,
  index.html, style.css, lang/), main.ts: `opened` claims the live, `taken` lets go, `watchHere` takes
  it back, `turn` makes what was waiting give up. A browser's tabs share one viewer key
  (`capturax.key`, `mint_or_keep`), so the count, the sounds and the limit do not move. A reload
  still plays leave and join: its stream closes before the new one opens.
- The iPhone's volume slider (found by the maintainer: it stayed at 100%): iOS undoes a set volume a
  moment later, so controls.ts looks again after 300 ms; there the button only mutes (FR-027).
- Checks: 67 Node tests, workspace tests, clippy and
  fmt on Windows, headless Edge (measurements/acceptance.md "One tab per browser"; `target/t429/`:
  tabs.mjs, shared.mjs, tmp_tabs.rs). Accepted by the maintainer in the app on Windows,
  with a friend's iPhone. Not run on Firefox nor on CachyOS.

- The `429` that left a second page on the spinner: both limits were too low for the page, which
  makes 26 requests and opens up to 6 connections. Two pages within half a second passed the 30
  requests; four pages passed the 12 connections. crates/live/src/server.rs: 128 connections in
  total, 64 per address, a burst of 400 requests, then 30 a second as before (contracts/http.md,
  R6). Past ten pages at once from one address a page can still stay on the spinner.
- A unit test fails if the page grows past what ten viewers may ask.
- Checks: workspace tests, clippy and fmt on Windows; headless Edge against the real server fed the
  recorded stream (measurements/acceptance.md "Viewers behind one router"; `target/t429/`). Not
  run on CachyOS nor in the app.

## Done in the session before (2026-12-15, US3: T059)

- stream-panel.slint: the **Viewer limit** select in Access, above Password; `AccessUi::ViewerLimit`
  saves `live.viewer_limit` and calls `live_set_viewer_limit` (streamer.rs) on a running live.
- viewer/src/player.ts: at "Live full" the player asks again every 5 s and plays when there is a
  place (added to FR-017 and R11: before, the page stayed there until a reload). The HLS fallback
  asks for the playlist first, so it also says "Live full" (before: an endless spinner).
- Checks: workspace tests, 60 Node tests, clippy and fmt clean on Windows; CachyOS and headless Edge
  (measurements/acceptance.md "Viewer limit"; `target/t059/`: run.mjs, raise3.mjs). Not run in the
  app on Windows.
- Found two pages opened within half a second from one address leaving the second on the spinner
  (`429` on its scripts): fixed by T090.

## Done in the session before (2026-12-15, US3: T058)

- stream-panel.slint `PasswordRow`: dots, each edit saved (`AccessUi::Password`,
  `settings::cut_password`). The running live keeps the one it started with; `restart_live` already
  passes the saved one (US4's Apply).
- viewer/src/key.ts (NEW): `askKey(password)`, `needsPassword(status)`, tested. main.ts: `connect`
  reads `/api/status` first, then a key or `lock()`; `unlock` is **Watch**; the `password` event
  disconnects and connects again. The accepted password stays in the browser
  (`capturax.password`) and is tried first; a refused one is erased. The password screen has its own ground and no watermark; the
  logos load lazily (two requests fewer in a page load).
- Checks: workspace tests, 60 Node tests, clippy and fmt clean on Windows; CachyOS and headless Edge
  (measurements/acceptance.md "Password"; `target/t058/`: fresh.sh, page.mjs, many.mjs).
- Found the 12 connections an address may have reached by quick reloads (a closed page's events
  count up to 15 s): the page then stays on the spinner. Fixed by T090.

## Done in the session before (2026-12-15, US3: T057)

- access.rs: `gather_access` reads `platform::net::global_ipv6()` (Access shown, Go live, every 30 s
  during a live); without an address a chosen `ipv6` is saved as `ipv4`.
- `Found.pinhole` and `router::State.pinhole` are the address the router lets in (was a bool): the
  tag shows only while it is the address shown. A live whose address changes does not open the new
  one on the router: its link shows without a tag.
- stream-panel.slint: the IPv6 tag's tooltip and the line under the field; pt-BR texts.
- Checks: workspace tests, clippy and fmt clean on Windows; CachyOS against the fake router with a
  made-up address (measurements/acceptance.md "IPv6 link"; `target/t057/b.sh`, fakeigd.py there
  now answers pinholes, `all.png`). Not run: the app on Windows, a real IPv6 viewer.

## Done in the session before (2026-12-15, US3: T056)

- router.rs: the live's thread tells `Event::Found(State { router, pinhole })` after the search and
  when it changes; it reads the external address every 60 s. A refused renewal is told; a port
  another PC took is dropped without unmapping it. `check(port, pc, send)` asks the router before a
  live and opens nothing (`UserEvent::RouterChecked`).
- access.rs: before a live, Access shown → the router, then STUN only when it gives no address.
  During a live the live's thread answers; its first answer brings STUN when needed, never again.
  `live_upnp` keeps the switch as the live started: a change waits for the next live (spec FR-030).
- Settings, Streaming: **Open the port on the router (UPnP)** (`Prefs.streaming-upnp`).
- Checks: 10 tests in router.rs, workspace tests, clippy and fmt clean on Windows; CachyOS against
  the fake router (measurements/acceptance.md "IPv4 states"; `target/t055/t056.sh`, screenshots in
  `target/t056/`). Built there in `~/capx/t055src` (a copy, not a clone; kept for the next tasks).

## Done in the session before (2026-12-15, US3: T055)

- app/src/router.rs (NEW): a thread per live. `Keeper::start(pc, after, send)` finds the router, maps
  the port, opens the pinhole, renews every 20 min (a pinhole the router lost is made again) and
  closes both side by side after `stop()`; `clean(left, pc, send)` at the app's start. It sends
  `Event::{Opened, Closed, Ended}` (`UserEvent::Router`); `record` keeps `live.openings`, saved at
  once (`store.flush`). streamer.rs: `open_router`, `clean_router` (called from main.rs),
  `router_event`.
- A start's thread waits for the one before (`Lives.router_before`), so a cleanup or the live before
  never unmaps the new live's port. `Ended` waits for the server and the openings
  (`Lives.stopping`): Ending lasts up to about 2 s with a router that stopped answering.
- IPv6 on miniupnpd routers: accepted as it is, in docs/product.md "Future ideas" (maintainer).
- Checks: 8 tests in router.rs; workspace tests, clippy and fmt clean on Windows. CachyOS end to end
  against a fake router (measurements/acceptance.md "Router openings"); scripts in `target/t055/`
  (fakeigd.py, run.sh, all.sh, crash.sh) and on that PC in `~/capx/`. Not run in the app on Windows.

## Done in the session before (2026-12-15, US3: T054)

- crates/live/src/upnp.rs: `discover(local, wait)`, `Router::{external_ipv4, mapping, add_mapping,
  add_pinhole, renew, remove, service}`, `router_at(service, control_url)`; wired to nothing yet.
  `Opening` is `Port { port, client }` or `Pinhole { id, client }`. New `UpnpError::Unsupported`
  (no IPv6 firewall service). contracts/live.md is updated.
- Settled: a saved opening also keeps the service's type (`service` in `[[live.openings]]`,
  `settings::Opening.service`; an entry without it is dropped).
- Requests go only to local IPv4 addresses (research R14).
- **For T055**: every call blocks up to 2 s for each request (`add_mapping` makes two on `725`):
  run them on a thread. `remove` is `Ok` when the router no longer has the opening; `renew` of a
  lost pinhole is `Refused(704)` (add it again). Save `router.service(&opening)`'s `kind` and
  `control_url`.
- miniupnpd routers refuse a pinhole asked over IPv4 (research R14 "Known gap"): accepted.
- Checks: crates/live/tests/upnp.rs (12 tests against the fake router) 10 of 10 on Windows and on
  CachyOS; workspace tests, clippy and fmt clean on Windows. A real search on the maintainer's
  network gives `NoAnswer` in 2.0 s, as expected.
- The CachyOS clone is on `feat/20261215-012231-hardening` (96c25a4), used by that spec's
  session; its direct-link branch is old (628ff9b). Check its branch before any `reset --hard`.
  /tmp/capturax.bundle there (its `origin`) now holds only this branch from b1568df to f0f4cd9.

## Done in the session before (2026-12-15, US3: T053)

- crates/live/src/upnp.rs, pure, wired to nothing yet: `search`, `location` (only a gateway's
  answer, only plain HTTP), `services(description, location)` (`Service { kind, control_url }`),
  `Action` (`name`, `header`, `body`), `accepted(status, body)`, `external_address`,
  `mapped_client`, `pinhole_id`, `UpnpError`. Tested with every file of tests/data/upnp.
- `WANPPPConnection:2` is accepted too (the Livebox; research R14 updated).
- For T054: `714` (`NO_SUCH_ENTRY`) from `GetSpecificPortMappingEntry` means no mapping
  (`Ok(None)`). A pinhole's id is a `u16`, `Opening.id` is text.
- Settled in T054 (above): a SOAP request names the service's type (`WANIPConnection:1`, `:2`, PPP),
  but `router_at` and the saved `Opening.router` hold only the control URL. Either try the types
  in turn or save the type (contracts/live.md and settings-file.md change first).

## Done in this session (2026-12-15, T051, T086–T088, unattended)

- T051 with the maintainer: all scenarios work (measurements/acceptance.md). Finding: a 144 fps
  screen recording at 129 frames a second (two-slot frames, a VBR file).
- reference-comparison.md: OBS and Sunshine read in five areas (five subagents, read only).
- T086: crates/record/src/feeder.rs rewritten (research R21 "The feeder on grid deadlines");
  15 pure tests; checked by the agent on the AOC with a 60 fps ball (target/t086/run.ps1): 144.00
  and 60.00 frames a second, every slot once, gst-discoverer 144/1 and 60/1. Not run: a live
  (same feeder; a frame at the output's rate still goes out on arrival).
- T087: NVENC and x264 live VBV of an eighth of a second of the maximum rate (probe
  target/t087/probe.sh). AMF has no such property in GStreamer 1.28.8. Not checked by eye: the
  key frames' quality on a live (look at it in T052).
- T088: each stream viewer's send buffer half a second of the live's rate. Test
  `a_reader_that_stops_reading_skips_with_the_systems_own_buffers`: Windows 4.4 s with or
  without the fix (loopback holds little), CachyOS 5.1 s, and no skip within 8 s without it.

## Done in this session (2026-12-14, US2: T050)

- view.rs: `App.viewing: Option<screens::Consumer>` replaces `Recordings.viewing` (whose source
  shows: the recording's or the live's; the last pressed wins: `start_view` stops the other's
  view first). `can_view(consumer)`, `toggle_view(consumer)`, `end_view(consumer)` (no-op unless
  that consumer is viewed), `view_changed(consumer)` (same), `show_view` sets `Record` and
  `Stream` `can-view`/`viewing`. device_source.rs: `held_device(consumer)`,
  `device_viewable(consumer)`, `device_viewed(consumer)` (the live's `LiveDevice.missing` is now
  `pub(super)`). screen_source.rs: `view_screen(consumer, sink)` and `screen_viewed(consumer)`
  through the hub's `Slot::View` per consumer (or the portal's `set_view`); `held` is
  `pub(super)`.
- The live: `release_live_device` / `release_live_screen` end its view (the live's end returns to
  the preview); the live's window minimized/restored, reopened, back, a missing screen and a
  missing/back device call `view_changed(Live)`. `show_live` calls `show_view`.
- UI: `Stream.can-view`, `Stream.viewing`, `Stream.view()`; the footer's eye / eye_off button
  between Copy link and Stop, hidden for the preview's device (`StreamUi::View`). Texts reuse the
  Record button's "View in preview" / "Back to preview" (already in pt-BR).
- app/tests/i18n.rs: a literal with no letters (the live bubble's `·`, from the "fixes before
  T050") is not user-facing text; the test failed on the clean tree. Folded into the stream
  quality commit that brought the `·`.
- Checks: 536 app tests, i18n, clippy `-D warnings`, fmt clean on Windows; release built. The
  maintainer (2026-12-14): all scenarios work. The portal (Linux) view was not run.
- Not done: Apply (US4) will have to keep or end the view across the restart.

## Fixes before T050 (2026-12-14, folded into their commits)

Found by the maintainer, checked running and validated; folded into the commits that brought them:
the Stream footer's **Copy link** is a filled chip (Access link commit); on the page the ambient
light is on at first (FR-027 updated), a popover keeps its value while off and reads **Muted** for
the sound, and only the settings rows scroll, under a fixed close control (viewer dock commit); the
live bubble's separator is the recording bubble's `·`, time, dot, eye and number 4 px apart
(stream quality commit). Roadmap #17 notes the drawn 4 px dot for every bubble later.

## Done in the session before (2026-12-14, US2: T049)

- **Pure**: `stream_panel::audio_view(settings, window)` reads the live's list as a
  `settings::Recording` (System, volume, sources and `exclude` from `[live]`, or the picked
  window's list; the known apps from `[[recording.apps]]`), so the Record panel's helpers serve it;
  `stream_panel::edit_audio` writes an edit back (System, volume and sources to `[live]` or to the
  window's list, `exclude` to `live.exclude`, the known apps to `recording.apps`);
  `live_in_effect`; `audio_rows(inputs, known, settings, window)` is
  `record_panel::list_rows` (new, `audio_rows` calls it). `stream_panel::AudioRows` is gone (the
  Record panel's is used). live.rs: `live_sources` (System when on, then the list),
  `Mixed::{System, Source(kind, id)}`, `mixed`, `live_tracks` (System and apps from parts),
  `live_exclude`; `live_inputs` removed. recording.rs: `exclude_keys(exclude, sources)`.
  Tests: `the_live_keeps_its_own_list_and_exclusions_and_shares_the_known_apps`,
  `a_window_makes_its_app_the_lives_only_app_source_unsaved`,
  `the_live_mixes_system_its_inputs_and_apps_at_their_volumes`, the mix-index test with `Mixed`.
- **App**: streamer.rs attaches System (`CaptureTarget::System { exclude: live_exclude }`) and
  apps (`CaptureTarget::App`) through `Sound::record_apps`, inputs as before; `Lives.window_audio`
  (set by `pick_live_window(handle, app_key)`, dropped by `drop_live_window`, used by
  `live_settings()`); `Lives.mixed: Vec<Mixed>`; System's volume reaches a running live too.
  stream_rows.rs: `AudioUi` gains AddApp, TypedApp, InSystem, ExcludedApp, Browse, Picked;
  `edit_live_audio(listed, edit)`. record_audio.rs: the app watcher runs while the Record or the
  Stream panel is open; `known_app_lists()` keeps both panels' icons; `audio_source_row`,
  `app_sheet_row`; `browse_app(panel)` sends the dialog's answer to the panel that asked.
- **Slint**: `RecordSheet` moved to audio-sheets.slint (record-panel.slint re-exports it);
  `Stream.sheet` is a `RecordSheet`; `Stream.excluded`, `app-rows`, `app-*` callbacks; the Stream
  panel's AudioList has Choose apps and **+ Add app**, and its sheet shows Add device, Add app and
  Choose apps; AudioList's `apps` switch removed (no one turned it off any more). pt-BR: "Apps
  switched off stay out of the live", "The app's sound joins the live's mix and leaves System.".
- Checks: 536 app tests, workspace tests, clippy and fmt clean on Windows; build and app tests on
  CachyOS. **CachyOS run by the agent** (measurements/acceptance.md "per-app sound in the live"):
  the excluded app is silent (−140 dBFS) and the other heard, an App source joins as its own part.
  The CachyOS clone holds this session's files copied by tar (not committed): after the commit,
  `git checkout -- .` there before the next bundle. Config restored from
  `~/capx/capturax.toml.bak-t049`.
- **Windows, the maintainer (2026-12-14)**: two apps as their own sources at different volumes,
  the ezcap's input with them, System with Discord switched off: all as expected; validated.
  (The release binary must be built with `cargo build --release`: a plain `cargo build` left
  the old release.) The window's app as the only source was not reported separately; T051's
  window scenarios cover it again.

## Done in the session before (2026-12-14, US2: T085)

- **Design**: research R21. crates/platform/src/windows/gpu_capture.rs is our own Windows
  Graphics Capture (`platform::capture::GpuCapture`, `GpuTarget`): a D3D11 device of the default
  adapter (multithread protected), a free-threaded frame pool, `MinUpdateInterval` half the frame
  period (at least 1 ms, `min_update_interval_100ns`), the cursor on, no border, the client area
  cropped (`client_box`, `client_in_frame`), pictures copied into reused NT-shareable textures and
  wrapped as `D3D11Memory` through GStreamer's D3D11 library (FFI to `gstd3d11-1.0` in the
  platform crate: the platform boundary test forbids `cfg(windows)` in crates/capture, so
  crates/platform now depends on `gst`). `CoIncrementMTAUsage` once, so any thread may create and
  drop the WinRT objects.
- crates/capture/src/screen.rs: `ScreenSource::Fed` (`appsrc` leaky 2 ! `d3d12upload`, whose
  11-to-12 copy stays on the GPU), `ScreenSession::open_fed(…, start)` (the starter runs once the
  pipeline plays; what it returns is dropped first at close), `Feed::{push, end}` (pictures
  stamped with their composition time on the pipeline clock; `end` is EOS → `Lost`);
  `ScreenSource::Duplication` (`capture-api=dxgi`). No framerate capsfilter on the fed path.
- app/src/app/screen_sessions.rs: `GpuCapture::full_rate()` → fed sessions for screens and
  windows; else a screen through DXGI and a window through GStreamer's WGC.
- crates/record/src/feeder.rs (`Pacer`): a frame goes out at its slot's exact time (`time_of`,
  `slot × 10⁹ / fps`; the nearest slot to its pts), and a frame whose slot already went out
  takes the next one (at most one late) instead of being dropped. Both found in the checks: the
  first made a window recording's plain copy fail ("Buffer has no PTS"), the second lost up to 20
  new pictures a second as the screen's refresh drifts across the slots. With integer intervals
  the live's 100 ms chunks broke (`a_live_stream_of_a_4_3_input_at_1080p`): hence the exact times.
- Probes: crates/platform/examples/full_rate.rs (the capture alone) and
  crates/capture/examples/new_pictures.rs (new pictures a second in a file). Results in
  measurements/acceptance.md: 140–142 new pictures a second for the screen and the window, in the
  live and the recording (48 before). What is missing is Chrome's own: do not play the live in
  the Chrome that shows testufo, nothing over the page.
- Not checked: HDR (Windows converts to SDR in the BGRA pool; `tonemap` remains on the fallback
  only), the fallback before 24H2 (no such Windows here), a window recording (T051).
- UI automation note: the AOC is the primary display, the CapturaX window lives on another
  monitor, and target/t047/lib.ps1's `Get-Window` picked a 16×16 window: its clicks landed on the
  testufo page. Do not reuse it without finding the main window first.

## Done in the session before (2026-12-14, US2: T048)

- stream_panel.rs: `QualitySource::Screen`; `quality_rows(QualityFrom, &Live)` with
  `QualityFrom::{None, Device(device, mode, kind), Screen { name, width, height, fps }}`;
  `QualityRows.screen` (the `ShownName`). `live_heights`/`live_rates` offer every step while the
  size or rate is not known (0: a portal source before it plays), as the recording's; the
  bitrate then counts 1080p60. Spec FR-010's lists are used (480p included for screens; tasks.md
  named only 1440/1080/720, the spec wins). Test `a_screen_offers_native_then_the_steps_below_it`.
- stream_rows.rs `show_stream_quality`: the source from `recording::video_choice(&live, …)`
  (the picked window first): a screen with its model name and refresh, a window with its title
  and its screen's refresh, the portal with the Stream card's size (`portal_source(Stream)`); the
  first items "Native (1080p)" / "Native (144)" ("Native" alone while unknown), no Preview tag.
  stream-panel.slint: `quality-number`, `quality-kind` (-1 none, 1 Screen, 2 Window) for "Screen
  N", "Screen", "Window", "No source to stream". source_portal.rs: the card image's size reaches
  Quality (`show_devices(panel)`).
- live.rs test `a_window_streams_at_the_chosen_resolution_and_fps_keeping_its_aspect` (1606x990
  at 720p60 → 1168x720@60, opened narrowed or scaled when joined). The plan itself was T046's
  (`HeldScreen` opens at `narrowed`, `lower_video` for a joined session).
- Not done: a session the recording opened at another size is the live's Native (R12), but
  Quality shows the screen's own size (not the session's) while both run.
- 534 tests, clippy and fmt clean. The maintainer checked it (2026-12-14): it works.
- **Maintainer's findings (2026-12-14)**: (1) Quality changes do not reach a running live: expected,
  Apply is US4 (FR-006). (2) The manual Mbps applies on Enter (or leaving the field), as the
  Record panel's field: decided to need no Enter and to reach a running live with Apply (spec
  Clarifications 2026-12-14, FR-010); built with US4. (3) **testufo.com in a 144 fps screen live:
  144 and 72 fps UFOs look the same and stutter.** Diagnosed (target/t047/ufo.ps1, raw-*.gray):
  the stream is 144 evenly spaced timestamps, but decoding a headless viewer's 30 s file shows
  only **48 new pictures per second**, each followed by 2 repeats. `d3d12screencapturesrc` alone
  (no app, 10 s of the AOC 27G2G4 at 144 Hz) gives the same: `capture-api=wgc` 48.1 new/s,
  `capture-api=dxgi` 118.1 new/s. WGC paces itself to at most 60 per second by default, which on
  a 144 Hz screen rounds to every 3rd refresh; `GraphicsCaptureSession.MinUpdateInterval`
  (Windows 11 24H2, build 26100) lifts it, but GStreamer 1.28.8's element has no property for it.
  The same cap hits the Record panel's screen and window recordings above 60 fps. A decision for
  the maintainer: DXGI for whole screens (windows stay WGC), or setting MinUpdateInterval
  ourselves (a patched or own WGC source). Decided: our own WGC source, T085 (FR-043).
  Re-measured with only the UFO on the screen: dxgi 142.6 new/s at 144 (the 118 was with Chrome
  playing the live on the next monitor), wgc 48 at both 144 and 288 sampling. How others solve it
  (sources read): OBS (PR #12759, merged 2026-11-28) sets MinUpdateInterval to half the output
  frame period; Apollo the same (PR #785); Sunshine 4 ms and paces from the frame's arrival with
  a high-resolution timer; WebRTC 1/max_frame_rate. Win32CaptureSample #82: default or below 1 ms
  gives ~50 fps on 144 Hz, 1 ms gives 144. GStreamer's element sets none and samples on a fixed
  clock grid (`AcquireNextFrame(0)` per tick for dxgi).

## Done in the session before (2026-12-14, US2: T047)

- **Shared pure layer**: the card models and helpers moved from app/src/record_panel.rs to
  app/src/panel_common.rs with their tests (`SourceTab`, `shown_tab`, `ScreenCard`/`screen_cards`,
  `WindowCard`/`window_cards`, `keep_places`, `by_place`, `thumbnail_items`, `initial_tab`,
  `CAST_TAB`, `initial_cast_tab`, `cast_image_size`, `shrink_icon`, `image_radius`,
  `round_corners`), and `Panel::{Record, Stream}`. `screen_cards`, `initial_tab` and
  `initial_cast_tab` take a `recording::SavedSource` (from `settings.recording` or
  `settings.live`). `stream_panel::device_rows` takes `window_picked` (a window picked in this
  run unchecks the device, as Record's). Test `each_panel_reads_its_own_saved_screen`.
- **Shared Slint**: app/ui/components/source-cards.slint (NEW) holds `RecordCard`, `RecordCast`,
  `Cards`, `SourceCard`, `CardGrid` (its `image-width` is now an in-out property the panel binds
  to its global's `card-image-width`), `CastCard` and `SourceCardTabs` (the Title bar switch,
  the grids, "No windows", Linux's Choose/card/Change and the "not available" state with a
  `unavailable-detail` text). record-panel.slint uses it (look and behavior unchanged; it
  re-exports the two structs for main.slint). stream-panel.slint: `Stream.source-tab`,
  `card-tabs`, `cast-tab`, `cast-available`, `screens`, `windows`, `card-image-width`,
  `title-bar`, `cast`, `casting`, the pick callbacks and `source-view-changed` (category or
  tab change; the panel's open/close `view-changed` now also reaches the cards). Never locked.
  pt-BR: "Stream a device instead" → "Transmita um dispositivo".
- **App**: app/src/app/record_cards.rs → **source_cards.rs** and record_portal.rs →
  **source_portal.rs** (git renames). One list, one thumbnail worker and one image cache serve
  both panels (only one is open); `Cards.shown` is `(Panel, SourceTab)`; `show_source_cards`
  fills both panels' models, each with its own choice (`recordings.window` /
  `lives.window`). Stream picks: `pick_live_screen`, `pick_live_window` (now also saves
  `live.source = "device"`, as Record's) and `live.title_bar`; never refused. The window's app
  as the live's only app source waits for T049. Linux: `Portals { record, stream }`, one
  `Portal` per panel; Go live takes the Stream panel's open cast (`take_panel_cast(panel)`,
  no second picker) and the end gives it back (`give_back_cast(panel, …)`), as Start/Stop
  for the Record panel; the token is `live.portal_token`. `UserEvent::SourceCards`,
  `UserEvent::SourceCast(Panel, CastUi)`; `cast_shot_event(number, event)`.
- Checks: 532 tests, clippy and fmt clean on Windows and on CachyOS (release build). **CachyOS
  run by the agent** (`~/capx/t047/`, screenshots s1–s12): the Stream panel's tabs read
  "Dispositivos" and "Tela ou janela"; Escolher opened KDE's picker, the screen picked showed
  the card with its image, the check and Alterar; Go live took "the panel's portal session 1"
  (no second picker), `[live] src=portal 1920x1080@120 tapdrop=0`; Stop → "stream panel: keeps
  portal session 1", the card stayed; after a restart the panel opened on Tela ou janela and
  restored the card by `live.portal_token` without the picker; the Record panel's tab restored
  its own token, unchecked (its source stayed the device). Config restored from
  `~/capx/capturax.toml.bak-t047` (the run's in `~/capx/capturax.toml.after-t047`). The CachyOS
  clone holds this session's files copied by tar (not committed); the T084 copies are in
  `git stash` there (drop it: T084 is committed).
- **Windows run by the agent** (maintainer's go, 2026-12-14; `target/t047/`, scripts
  `phase1-3.ps1`, screenshots `p1-*`, `p2-*`, `p3-*`): the Stream panel's tabs Dispositivos, Telas,
  Janelas; Telas showed the five screens with images, Hz and aspect tags; Janelas the windows with
  icons and images and the Barra de título switch (on → `live.title_bar = true`, off → false);
  the Notepad card picked, Go live streamed it at 1606x990@144 (the once-only resize from 1604,
  as the recording), a headless viewer got HTTP 200 (640 KB, then 402 KB); minimized → "live:
  the window is minimized", restored → "restored", closed → "the window closed", the live ended
  and the card left the grid. T046's deferred window check is covered. Config unchanged after the
  run. Phase 2's Notepad lookup by title failed (the new Notepad's `MainWindowTitle`); phase 3 used
  the handle from the log.
- The maintainer looked at the panel and validated it (2026-12-14); a screen still offers no
  Resolution and FPS in the Stream panel's Quality: that is T048.

## Done in the session before (2026-12-14, US2: T046)

- screen_source.rs is consumer-generic: `HeldScreen` serves `Consumer::Recording`
  (`recordings.screen`) and `Consumer::Live` (`lives.screen`); `prepare_screen(consumer, …)`,
  `screen_kind(consumer)`, `screen_tap_dropped(consumer)`; Playing, first frame, the hub's
  changes, the portal's events and Start's/Go live's limits reach whichever consumer holds the
  number. Consumer-specific ends: ready → `start_recording` / `go_live(lives.from)`; not ready →
  "No source to record" / `live_source_not_playing` ("No source to stream"); gone → the
  recording's events / the live's `WindowClosed`, `SharingStopped`, a missing screen only logged
  (the feeder repeats the last frame); Minimized/Restored → `live_set_minimized` (also read at
  every attach, so a window minimized at Go live shows it; a black first frame as the recording).
- streamer.rs `live_source()` uses `recording::video_choice` (now generic over `SavedSource`,
  from `settings::Recording` or `settings::Live`): `lives.window` (picked in this run) first,
  else `live.source`/`live.screen`; the live's Native is the session's size: `live::lower_video`
  (same rule as `lower_output`) gives `lives.lower`, so a session the recording opened bigger is
  scaled in the live's pipeline (`input_size`, d3d12convert). `Lives.from` keeps the last Go
  live's origin (LiveDevice's wait is now an instant); `live_source_waiting()` covers device and
  screen (go_live, the footer's Starting…, the end's release); `cancel_live_wait` releases both.
- Linux: the live's cast starts from `live.portal_token`; empty → "No source to stream" (the
  Stream panel's Choose comes with T047); its token is saved on `Started`; a live portal session
  is closed at release (no panel keeps it yet: T047 may give it to the Stream panel's card).
- **For T047**: `pick_live_screen(path)` (saves `live.source = "screen"`, `live.screen`, forgets
  the window) and `pick_live_window(handle)` (this run only) are ready, `allow(dead_code)` until
  the tabs call them; `pick_stream_device` already clears `lives.window`.
- The hub's resize (T045's open point): `Hub::alone(key, consumer)`; a session is reopened at
  the size `Playing` gave only by its opener while alone; a joiner (`HeldScreen.joined`) never
  adopts `Playing`'s size or rate (it used to take the source's rate: a recording joining a live's
  60 fps session would have planned 144). data-model.md "Screen hub" updated.
- Checked by the agent on Windows (maintainer's go, 2026-12-14; `target/t046/`, script
  `live-screen.ps1`): live of the AOC at 720p60 alone (the live opened session 2 at 1280x720@60,
  `[live] src=screen pushed=300/5 s tapdrop=0`); the Record key joined it ("Recording joined
  session 2 … at 1280x720@60", the file 1280x720, 25 s) and left it ("kept for {Live}"), the live
  went on; then the recording first at 1920x1080@144 and the live joined ("plan 1280x720@60 from
  1920x1080", `tapdrop=0`, "Live left session 3 … kept for {Recording}"), the recording's file
  1080p144, 57 s. The headless viewers got 403: the script's fault (PowerShell 5.1 drops the
  empty `--data-binary ''`, so no key); fixed in the script, not rerun (the server path is US1's,
  checked in T043). gst-discoverer reads the joined 720p60 recording as 60000/1001 (timestamps of
  a 144 Hz screen decimated to 60; look at it in T051 if it matters). Windows (minimize, restore,
  close) need the Windows tab: checked with T047 or in T051. 531 tests, clippy and fmt clean;
  test config restored.

## Done in the session before (2026-12-14, US2: T045)

- sources.rs `Numbers` (a shared `Arc<AtomicU64>`): `sources.numbers()` hands it to the screen
  hub's backend, so hub sessions, device sessions and portal sessions never share a number.
- app/src/app/screen_sessions.rs (NEW): the hub's backend `ScreenSessions` (`ScreenSession`s,
  events as `UserEvent::Screen`, the first frame of any **Feed** tap as `UserEvent::ScreenFrame`
  once per session); `OnBuffer::{Feed(sources::OnBuffer), View(ViewSink)}` (Feed is a depth-2
  tap, View is `ScreenSession::view`).
- screen_source.rs: `Target::{Screen(screens::Source), Portal}`; a screen or window is
  `acquire(…, Recording)` + a Feed tap; **View in preview** is the hub's View slot; the window
  poll, the missing-screen poll and the reopen are the hub's (`tick_screen` runs `screens.tick`
  and hands every `Change` to `screen_changed`, which dispatches per consumer: `Live` is a no-op
  until T046). Start's stages, `OPEN_WAIT`, `FRAME_WAIT`, the once-only resize (now
  `screens.resize`) and the black first frame are unchanged. The portal keeps its own session
  (`open_portal`). `App.screens` (`ScreenHub`), closed at quit before the source hub.
- Behavior notes: at `Playing` "minimized" is the hub's `seen.window` (read at acquire, then every
  250 ms); "already framed" is `seen.first_frame` (the processed event, not the tap's atomic);
  the `[record]` line's `tapdrop` now sums the drops across a screen's reopens.
- **For T046**: a recording that joins a session the live opened takes the session's size as its
  own (choices cleared, `resized = true`: never reopened). The other way round is open: the
  recording's once-only `screens.resize` at `Playing` reopens the session with every consumer's
  taps but sends no `Change` (a live that joined before the recording's `Playing` would see its
  session number change silently): handle it in T046 (e.g. a `Reopened` change from `resize`, or
  no resize when another consumer holds the session). The precise timers stay on `HeldScreen`;
  the live's screen source needs its own guard (or move it into the backend's session).
- Checked by the agent on Windows (maintainer's go, 2026-12-14; files in `target/t045/`): a
  62 s screen recording by the Record key (AOC 27G2G4 at 1920x1080@144, HEVC, `tapdrop=0`, one
  hub session, closed by the hub at Stop, the MP4 1:01.98 at 144 fps); a Notepad window from the
  Record panel's Windows tab: the resize at `Playing` (1604→1606 wide) through the hub, minimized
  and restored seen by the hub's poll, closed → "Window closed", the file saved. 529 tests,
  clippy and fmt clean. Test config restored (`target/release/capturax.toml`, `source =
  "device"`).

## Done in the session before (2026-12-14, US2: T044)

- app/src/screens.rs (NEW, not wired yet: `allow(dead_code)` outside tests until T045): `Hub`
  generic over `Backend` (`number`, `open(source, size, number)`, `close`, `tap`, `dropped`,
  `window_state`, `monitor(path)`); `Key::{Monitor(path), Window(handle)}`; `Source` carries the
  current `HMONITOR` or the window's title bar; `Consumer::{Recording, Live}`; taps in `Slot::Feed`
  and `Slot::View`; `acquire(source, size, consumer, now)` returns `Opened` or `Joined { size,
  seen }`; `playing`, `first_frame`, `lost`, `tick(now)`, `wake()` return `Change`s (`Minimized`,
  `Restored`, `Gone`, `Missing`, `Reopened`, `Back`) for every consumer; `resize` reopens with
  the taps. 9 tests. Design notes added to data-model.md "Screen hub".
- **For T045**: session numbers come from the backend: the app must give the screen hub the
  source hub's counter (today `Hub::next_number` on `sources`; e.g. a shared counter). The
  recording's Start logic (stages, `OPEN_WAIT`, `FRAME_WAIT`, the once-only resize, the black
  first frame, minimized at Start) stays in screen_source.rs as the `Recording` consumer; the
  hub's `seen.window` replaces its `window_state` call at `Playing`. The portal stays outside the
  hub.

## Done in the session before (2026-12-14, T043 on CachyOS, T084)

- **Decision (maintainer, spec Clarifications 2026-12-14)**: CachyOS ran with a simulated capture
  device; the real ezcap's short check there is at the start of T076 (it needs the card on CachyOS
  anyway). T051 is Windows only, so it is not the place.
- Simulated device: `sudo modprobe v4l2loopback video_nr=10 card_label="CapturaX Test Card"
  exclusive_caps=1`, fed by `ffmpeg -re -f lavfi -i testsrc2=size=1920x1080:rate=60 -pix_fmt
  yuyv422 -f v4l2 /dev/video10`, then `v4l2-ctl -d /dev/video10 --set-parm=60` (else the app reads
  @30). GStreamer's `v4l2sink` as the writer breaks `v4l2src`'s mmap reads ("Failed to allocate a
  buffer"); only `io-mode=rw` reads it. Virtual PipeWire sources do not show in **Add device**
  (hardware inputs only). Helpers in `~/capx/t043.sh` on the PC (copies with the run's scripts in
  `target/t043/`): `app_start` through `systemd-run --user` (a plain `nohup` app kept the SSH
  session open), `snap` with `spectacle -m` (`-f` saves nothing now), `fakecam`.
- **The CachyOS monitor was off at first**: all connectors `disconnected`, KWin on a
  "Placeholder-1" output (windows did not maximize, screenshots caught half animations). Check
  `/sys/class/drm/card*-*/status` before any UI test there.
- US1's scenarios 1, 3–6 passed (measurements/acceptance.md); SC-001 preliminary passed
  (measurements/latency.md): the live lowers `ready_ms` there (likely the CPU kept out of deep
  idle; not measured).
- **T084**: Linux `make_exclusive` sets `SO_REUSEADDR`; test
  `the_port_listens_again_right_after_a_live` (failed on Linux before the fix, passes on both).
  Research R6 and contracts/platform.md updated.
- ufw on CachyOS denies incoming: 8787/tcp was allowed for the run (maintainer's ok) and deleted
  after. The headless viewer (`target/t043/viewer.sh`: `POST /api/key`, `/api/events`,
  `/live.mp4` by curl) needs no window, a good LAN viewer for scripted runs.
- Left on CachyOS: the app closed, the loopback and the tone removed, `capturax.toml` restored
  from `~/capx/capturax.toml.bak-t043` (no `[live]` section, the ezcap as the preview's device);
  the run's file in `~/capx/capturax.toml.after-t043`.

## Done in the session before (2026-12-14, T043 part 2)

- SC-001 preliminary on Windows, the maintainer away: windowed +0.1 ms median / +0.2 ms p95,
  fullscreen +0.2 / +0.1, every received frame presented, live `tapdrop=0 queue=0 skips=0`, 6 Mbps
  automatic, one LAN viewer (CachyOS Firefox); no internet viewer (no phone at hand).
- **The Live key does not exist yet** (US5, T068): `sc001.ps1`'s first run pressed Ctrl+Shift+F9
  and measured four stretches without a live (kept as a baseline). `target/t043/sc001b.ps1` drives
  the live by mouse instead: the chrome shows when the pointer reaches the top 100 px; the dock's
  Live button is at (1876, mid + 80), the panel's Go live / Stop at (1294, mid + 220), its close at
  (1314, mid − 234), mid being the video area's centre (32 + (h − 32) / 2 windowed, h / 2
  fullscreen). Go live closes the panel; Stop keeps it open and asks nothing. The app exposes no UI
  Automation tree (0 elements), so clicks are the only way until T068.
- Driving notes: `capturax.log` rotates at 1 MB with one backup (`capturax.log.1`): a 20-minute
  run overflows it, so the script copies each new backup. PowerShell 5.1 prefixes a BOM when
  piping to `ssh … 'bash -s'`: put a throwaway first line. Quoted `ssh "bash -c …"` from
  PowerShell lost `pkill`'s arguments. F11 from a maximized window is the known false fullscreen
  (client 1920x1032, the taskbar on top): restore the window first (`ShowWindow` 9).
- `[live]` check after Stop: the last 40 log lines still hold `[live]` lines from before the stop,
  so the script wrongly logged "LIVE STILL RUNNING"; the `[live]` lines' times show it stopped.
- The CachyOS checkout is at af875a4 (bundle via /tmp/capturax.bundle), release built, every Rust
  test and the viewer's tests pass there.
- `target/release/capturax.toml`: `[live] bitrate` was a fixed 15 from part 1, set to `"auto"`.

## Done in this session (2026-12-13/14, T043 part 1 and its findings: T080–T083)

- **T043 part 1 (maintainer)**: the ezcap live works; the iPhone plays (sound, fullscreen,
  ambient light) on Wi-Fi and on mobile data through the hand-forwarded port 8787; viewer sounds
  heard as a friend joined and left; Stop drops the page as expected; the bubble works. Findings:
  Quality offered "Native" for a capture card; the eye was missing with time + viewers; the page
  was broken on the iPhone (controls off screen); "Live ended" did not come back by itself; the
  footer lacked the dot between time and viewers; the page did not look like the app and its
  ambient light looked like a stretched video. "Sem UPnP" with the port open by hand is expected
  until US3 (UPnP). The paired audio input was a misunderstanding: nothing changed.
- **Decisions (maintainer, recorded in spec.md sessions 2026-12-13 and 2026-12-14)**: Quality is
  the live's **output**, not the device's mode: separate **Resolution** and **FPS** selects for
  every source; the preview's device lists its size and rate first with the amber **Preview**
  tag, another device its largest mode first with no tag, then 1440/1080/720/480 and 120/60/30
  below the source; never scaled up (the recording's `narrowed` rule). "Native" stays only for
  screens (US2). "Live ended" pages come back by themselves (only pages left open). The page looks
  and behaves as the app (approved mockup canvas, slug 4ec59741-ff7c-4fa9-9413-1483167c65f1):
  left dock, slider popovers with the app's timing, the centered Settings panel (Video category:
  Theme, Video background, Video shadow, Watermark, Live look Reset), Inter, the app's glow.
  Screenshot and clips in a right dock are a future idea (docs/product.md), decided at the end.
- **T080**: crates/settings `LIVE_HEIGHTS` [1440, 1080, 720, 480], `LIVE_FPS`; `live.mode`
  removed (an old key kept as unknown). stream_panel.rs `QualitySource`, `quality_rows`,
  `live_heights`, `live_rates`, `largest_mode`. live.rs `lower_output` (replaces
  `lower_mode`) and `open_mode` (a device outside the preview opens in the smallest mode at
  least as tall and as fast). stream_rows.rs `QualityUi::{Resolution, Fps, Auto, Mbps}`;
  live_device.rs uses `preview::mode_to_open` for the preview's device, else `open_mode`.
  stream-panel.slint: Resolution and FPS selects; texts.slint `preview-tag`.
- **T083**: style.css `#stage` one fixed grid cell (the iPhone layout); bubble and footer
  `00:12:34 · <eye> 2` (info-bubbles.slint `live-viewers`, `streamer::set_info_live_viewers`);
  viewer/src/comeback.ts (asks `/api/status` every 5 s for 30 min after "Live ended", reloads
  when live); select.slint shows the FPS tag also on an item with a detail line.
- **T081**: viewer/index.html, style.css (the app's tokens and measures, `data-theme` override,
  `@font-face` Inter), controls.ts (the dock), popover.ts (the timing, fake-clock tests),
  settings.ts (the panel), prefs.ts (`capturax.look`, `capturax.ambient`,
  `capturax.ambient.intensity`), store.ts; lang files + a test that every key the page uses
  exists. crates/live: `/inter.ttf` (font/ttf, the app's Inter, 857 KB; `Cache-Control:
  no-store` like every answer, so each page load fetches it) and `font-src 'self'` in the CSP
  (contracts/http.md, research R7). An iPhone cannot set `video.volume`: there the volume button
  only mutes (FR-027 updated).
- **T082**: viewer/src/glow.ts (glow.rs's math: `easeFactor`, `due`, `blur`, `shade`, cubic
  B-spline `draw`; tests against glow.rs's values) and ambient.ts (2× canvas steps to 32 × 18,
  `requestVideoFrameCallback`, 128 × 72 canvas scaled 110 %, opacity 0.9 × intensity).
- The SC-001 script for part 2 is ready: `target/t043/sc001.ps1` (not run yet).

## Done the session before (2026-12-11, unattended US1 batch)

- T079: viewer-in.wav and viewer-out.wav moved to app/sounds/; `Sound::ViewerIn`, `ViewerOut`
  (crates/audio) embedded in app/src/sounds.rs. `live.rs`: `Run.quiet_until` (set when an
  Apply's run serves, `QUIET_AFTER_APPLY` 10 s), `Viewers(n)` in Live gives one
  `PlaySound(ViewerIn|ViewerOut)` per viewer added or removed, none in Applying or before
  `quiet_until` (the count taken silently). `sounds.rs`: pure `Queue` (`ask`, `started`,
  `dropped`, `tick`, `next_wake`): a viewer sound waits while another sound is asked or plays
  (its real start and length, from `play_on`), any other sound goes at once and empties the
  queue; a play the router drops frees the turn. Tests for both. Not heard yet (T043).
- T039: `live::look(&settings::Preview) -> Look` (background, watermark, shadow; tested), used by
  `start_server`'s `Config.look` and `restart_live`'s `Server::restart`.
- T041: `stats::LiveClock` / `LiveSample` (the `[live]` line; `out` from the bytes since the last
  line over the real time between them; tests for the format and the period's differences);
  `App::print_live_stats` beside `print_record_stats` in the main loop; the live's `Running`
  keeps `RecordPlan::new("device", …)` with `--stats` (`src` follows the source with T046);
  `lives.inputs` now `(index, TapId)` for the ratios; `live_tap_dropped` in live_device.rs.
- T034: settings-panel.slint `Category.streaming` (`broadcast` icon, before About), a
  `FieldRow` (name + field; red border while a typed value is refused; Enter or leaving the
  field saves a valid value or puts the last valid one back; `flag-index` against
  `Prefs.streaming-flag`, 0 Port, 1 Public address, cleared on hover and when the panel closes).
  Port: number field 96 px, 1024–65535 checked in Slint. Public address: 280 px, placeholder,
  checked by `app::public_address_valid` (empty, or `links::valid_public_address` **and**
  `settings::is_public_address`: the file reader wants a dot in a name, so "localhost" is
  refused rather than saved and dropped at the next start; tested). `SettingChange::StreamingPort`,
  `PublicAddress` (SettingChange lost `Copy`). `streamer::StreamingRow` and
  `App::open_streaming_settings(row)`: the notice's **Settings** opens Streaming with the Port row
  lit. pt-BR: Transmissão, Porta, Endereço público, "IP ou nome, ex.: eu.duckdns.org". Rendered
  with slint-viewer (`target/t034/`); an untracked `app/ui/previews/tmp-*.slint` is excluded in
  `.git/info/exclude` for such renders.
- T031: `app/src/panel_common.rs` (NEW: `DeviceRow`, `device_rows(devices, preview, chosen,
  mode)`, `device_choice`), record_panel.rs builds on it (re-exports both, behavior and tests
  unchanged). `app/src/stream_panel.rs` (NEW, pure): `device_rows` from `[live]` (every device
  with the **preview's stored mode**, the mode the live opens it in; chosen `live.device` or the
  preview's when empty; none for a screen source), 4 tests. Slint: `RecordDevice` and `DeviceRow`
  moved to `components/device-rows.slint` (the row takes `flagged` and calls `unflag`;
  record-panel.slint re-exports `RecordDevice`); stream-panel.slint Source: `Tabs` with
  **Devices** only, the device list, "No devices" as Record's; `Stream.devices`,
  `device-picked`, `devices-flag` (lit by "No source to stream"'s **Choose source**, as
  recording FR-035b; cleared on hover and when the panel closes). `app/src/app/stream_rows.rs`
  (NEW): `StreamRows`, `show_stream_devices` (called from `show_record_devices`, which runs on
  the same events), `pick_stream_device` (saves `live.source = device`, `live.device`; nothing
  locks). The preview file has sample devices and a No devices switch (`target/t031/`).
- T032: `components/audio-list.slint` (NEW): the Record panel's audio list moved out
  (`RecordAudioSource`, `AudioRow`, the rows, the grip, the Add buttons) as `AudioList`, every
  value a property and every change a callback; `tracks: false` hides the Track column and the
  Mix, `apps: false` hides Choose apps and **+ Add app**; the grips' pointer shape is the global
  `Grips.cursor` (was `Record.grip-cursor`; main.slint and record_audio.rs follow). The Record
  panel renders as before (`target/t032/record.png`). stream-panel.slint: Audio with `AudioList`
  (no tracks, no apps) and the **Add device** sheet ("The computer's audio inputs, in the live's
  mix." / "Entradas de áudio do computador, na mixagem da transmissão."), the footer hidden under
  the sheet, Esc and the panel's closing close the sheet. Rust: list operations moved to
  panel_common.rs (`listed`, `add_input`, `remove_listed`, `remove_source`, `move_source`;
  record_panel.rs wraps them); stream_panel.rs `AudioRows`, `audio_rows`, `add_paired`,
  `mix_index` (tests); `audio::AudioController::preview_input` (the input the preview plays with
  its device). **Reading taken (data-model.md, contracts/settings-file.md updated)**: "the first
  time" (US1 #1) needs a mark because the file always writes `sources`: `[live] paired_added`
  (default false) is set when the preview's input joins the list, or by any user edit of the
  list (remove, add); without a preview device or paired input nothing happens and it waits.
  stream_rows.rs: `AudioUi`, `bind_audio`, `show_stream_audio` (called from `show_audio` and
  `show_record_audio`), `stream_audio_ui` (saved at once; a volume reaches the running live by
  id through `lives.mixed`, the inputs the pipeline was built with), `close_stream_sheet`.
- T033: `QualityRow` and `MbpsField` moved to `components/quality-rows.slint` (shared). Pure in
  stream_panel.rs: `live_modes(running, modes)` (width, height and rate all at most the running
  mode's, the running one left out as Native, deduped by size and rate within 0.5, largest
  first; 1280×1024 under 1080p counts), `quality_rows` (`chosen` 0 Native or the lower mode;
  a saved mode not in the list reads Native; the bitrate automatic for the output's height and
  rate, or `live.bitrate`; `per_viewer` from `mbps_per_viewer`), `picked_mode`, `typed_mbps`
  (1–50); tests. stream-panel.slint Quality: **Source** (name or "No source to stream", the
  **Preview** tag), **Resolution and FPS** (a `Select`: Native with the running size, a
  **Lower** header, the lower modes with their tags; hidden without a device), **Bitrate** (the
  Mbps field, **Automatic**, "≈ X Mbps/viewer"). `Texts.lower`. stream_rows.rs
  `show_stream_quality` (the live's device from `live_device()`, now `pub(super)`: the hub
  session's mode, else the preview's stored mode; called from `show_stream_devices` and on a
  category change), `stream_quality_ui` (`QualityUi`: the menu index minus the header,
  Automatic off starts from the automatic value rounded up). `StreamUi` lost `Copy`. pt-BR:
  Resolução e FPS, Menores, "≈ {} Mbps/espectador". Rendered (`target/t032/quality.png`).
- T035: `platform::Clipboard::set_text` (same thread, no wait, failure logged). Pure in
  stream_panel.rs: `LinkRow` / `link_row(found, live.link, checking)` (paths offered, chosen
  index (an unoffered IPv6 reads IPv4), url, `LinkTag` code, card, copy; **while the lookup runs
  and the address is still unknown no tag and no card show yet**, so the red state does not flash
  before the answer), `picked_link`; tests. `app/src/app/access.rs` (NEW): `Access` (`Found`,
  `looking`, `next`, the row, the text clipboard); `gather_access(lookup)` (Public address,
  UPnP switch, port, `port_held_elsewhere` = `!port_free` unless the live's server holds it,
  `local_ipv4`; IPv6 and router None until US3), the STUN lookup on a `stun` thread
  (`UserEvent::Stun`) only with `lookup` and no Public address; gathered when Access shows
  (`Stream.view-changed` from main.slint on open/close, and the category change), at Go live
  (`start_server` after the bind, `access_live_started`, then every 30 s without the lookup
  in the main loop), after the live (`access_live_ended`, the port checked again), and when the
  port or Public address changes. Slint: Access's **Link** row (`Segmented` IPv4 · Local
  network, the field with "IPv4 unknown", `TipTag` (Tag with a 500 ms tooltip; Tag gained kind
  `good` in `Theme.c.ok`), **Copy** (`copy` icon, Tabler, added to research's list), the card
  (alert icon, the text, **Settings** as the notice's action button; none for CGNAT)), the
  footer's **Copy link** (`link` icon) during a live; IconButton `tip-on-click` shows the
  tooltip again after a click ("Link copied" for 1.5 s). pt-BR texts. Rendered
  (`target/t035/a1.png`, `a2.png`).
- T040: `live::bubble_text(LiveDisplay, Status)` (`00:12:34`, `2`, `00:12:34 · 2`; LIVE only
  sends the time as the label), `bubble_display` / `bubble_index` (menu rows Time 0, Viewers 1,
  Time and viewers 2, LIVE only 3); test. info-bubbles.slint: `live` and `live-display`, the
  `live-bubble` (red LIVE tag, an eye before the number with Viewers, the text only widening as
  the recording's), kind 5 joined to every unrolled sum (has, width, drag, engaged, cursor);
  main.slint `info-live`, `live-display`, arrays of six. `show_live` sets the text from the
  machine's status (empty when not live, so it slides out); `SettingChange::LiveDisplay` saves
  `overlay.live`. pt-BR: Espectadores, Tempo e espectadores, Só AO VIVO, "Ao vivo: {}". The
  preview file shows it (`target/t040/`).
- T037: `viewer/src/edge.ts` (pure `steer(edge, sample)`: 0.3 s target, 1.08 above 0.45 s, the
  rate kept between them, a jump to `end - 0.3` above 1 s or outside the buffer (the last range's
  edge), `removeBefore` past 10 s behind; the rate counts as ineffective after 5 ticks at 1.08
  that advanced under 1.04x (stalls under 0.5x ignored), then the jump comes from 0.55 s ahead
  and the rate stays 1; 9 tests in `test/edge.test.js`). `viewer/src/player.ts`:
  `ManagedMediaSource` else `MediaSource`; one fetch of `/live.mp4?k=`, `X-Codecs` →
  `isTypeSupported`, else native HLS (`canPlayType`), else `unsupported`; a new MediaSource per
  read, appends queued, `remove` from the edge control, 3 s without a byte or an ended read →
  `stalled` and a new read after 1 s; `403 {"full":true}` → `full`, another 403 → a new key;
  `503` waits for `live`; `?hls` forces HLS. `main.ts`: `POST /api/key` (empty body; `401` shows
  the password screen for US3; `429`/others wait `Retry-After`), then `/api/events`: `live` and
  `minimized` start the player once per run, `restarting` stops it over the last frame,
  `password`/`ended` stop it and close the stream. dist rebuilt, 25 Node tests. **Checked in
  headless Edge over CDP** against the real server fed `stream-x264.mp4` (a throwaway example,
  not committed): MSE plays within 0.5 s, the playhead ~0.25 s behind the buffered end; a viewer
  joining at 5 s starts at the last key chunk ~0.45 s behind; the end of the feed shows the
  spinner, `ended` shows "Live ended"; `?hls` plays natively (~3 s behind, as expected).
- T038: `viewer/src/look.ts` (pure `readLook(status)`: each value not understood is the app's
  default; `fitBox` fits the picture in the stage; tests in `test/look.test.js`),
  `ambient.ts` (32×18 canvas drawn 10×/s while on, `localStorage` `capturax.ambient`, off at
  first as in the app), `controls.ts` (mute with the crossed speaker, volume range (unmutes),
  ambient bulb, fullscreen button and double click (iPhone: `webkitEnterFullscreen`), controls
  and pointer hidden after 2.5 s still; labels from the JSON texts). `main.ts`: the look from
  `/api/status` at start and at each `live` (body `data-background`, `data-watermark`,
  `data-shadow`), the video's box set to its fitted picture (CSSOM, allowed by the CSP) so the
  shadow hugs it. index.html: the ambient canvas, the watermark div (`/x.svg` as a CSS mask in
  the text tone at 6 %, 12 % over the ambient light, as tall as the stage, cut by the right
  edge), the controls with Tabler icons inline. style.css: explicit z-order (ambient 0,
  watermark 1, video 2, the rest 3: without it headless Edge painted the blurred canvas over the
  video). Rendered in headless Edge against the real server (`target/t038/`: dark, dark with
  ambient, light with controls), no CSP report in the log. **Found**: the server's 30 requests
  a second per address (contracts/http.md) is now close to a page load (8 modules + page, style,
  texts, SVGs, API ≈ 17): `every_static_route_has_its_type_on_both_families` (2 requests a path)
  hit 429, so it pauses every 7 paths (folded in here). A reload within the same second could
  get a 429 on a module: worth a look in T043 (F5 twice quickly).
- T042: `CAPTURAX_LIVE_DEBUG=1` sets `Config.debug_time` in `start_server` (README's developer
  options gained a paragraph on it and `?hls`). `viewer/src/debug.ts`: only with `?debug`, 1.5 s
  after the load (its 5 requests stay out of the load's second, see T038's rate finding), 5
  round trips to `/api/time` (100 ms apart), `bestOffset` (the shortest trip, the PC's time at
  its middle) and `clockText` (`HH:MM:SS.mmm`), tested; any failure (404 without the variable)
  leaves the overlay hidden. The overlay (`<pre id="debug">`, 28 px monospace on the info
  bubble tone, top left): the PC's time each frame, ahead and rate, `getVideoPlaybackQuality`
  frames and dropped; labels not translated (a measuring aid). Checked in headless Edge against
  the real server with `debug_time` on: the PC's time matches the page's own on the same PC.
  30 Node tests.

## Done in the session before (2026-12-11, US1: T030)

- **Decision (maintainer, 2026-12-11; spec Clarifications and FR-008, task text)**: while the live
  holds the preview's device the toolbar's Mode and Color range lock with "In use by the live"
  (pt-BR "Em uso pela transmissão"); with the recording on it too, the recording's tooltip.
  `Preview::set_streamed`, `Preview::lock() -> Option<Lock>`; toolbar `locked-by-live`, main
  `choices-locked-by-live`.
- `app/src/sources.rs`: `Consumer::Live` (does not present, as the recording), `Hub::opened_in`
  (a joining consumer asks for the session's own mode and range); tests for three consumers and
  two taps, the live alone, the reopen restoring both taps.
- `app/src/live.rs`: `Lower`, `lower_mode(running, modes, live.mode)` (a listed mode with width,
  height and rate all at most the running one; anything else Native, logged), `plan(source,
  lower, …)` (`input_size` = the source's size when the size differs; a lower rate alone only
  lowers `fps`, the feeder drops frames; automatic bitrate for the output), `live_inputs` /
  `live_tracks` (the `Input` sources of `live.sources`; System and apps wait for T049).
- `app/src/app/live_device.rs` (NEW, twin of device_source.rs): `prepare_live_device` (the
  preview's device or `live.device`; joins an open session as it runs, else opens in the
  preview's stored mode and range), Go live waits for `Playing` + range at most 5 s
  ("Starting…"; the Live key cancels; no play → `GoLive { source: false }` → "No source to
  stream"), the depth-2 tap, the range followed, missing/back logged (the hub reopens with the
  tap, the feeder repeats the last frame), released at the end.
- `app/src/app/streamer.rs`: `live_source` (Device; Screen → None until T046),
  `attach_live_sources` (device tap, then one `sound.record_input` per input: the input hub
  routes by endpoint, no consumer needed; dropped and taken again on a restart),
  `release_live_sources`; the plan logged ("live: plan WxH@F from WxH, N kb/s, …"). **Fixed**: a
  start refused before the bind gave no `Release`; `live_event` now releases the sources whenever
  the machine is back to idle without a pipeline (not while the device wait runs).
- `app/src/inputs.rs`: doc and a test (a recording's and a live's tap on the preview's input,
  then one stream of their own).
- Checked on Windows with the ezcap and the PS5 (maintainer clicking, agent reading `/live.mp4`
  with a key from `POST /api/key`, `gst-discoverer`, `level`, frame counts): Go live joins the
  preview's session, 1920×1080@60 H.264 + AAC 48 kHz stereo, ~6.5 Mbps; the card's audio through
  the preview's input (−31 dB with sound, −84 dB noise floor without); Mode tooltip "Em uso pela
  transmissão"; USB unplugged ~35 s: the live went on (the last frame), the audio tap moved to a
  capture of its own, the device came back as session 2 with the tap and the preview joined it;
  Stop released and unlocked; preview hidden → Go live opened the device for the live (played in
  25 ms) with its own audio capture, shown again → the preview joined; `live.mode =
  "1280x720@60"` → 1280×720 from 1920×1080, 4 Mbps automatic, 654 frames in 10.9 s; `1280x720@30`
  (not an ezcap mode on Windows) → Native, logged.
- fmt, clippy (`-D warnings`) and `cargo test --workspace` pass on Windows (app tests in
  `target/alt-test`). Not run on CachyOS (no Linux code).

## Done the session before (2026-12-11, US1: T027, T028, T029, T036)

- T027: `crates/platform/src/net.rs` `local_ipv4()`, `global_ipv6()` and the pure parts
  (`default_route_interface` for `/proc/net/route`, lowest metric among the default routes up;
  `parse_if_inet6`; `windows_ipv6_entry`; `pick_ipv4` skips loopback, `169.254/16`, unspecified;
  `pick_ipv6` stable first, never Teredo `2001::/32` or 6to4 `2002::/16`), tested with P5's dumps.
  Windows (`windows/net.rs`): `GetBestRoute2` to `0.0.0.0` → interface index → that adapter's IPv4
  from `GetAdaptersAddresses`; IPv6 from adapters up and not tunnels. `windows-sys` gains
  `Win32_NetworkManagement_Ndis`. Linux (`linux/net.rs`): `/proc/net/route` + `getifaddrs`,
  `/proc/net/if_inet6`. Real calls: Windows 192.168.0.10, CachyOS 192.168.0.30, no global IPv6 on
  either (contracts/platform.md updated).
- T028: `crates/live/src/stun.rs` (`SERVERS`, `WAIT` 1 s, `request`, `mapped_address`,
  `public_ipv4`; private `ask` ignores stray datagrams and other transactions). Tested with RFC
  5769's sample answers (IPv4 and IPv6), built answers and a fake server on loopback. An ignored
  test `the_public_servers_answer` asks both real servers (run once: both answered in ~10 ms).
- T029: `crates/live/src/links.rs` (`Found`, `RouterFound`, `Mapping`, `Path`, `Tag`, `Card`,
  `CardAction`, `Link::url`, `links`, `is_cgnat`, `valid_public_address`), every row tested.
  Readings taken (data-model.md "Link" and contracts/live.md updated): router rows fall back to
  STUN's address when the router gives none or `0.0.0.0`; UPnP off ignores a router found
  earlier; Local always listed, Copy off without an address; `valid_public_address("")` false (the
  settings treat empty as no address); host names: labels 1–63 of letters, digits, inner hyphens,
  ≤ 253, last label not all digits, no trailing dot.
- T036: `viewer/src/lang.ts` (`pickLanguage`: the first Portuguese or English of the list, else
  en; `loadTexts`, `text`), `viewer/src/screens.ts` (pure `step`/`screen`/`view`: inputs `state`,
  `playing`, `stalled`, `full`, `unlocked`, `unsupported`; `ended` and `unsupported` final;
  `restarting` and `connecting` keep the last frame under a spinner), `viewer/src/main.ts`
  (language, texts into `data-text`/`data-label`, `feed(input)` draws; T037 feeds it),
  index.html (video, spinner, message, the password form with both logos and Tabler's lock),
  style.css (the app's tones, light and dark, the message and spinner on the info bubble tone
  over the last frame; no inline style, the CSP forbids it), texts in both JSON files, 16 Node
  tests. Each screen rendered with headless Edge in both themes and looked at by the agent.
- fmt, clippy (`-D warnings`) and the workspace tests pass on Windows (the app's tests in
  `target/alt-test`: the app was open and held `capturax.exe`); clippy, the platform and live
  tests and the boundary test pass on CachyOS (files copied over the pulled bundle, tree restored).

## Done the session before (2026-12-11, Phase 2: T026)

- T026: `app/src/app/streamer.rs` (`Lives`, `StreamUi`), the twin of recorder.rs. `StartServer`
  binds with `platform::net::listen` on `[streaming].port` and starts `Server` with `[live]`'s
  password and limit (`Look::default()` until T039, `debug_time` false until T042), answering
  `Bound`; `BuildPipeline` builds a second `Recorder` from `live::plan` (NEW, pure, tested: the
  source's size and rate, `MixOnly`, 128 kb/s, `live: true`, `live.bitrate` or
  `live_auto_kbps`) on `server.input()`; `Encoders::live()` (the table's H.264, x264 while
  probing) and `Encoders::mark_failed` shared with the recording. `ServerEvent` → `Serving` /
  `Viewers` (by server serial), `RecordEvent::Failed(EncoderFailed)` → `EncoderFailed` (encoder
  marked failed), other failures → `SourceError(msg)`. `StopServer` runs `Server::stop` on a
  `live-stop` thread (up to 1 s, not on the UI thread) and `UserEvent::LiveStopped` comes back;
  `Ended` is handed in once Ending and no server is left stopping. `OpenRouter` /
  `RemoveOpenings` do nothing until T055; `Restart` restarts the server and rebuilds the pipeline
  (T063 completes it, Apply has no UI yet).
- **The source-attach hook** (`live_source`, `attach_live_sources`, `release_live_sources`) is
  empty until T030 (devices), T032 (audio) and T046 (screens, windows), as the recording's T020.
- `live::Live::start_by()` (the main loop wakes for the 5 s limit), `live_wake` / `tick_live` in
  `about_to_wait`, a `Tick` every second from `tick()`. Quit: tray **Quit** and window close send
  `Quit` to both machines; the app exits when `recordings.quit && lives.quit`. `drop_lives` at
  exit.
- **Fixed in T024's machine** (folded into its commit): `Bound(Ok)` now gives `[BuildPipeline,
  OpenSources, OpenRouter]`, the recording's order; with the sources first the hook ran before the
  `Recorder` existed and every start failed at 5 s.
- Notices (app/src/notices.rs): `EventNotice::LiveRefused { refusal, port }` (kind
  `live-failed`) and `LiveEnded(reason)` (`live-ended`, "Live ended · <reason>"), actions
  `LiveSettings` (opens the settings panel; T034 adds Streaming and the lit Port row),
  `LiveSource` (Stream panel on Source, saved), `RetryLive` (Go live again). notice.slint: the
  `broadcast` icon for live kinds; main.slint: live notices above the Stream panel while it is
  open. Texts and pt-BR: "Porta {} indisponível.", "Nenhuma fonte para transmitir", "Transmissão
  não iniciada: {}", "Transmissão encerrada", "Erro na fonte", "Falha no codificador", "O PC
  entrou em suspensão" (Window closed, Sharing stopped and the encoder text reuse the
  recording's).
- The live's own sounds (FR-035 changed, maintainer 2026-12-11): `Sound::LiveStart`, `LiveStop`
  in crates/audio, app/sounds/live-on.wav and live-off.wav (the maintainer's), embedded in
  app/src/sounds.rs; the machine plays them at `Serving` and at the end.
- `app/src/sounds.rs` logs each play ("sound: X asked on <output>", "playing at N Hz").
- The `allow(dead_code)` on `mod live` is gone; only the variants a later task builds carry it
  (T046, T065, T068, T069, T070).
- Checked by the maintainer on Windows with a temporary black 720p30 source (reverted, not
  committed): no source notice and **Choose source**; Go live served the first key chunk in
  ~0.2 s, panel closed, LIVE footer; a `curl` viewer counted 1 then 0 (61 KB, `ftyp` + `moov`
  first); Stop; port 8787 held → "Port 8787 unavailable." with **Settings**; tray **Quit** while
  live quit in ~0.1 s; the start and stop sounds play (the recording's then; a first "no sound"
  was the output set to VAIO3 without Voicemeeter).
- fmt, clippy and `cargo test --workspace` pass on Windows. Not run on CachyOS (no Linux code).

## Done the session before (2026-12-11, Phase 2: T025)

- T025: `app/ui/components/stream-panel.slint` (`StreamPanel` on the panel shell, the global
  `Stream`: `category`, `live`, `starting`, `elapsed`, `viewers`, `go-live()`, `stop()`,
  `category-changed`), the four empty category areas, the footer (Go live / Starting…; live: the
  LIVE tag, the time, `eye` + viewers, Stop). `Tag` gains `kind: "live"` (bad fill, white text;
  T040's bubble can reuse it). In `main.slint` `stream-open`, the Live button after Record (plain
  `IconButton`: the popover is FR-002's own task), one panel at a time among the three, the focus
  back to the button. `app.rs`: `bind_stream` (`live.category` read and saved through
  `SettingChange::LiveCategory`), Esc closes it. Icons `broadcast.svg`, `world.svg` (Tabler 3,
  from unpkg). pt-BR: Ao vivo, Transmissão, Acesso, Entrar ao vivo, AO VIVO, Espectadores: {}.
  `go-live` and `stop` are not bound yet (T026 binds them; the live key in the tooltips comes
  with the Live hotkey). Preview `app/ui/previews/stream-panel-preview.slint`
  (`slint-viewer --screenshot` renders without a window; its shot does not draw the `Raised`
  surface, the Record preview's neither).
- fmt, clippy and `cargo test --workspace` pass on Windows. The maintainer checked the app and the
  preview and approved them, translations included.

## Done the session before (2026-12-11, Phase 2: T024)

- T024: `app/src/live.rs` (pure, 20 tests), `mod live` in `app/src/main.rs` with
  `#[cfg_attr(not(test), allow(dead_code))]` until T026 wires it (remove the attribute then).
  `Live::handle(Event, now) -> Vec<Command>` as `recording.rs`. Readings taken there, for T026
  and T063 to follow:
  - Events: `GoLive { from: GoFrom, source: bool }` (`GoFrom`: `Panel`, `Popover`, `Hotkey`;
    named so to not shadow `std::convert::From`), `Bound(Result<(), BindError>)`, `Serving`,
    `Viewers(n)`, `Stop(StopFrom)` (`Button`, `Popover`, `Tray`), `Apply`, `WindowClosed`,
    `SharingStopped`, `SourceError(msg)`, `EncoderFailed`, `Sleep`, `Ended`, `Tick`, `Quit`.
  - **The Live key is always `GoLive { from: Hotkey }`**: idle → starts, starting → cancels,
    live/applying → stops (FR-032). `StopFrom` has no hotkey. The tray's `Stop(Tray)` while idle
    → `OpenPanel` (FR-037), as the recording.
  - Go live: `[StartServer, ShowStatus]` (the streamer binds with `platform::net::listen`,
    starts the server and answers `Bound`); `Bound(Ok)` → `[BuildPipeline, OpenSources,
    OpenRouter]` (fixed in T026); `Bound(Err)` → `Refuse(PortInUse | PortRefused)`, no sound, nothing to stop.
    `Serving` → `Live` with `[PlaySound(RecordStart), ClosePanel, ShowStatus]`.
  - A start that does not become a live goes **straight to Idle** (as the diagram) with
    `[StopServer, RemoveOpenings, Release]` when bound, then its `Refuse`: 5 s from Go live
    (`START_LIMIT`, on `Tick`) or `EncoderFailed` → `EncoderFailed` (**Try again**);
    `WindowClosed` → `NoSource` (**Choose source**); `SourceError(msg)` → `Other(msg)`. The key,
    any `Stop`, `SharingStopped` and `Sleep` cancel without a notice. Go live from the panel or
    popover while starting is ignored. `Refusal::action()` gives the button (`Settings`,
    `ChooseSource`, `TryAgain`, none).
  - The end from `Live` or `Applying`: `PlaySound(RecordStop)`, `ShowEnded(reason)` only when it
    ended by itself, `StopServer`, `RemoveOpenings`, `Release`, `ShowStatus` → `Ending`; the
    streamer answers `Ended` → `Idle`. Events other than `Ended`, `Tick` and `Quit` are ignored
    while ending.
  - `Apply` is minimal (`Live` → `Applying` with `[Restart, ShowStatus]`; `Serving` →
    `Live`, no sound, the panel stays; time and viewers kept) so `Applying` is reachable and
    tested; T063 adds `applied`, `pending` and the rest of its commands.
  - `Quit` (`QUIT_LIMIT` 3 s): idle or not yet bound → `Quit` at once; starting bound, live or
    applying → the end commands, `Quit` at `Ended` or on the `Tick` past the limit.
  - `status(now)` → `Status { elapsed, viewers }` while `Live`/`Applying`; the footer reuses
    `recording::elapsed_text`.
- fmt, clippy (`-D warnings`) and `cargo test --workspace` pass on Windows. Not run on CachyOS
  (no Linux code).

## Done the session before (2026-12-11, Phase 2: T023)

- T023: `crates/live/tests/server.rs`, 14 tests, a real server on `127.0.0.1` and `::1` (std
  loopback binds: no firewall prompt) fed `tests/data/stream-x264.mp4` at real speed by a
  `Feeder` thread (the init segment, then each chunk at its duration, the chunks over and over).
  Every answer read is checked for the five headers and no `Server` or CORS header.
  Covered: every static route (GET and HEAD, keep-alive) on both families; `404` (also
  `/../capturax.toml`, `/%2e%2e/`, `//etc/passwd`, `/hls/007.m4s`), `405` with each `Allow`,
  `400`, `413`, `431` (65 lines and a 9 KiB line), each closing; `408` after 5 s; `429` after
  the burst of 30 pipelined requests and on the 13th connection; `503` on the 65th connection
  (64 held from 127.0.0.2–.7); `403` with an empty body on every media and event route without,
  with a wrong or with a revoked key; password right, `401`, `429` `Retry-After: 1`; limit 1
  (`403 {"full":true}` on `/live.mp4` and the playlist, then the freed place); a stream joined
  mid-window starts with the init segment and a key chunk, then the recorded chunks in order;
  a stalled reader skips (first skip ~2.9 s Windows, ~3.1 s CachyOS) while the other gets every
  byte fed in the same time, in order; restart (`restarting`, stream ended, `503`, `live`, the
  new init); stop (two event streams get `ended`, ≤ 1.05 s, refused after); `Viewers` exactly
  1, 2, 1, 0.
- `socket2` (already a workspace dependency) is a dev-dependency of `crates/live`: bind before
  connect for the extra loopback addresses, and the skip test's listener with a 16 KiB
  `SO_SNDBUF` (inherited by accepted connections). Without it the test failed on CachyOS: Linux
  grows a stalled loopback connection's send buffer (64 KiB segments) to about 1 MB, half a
  minute of this stream before the server's queue fills. A loopback artifact, nothing changed
  in the server. The boundary test checks `[dev-dependencies]` too; socket2 is not an OS crate
  there.
- fmt, clippy and `cargo test --workspace` pass on Windows; clippy and the server tests (5 runs)
  pass on CachyOS (pulled to 6b8f183 from a new bundle, files copied over, tree restored).

## Done the session before (2026-12-11, Phase 2: T022)

- **Contract additions (agent, docs first; contracts/live.md, the task text)**:
  - `Server::input()` is taken **per pipeline, after `restart`**: each callback carries the run's
    generation and one taken before the last `restart` drops its bytes (the old pipeline, sent
    EOS and dropped without waiting, never mixes its last bytes into the new run's chunker). It
    holds a `Weak`, so it never keeps the server alive. `pub type Input` is its type. T026 and
    T063 must call `server.input()` for each new pipeline's `Output::Stream`.
  - `ServerStats { chunks, bytes_out, viewers, skips }`: totals since start (bytes are every
    head and body written); the app's `[live]` line takes the differences over 5 s.
  - T020's open point settled: **at most 1024 viewer keys**; a mint past it drops the key unused
    the longest among those idle (no place held, not counted). A watching viewer is never
    dropped. `Viewers::has_password()` added for `/api/status`.
  - Before a run's first key chunk (Go live, and after `restart` until the new run's) the media
    routes answer `503` and the status says `restarting` (the events start as `restarting`).
    `X-Codecs` is the chunker's string as is (`avc1.64001f,mp4a.40.2`, no space).
- T022 in `crates/live/src/server.rs`:
  - `Runs` (generation, chunker, current `Run` with init, codecs, `KeyWindow`, `serving`; `Hls`
    kept across runs; the stream viewers' `Feed`s; `minimized`). `Init` starts a run (`Hls::new`
    or `reset`); a second `Init` without a restart is logged and starts a new run too (streams
    closed). The first key chunk sets `serving`, sends `live` (or `minimized`) and then
    `ServerEvent::Serving` (outside the lock).
  - Stream viewers: a `Queue` per viewer, 2 s of chunks (and at most 64 chunks, for zero-length
    audio chunks); a full queue is emptied and skips to the next key chunk (`skips`). A new
    viewer gets the init, the key window (only when it starts on a key chunk, else it waits for
    the next one), then its queue. While its queue is empty the thread checks every 100 ms
    whether the client closed (a 1 ms read), so a viewer that leaves between chunks is
    uncounted at once. Writes keep the 10 s timeout.
  - Routes: `/api/status` (`application/json`), `POST /api/key` (non-UTF-8 body `400`; `401`;
    `429` with `Retry-After` = the wait rounded up, at least 1), `/api/events` (`403` without a
    valid key), `/live.mp4` (key `403` → not serving `503` → limit `403 {"full":true}`), HLS
    (same order; playlist, `init.mp4` and segments; `Range` on init and segments: `206`, `416`
    with `Content-Range: bytes */n` past the end, several ranges or an unreadable one served
    whole; `Accept-Ranges: bytes`; a segment not kept `404`; a served segment counts the
    viewer), `/api/time` (`{"t":ms}`). JSON answers, the playlist and HLS files keep the
    connection alive; streams and errors close it.
  - Viewer count: sent when it changes (after a first chunk written, a stream closed, a
    restart) and from the acceptor's 250 ms tick (`Viewers::tick`: HLS idle, restart holds);
    never after stop.
  - `restart`: viewers' holds, the password (revokes when changed), the look, `restarting` then
    `password` when changed, the generation bumped, the chunker new, the run gone, every feed
    closed. `set_minimized` sends the state only while serving. `stop()`: `ended`, feeds closed,
    the acceptor joined, 300 ms for the connections to end by themselves (the event streams
    write `ended`), then `shutdown(Both)` on the rest, at most 1 s in all.
  - Tests (unit, plus loopback with `tests/data/stream-x264.mp4`): queue skips, ranges, the
    status text, media `503` before the first key chunk then init + key window + live chunks,
    `Viewers` 1 then 0, keys required (`403`, empty body) on every media and event route,
    password `401` / throttled `429` / `400`, HLS files with `206`/`416`/`404`, the viewer limit
    and lifting it, restart (`restarting`, stream closed, old input dropped, count held, new run
    `Serving`, `live`), a new password (`password`, stream closed, old key `403`), minimized,
    stop (`ended`, a stalled reader, < 1 s, refused after), `/api/time` only with `debug_time`.
    T023 adds the full integration suite (IPv6 too, the skip without slowing another reader,
    `503` past 64).
- fmt, clippy and `cargo test --workspace` pass on Windows; clippy and the live tests pass on
  CachyOS (its clone pulled to 1647baa from a new bundle, files copied over, tree restored).

## Done the session before (2026-12-11, Phase 2: T018)

- **Design change (agent, docs first)**: socket2 has no `SO_EXCLUSIVEADDRUSE`, and constitution
  IV and the boundary test keep OS calls and platform `cfg` out of `crates/live`. The bind moved
  to `crates/platform/src/net.rs`: `listen(port) -> io::Result<TcpListener>` (`[::]` dual-stack,
  `0.0.0.0` fallback when an IPv6 socket cannot be made, `SO_EXCLUSIVEADDRUSE` through
  windows-sys on Windows, a no-op on Linux, backlog 128) and `port_free(port)`. The live crate
  has `BindError::from(io::Error)` and `Server::start(listener, config, on_event) -> Server`
  (infallible); `Config.port` is gone; socket2 left `crates/live`. Research R6,
  contracts/live.md, contracts/platform.md and T018, T026, T035 updated.
  Tests in platform: dual-stack reach (127.0.0.1 and ::1), a second bind, an IPv4-only holder
  (`127.0.0.1`, `0.0.0.0`) and an IPv6-only holder all give `AddrInUse`.
- T018: `crates/live/src/server.rs`: `Look` (own `Background`, `Shadow`; the app maps the
  settings' enums), `Config`, `ServerEvent`, `BindError`, `Server::{start, stop}` (also on drop).
  Choices for T022/T023 to follow:
  - Acceptor polls a nonblocking listener every 10 ms (no self-connect to wake it). A refused
    connection (`503` total, `429` per address, `Retry-After: 2`) is answered by the acceptor
    without a thread and kept up to 1 s (at most 64) so the client reads the answer before the
    close (closing with the request unread resets it).
  - Address records: keyed by the canonical IP (IPv4-mapped IPv6 → IPv4), forgotten 10 min after
    the last connection or request when nothing is open; **at most 4096 records** (a new address
    past it gets `503`): not in the contract, keeps the table bounded against an IPv6 prefix.
  - Reads in 100 ms slices (each checks the stop flag), one 5 s deadline for the head and the
    body; a quiet keep-alive connection closes silently, a first request gets `408`. Writes have a
    10 s timeout. 64 header lines at most (`431` past it); `Transfer-Encoding` is `400`;
    duplicate different `Content-Length` is `400`.
  - Every error closes the connection (`404` and `405` included); static answers keep it alive
    unless the client asked to close or spoke HTTP/1.0. The rate token is taken per request.
  - The API and media routes are in the route table (`405` and `Allow` work) but answer `404`
    until T022 (`Route::Status` … `Route::Time`; `/api/time` exists only with `debug_time`;
    `/hls/<n>.m4s` only with canonical decimal `n`). `on_event` is stored, unused until T022.
  - `stop()`: stop flag, acceptor joined (the listener closes), `shutdown(Both)` on every
    connection, waits for the threads at most 1 s.
  - Tests: route table, target split, token bucket, limits, address forgetting and cap, header
    set and CSP, head parsing (`400`/`413`/`431`), bind errors, and on loopback: static GET and
    HEAD with keep-alive, errors close, the 13th connection gets `429`, `stop()` < 1 s with open
    connections. On Windows a connect to a closed port takes ~2 s (the OS retries on loopback),
    so that test takes 2 s.
- The first run of the platform tests raised the Windows firewall prompt (`listen` binds every
  interface); it was answered Allow: rules for `capturax_platform-bea850e794675892.exe`. The live
  crate's tests bind loopback only (no prompt). A new test exe hash can prompt again.
- fmt, clippy and `cargo test --workspace` pass on Windows; clippy, the live and platform tests
  and the boundary test pass on CachyOS (files copied over the bundle, then the tree restored).

## Done the session before (2026-12-10/11, the maintainer's probes T005, T007, T010)

All recorded in [measurements/probes.md](measurements/probes.md) (P1b, P3, P6).

- T005 (P1b): the spike fed `isofmp4mux` with an AAC track (changes in the spike's worktree,
  uncommitted). Muxed A+V plays in one SourceBuffer in Chrome, Edge, Firefox (installed with
  winget for it) and on an iPhone 14 Pro Max (a friend's, another network, through the forwarded
  port 8787): no frame dropped, sound heard. Delay A ~0.5 s on the PC, **~0.8 s on the iPhone**
  (sound on or off: the page's 1.08 rate does not converge on iOS with audio); B ~3.5 s (Chrome,
  Edge 158 now play HLS natively), ~4.1 s on the iPhone. **Maintainer**: low delay wanted but not
  strict; the iOS catch-up is an improvement in T037 (research R7), not a blocker.
- T007 (P3): dual-stack reach confirmed on both systems. CachyOS's **ufw** blocks incoming by
  default (R19 notes it). **Windows**: a plain dual-stack bind succeeds beside another program on
  `0.0.0.0`/`127.0.0.1`/IPv6-only (the port is split); with `SO_EXCLUSIVEADDRUSE` it fails with
  `AddrInUse`. Decision (agent): set it on Windows; R6, contracts/live.md and T018 updated.
  The prompt was answered Allow (the maintainer did not look at the boxes): rules on Private and
  Public for the scratchpad exe `p3-listen.exe`, still present.
- T010 (P6): no 1440p monitor, so a 1080p monitor and the 1264×752 clock window, each with a
  native tap (NVENC) and a 1280×720 tap with borders (x264): 3600/3600 frames in both, borders
  as expected, the ezcap preview's `[loop]` unchanged. R12 holds.

## Done the session before (2026-12-10, Phase 2: T015)

- T015: `crates/record/tests/pipeline.rs` gains `stream_plan` (`Output::Stream` into a list,
  `MixOnly`, 128 kb/s, `live`) and two tests:
  - `a_live_stream_of_a_4_3_input_at_1080p`: 960×720 (not 1280×720: a 16:9 input fills the
    frame, no borders; task text updated) into 1920×1080, x264, two sources, 4 s: `ftyp`,
    `moov` (one `vide`, one `soun` handler), then only `styp`/`moof`/`mdat`/`prft`; 37–43
    chunks, median gap between `moof` arrivals 100 ms (CachyOS 102), longest ≤ 400 ms (measured
    110–112); `stats().size` = bytes received; read back by `qtdemux`: H.264 + one AAC track
    without title, 120 frames at 1920×1080, the first a key frame, key frames ≤ 1 s apart; black
    side borders 240 px wide; `Finished` ≤ 1 s after `stop()` (5–6 ms).
  - `a_flash_and_a_beep_stay_together_in_a_live_stream`: the flash-and-beep source through the
    stream, within ±2 ms (measured +0.00 / +0.04 ms). `record_flash_and_beep` now takes a plan.
  - Ignored `write_the_live_test_stream` writes `crates/live/tests/data/stream-x264.mp4`
    (640×360 at 30 fps, one source, 400 kb/s, 10 s, 339 KB; replaces the gst-launch one); the
    chunker and HLS tests pass on it unchanged.
- Found: `isofmp4mux` closes a chunk only when it holds at least `chunk-duration`. The test
  helper `record()` paced frames at `frame × 33 333 333 ns` (truncated), so three 30 fps frames
  were 1 ns short of 100 ms and every chunk took a fourth frame (133 ms, 78 chunks in 10 s); the
  helper now computes exact times. A real source whose frame times run a hair short would do the
  same (one frame more per chunk); nothing changed in the pipeline. Worth watching in T043's
  delay measurement; a `chunk-duration` slightly under 100 ms would absorb it if it shows.
- fmt, clippy and `cargo test --workspace` pass on Windows; clippy and the record and live tests
  pass on CachyOS (files copied over the bundle, then the tree restored).

## Done the session before (2026-12-10, Phase 2: T014)

- T014: `crates/record/src/pipeline.rs` `Plan` gains `output: Output` (`File(PathBuf)` |
  `Stream { on_bytes: OnBytes }`; `Output::file()`), `tracks: Tracks` (`Separate` | `MixOnly`),
  `audio_kbps` (`RECORDING_AUDIO_KBPS` 160, `LIVE_AUDIO_KBPS` 128), `input_size` and `live`
  (contracts/live.md updated with the alias, `file()` and the constants).
  - `Stream`: `isofmp4mux fragment-duration=1 s chunk-duration=100 ms ! appsink sync=false`
    with a `new_sample` callback; the AAC branch gains `aacparse` (`isofmp4mux` takes only parsed
    AAC); the muxer's pads are `sink_%u`. `Started` = the first bytes in `on_bytes` (the init
    segment, which `isofmp4mux` writes with the first chunk); no `Size`; `stats().size` = bytes
    given to `on_bytes`.
  - `MixOnly`: each source `input ! volume ! audiomixer`, one AAC track without `taginject`.
  - `input_size`: system memory `videoconvert ! videoscale add-borders=true n-threads=0 !
    caps(output size, PAR 1/1)`; D3D12 `d3d12convert add-borders=true ! caps(D3D12, NV12, output
    size)` then, for an encoder without D3D12 input, `d3d12download ! videoconvert ! caps`.
  - App callers use `Output::File` (`recording::file(&plan)` for the path); behavior unchanged.
- Checked with a throwaway test (not kept; T015 writes the real ones), x264, 1080p30 from a
  960×720 input, two sources, `MixOnly`, `live`: `ftyp`, `moov`, `styp`, then `moof`/`mdat`
  ~every 100 ms (27 in 3 s); `Started` 170–180 ms after zero; `Finished` 9–21 ms after `stop()`;
  one H.264 1920×1080 track and one AAC track; the frame has black side borders. The D3D12 chain
  negotiates with `gst-launch` (NVENC in D3D12 memory, AMF through the download).
- README: Arch / CachyOS packages gain `gst-plugin-isobmff`. Ubuntu and Debian package no build
  of it (packages.ubuntu.com and packages.debian.org, by file `libgstisobmff.so` and
  `libgstfmp4.so`, resolute, noble, sid, trixie): the README says to build the crate from
  gst-plugins-rs (`cargo cinstall`).
- fmt, clippy and `cargo test --workspace` pass on Windows; clippy and the record and app tests
  pass on CachyOS.

## Done the session before (2026-12-10, Phase 2: T013)

- Probe P2b (measurements/probes.md): key frames through `isofmp4mux` with the encoder's GOP at
  1 s and 2 s, 1080p, 20 s, on NVENC, AMF, x264, D3D12, OpenH264 (Windows) and NVENC, x264
  (CachyOS). Every encoder takes the muxer's request each second. With GOP 1 s, x264 on CachyOS
  adds its own key frame one frame before the request in every run (4 of 4); with 2 s, never.
  T016's doubled key frames did not reproduce with `tune=zerolatency`. Parser:
  scratchpad `gop/keys.js` (Node), not kept.
- Decision (agent, from P2b; research R3 and R5, contracts/live.md, the task updated): the live's
  GOP is **2 s**; the key frame each second comes from the muxer, the GOP is the fallback.
- T013: `crates/record/src/encoders.rs` `configure_live` (the recording's settings with GOP
  2 × fps, plus `LIVE_SWITCHES`: NVENC `zerolatency rc-lookahead=0`, AMF
  `usage=ultra-low-latency`, QSV `low-latency`, VA `b-frames=0`, x264 `tune=zerolatency`) and
  `live_encoder` (`order`'s H.264 entry). Tests: each switch exists and takes its value on every
  registered element, GOP 120 at 60 fps (QSV and VA not registered on either PC: skipped).
- fmt, clippy, `cargo test --workspace` pass on Windows; the encoders tests pass on CachyOS.

## Done the session before (2026-12-10, Phase 2: T017, T021)

- T017: `crates/live/src/hls.rs`: `Hls::{new(init, timescale), reset(init, timescale), push,
  playlist(key), segment(n), init}` (contracts/live.md and the task text updated with the
  signatures). Choices taken there, for T022:
  - `reset` forgets the old run's segments (they need the old init; `/hls/init.mp4` serves only
    the current one), keeps the numbers going and marks the new run's first segment
    `#EXT-X-DISCONTINUITY`; `#EXT-X-DISCONTINUITY-SEQUENCE` (written only when not 0) counts the
    discontinuities gone from the playlist. A reset before any segment is no discontinuity.
  - A segment ends only at the next key chunk (its duration is the `tfdt` difference; the
    chunks' own total if the time goes back), so the playlist trails the live by one segment, as
    R5 measured. `#EXT-X-TARGETDURATION` is the longest segment so far, rounded, at least 1,
    never lowered (RFC 8216). A segment past 10 s without a key chunk is dropped.
  - The init URI is always `init.mp4?k=`; after an Apply the page loads the stream again (R8),
    so no per-run URI.
- T021: `crates/live/src/events.rs`: `State` (`live`, `minimized`, `restarting`, `password`,
  `ended`), `encode(state)`, `KEEP_ALIVE` (15 s) and `KEEP_ALIVE_TEXT` (`:`), `Events::{new,
  set, subscribe, current, open}` with one `mpsc` channel per stream (no change is lost, so a
  revoked page always gets `password`), `Subscription::next(keep_alive)` → text to write or
  `None` to close. `password` goes only to the streams open at that moment and never becomes the
  current state; `ended` does, so a late stream gets `ended` and closes. For T022: call
  `set(Restarting)` then `set(Password)` on an Apply with a new password, before revoking keys.
- fmt, clippy and `cargo test --workspace` pass on Windows. Not run on CachyOS (no Linux code).

## Done the session before (2026-12-10, Phase 2: T019, T020)

- T019: `crates/live/build.rs` lists `viewer/dist` (only top-level `.js` files named with
  letters, digits, `-`, `_`; anything else stops the build, so nothing is left out silently) and
  writes the `/js/<name>.js` table; `crates/live/src/assets.rs` holds the fixed routes,
  `lookup(path)` (exact match only) and `paths()` for T023. Tests: every route's type and bytes,
  every file of `viewer/dist` embedded, ~30 near-miss paths refused. `viewer/style.css` is still
  empty (T003's placeholder).
- T020: `crates/live/src/viewers.rs`: `Viewers::{mint, is_valid, admit, media_written,
  stream_closed, tick, restart, set_password, set_limit, revoke_all, count}`, own base64url and
  constant-time comparison (no new dependency). Readings of the rules taken there, for T022 to
  follow:
  - Throttle: failures 1–3 answer at once; the 4th answers `401` then the address waits 1 s, the
    5th 2 s … 30 s. A try during the wait (even the right password) gets `Wait`, not counted as a
    failure. A right password does not reset the count; only 10 minutes without a failure do.
  - An admitted key **holds a place** before its first chunk (so two keys cannot both pass the
    last place); it is **counted** only from `media_written`. A stream that ends before any chunk
    frees the place through `stream_closed`.
  - `restart(now)` must be called **before** the media connections close: each viewer keeps its
    place and stays counted for 10 s (the footer does not drop to 0 during an Apply).
- Open for T022: minted keys are kept until `revoke_all` (no cap). Without a password anyone with
  the link can mint keys at the per-address request rate (30/s, ~100 bytes each). Decide in T022
  whether to drop keys that never got media after some time, or cap the table. (Settled in T022:
  a cap of 1024, the idle key unused the longest dropped.)
- fmt, clippy and `cargo test --workspace` pass on Windows. Not run on CachyOS (no Linux code).

## Done the session before (2026-12-10, Phase 2: T011, T012, T016)

- T011: `Live` (`[live]`), `Opening`, `Streaming` (`[streaming]`), `hotkeys.live` /
  `live_screenshot`, `overlay.live` (`LiveDisplay`) and `BubbleKind::Live` in
  `crates/settings`, with the contract's read rules 1–6 and tests (84 in the crate). `mode` keeps
  only the `WxH@F` form (checked as the capture crate's `ModeChoice` reads it) and stays text;
  the app matches it against the device's modes later (T033). `is_public_address` is public for
  the settings field (T034). The bubble arrays are now six wide (the Slint layout already
  reserved index 5; Live has no value yet, so it never shows); app tests updated.
- T012: `live_auto_kbps` and `mbps_per_viewer` in `crates/record/src/bitrate.rs`.
- T016: `Chunker` and `KeyWindow` in `crates/live/src/chunks.rs`, `pub type Bytes = Arc<[u8]>`.
  Two changes to the task text (tasks.md updated): a chunk's `duration` is the video samples'
  total from its `trun` (waiting for the next chunk's `tfdt` would hold every chunk back about
  100 ms); an audio-only fragment (isofmp4mux's last) is a chunk at the previous chunk's end with
  duration 0. The test stream `crates/live/tests/data/stream-x264.mp4` (640×360 at 30 fps, 10 s,
  678 KB) is made by `gst-launch-1.0` until T015 replaces it with the `Recorder`'s output.
- Found while making that stream (recorded in probes.md, P2): `x264enc key-int-max=30` (GOP of
  exactly 1 s) through `isofmp4mux` gives two key frames a second (x264's GOP and the muxer's key
  requests out of step); with a GOP of 2 s the muxer's requests alone give one every second.
- fmt, clippy and `cargo test --workspace` pass on Windows. Not run on CachyOS: no Linux code
  changed (the Phase 2 checkpoint runs both systems).

## Done the session before (T001–T004, T006, T008, T009)

- T001: `crates/live` (empty modules), workspace member, `app` dependency, the platform boundary
  test covers it; fmt, clippy, tests pass on Windows and CachyOS; `cargo deny` passes.
- T008 (P4): 38 UPnP files in `crates/live/tests/data/upnp/` (folder `-text` in
  `.gitattributes`). T009 (P5): address dumps in `crates/platform/tests/data/net/`; no global
  IPv6 on either PC, so the IPv6 pick has only a synthetic input; R13 and contracts/platform.md
  gained "not tentative".
- T004 (P1a) and T006 (P2) run and recorded in [measurements/probes.md](measurements/probes.md).
  P1a failed (`mp4mux streamable` writes one `moof` per track); the maintainer chose
  `isofmp4mux` (2026-12-10): research R2, R3, R20, plan, contracts/live.md and tasks T005, T014,
  T015 updated. AMF in `ultra-low-latency` ignores `gop-size` and relies on `isofmp4mux`'s key
  requests (R3). The CachyOS test PC got a full `pacman -Syu` and `gst-plugin-isobmff`.
- T002 (`windows-sys` network features) and T003 (the `viewer/` project: TypeScript 5.9, `tsc`
  into `viewer/dist` (committed, `!/viewer/dist/` in `.gitignore`), CI job `checks` builds it and
  fails on uncommitted compiled files, new ones included, with `git status`, not `git diff`).
- Committed: `feat(live): add the live crate`, `docs(direct-link): record probes P1a, P2, P4 and
  P5`, and the muxer decision.

## Done in the session before (tasks)

- `/speckit-tasks`: tasks.md in the recording's format. Choices made there: UPnP lands in US3,
  so US1 runs on the maintainer's network shape (STUN address, amber No UPnP tag); the Stream
  panel reuses the Record panel's rows through a shared module `app/src/panel_common.rs`; the
  server probe (SC-008) is a Python script in `tools/live-probe`; sleep is detected by a
  wall-clock jump between ticks (no OS call); probe P4 is the collection of router descriptions
  and SOAP answers into `crates/live/tests/data/upnp/`.

## Done two sessions before

- `/speckit-plan`. Checked on the PCs: `isofmp4mux` (the spike's muxer) is in the Windows
  GStreamer but **not packaged for CachyOS**, so the plan uses `mp4mux streamable` (already used
  by the recording) and probe P1 confirms it; `isofmp4mux` is the fallback.

## Decisions (confirmed by the maintainer, 2026-12-10)

- UPnP is tested only against a fake router in the automated tests: no network with a UPnP
  router is available (spec SC-007, quickstart §5, research R14 and P4 updated).
- Changes during a live need Apply (short pause, pages resume by themselves); only volumes
  apply at once (spec D8, kept).
- Live = the recording's pipeline with a stream output (`crates/record`), one mixed AAC track at
  128 kb/s; the server and network code in a new crate `crates/live` (R1–R3).
- Server on std threads with `httparse` and one dual-stack socket (`socket2`) (R6).
- Password: one `POST /api/key` route mints a viewer key carried as `?k=` (R9); the only non-GET
  route, justified.
- Viewer page: TypeScript in `viewer/`, compiled by `tsc`, output committed, CI checks it (R7).
- Own small UPnP client (IPv4 mapping and IPv6 pinhole, leases, cleanup list in
  `capturax.toml`) and own STUN request (R14, R15).
- A lower live resolution or frame rate is made in the live's pipeline; the device keeps the
  preview's mode (R10). Live bitrate table: about 6 Mbps at 1080p60 (R10).
- Screens and windows on Windows shared through a new screen hub; Linux portal casts are not
  shared (spec FR-008 updated) (R12).

- `/speckit-analyze` findings fixed (2026-12-10): Access cards show their next action as one
  button only where the app can fix it (**Settings** on Port closed and the red No UPnP; CGNAT
  none, its next action is the selector) (spec Clarifications, FR-013, constitution II); the
  router openings never delay Go live's 2 s (FR-019, R14, R16); the popover's Copy link runs
  Access's check when the address is unknown (FR-002); a second consumer of a shared screen
  session gets the session's size as Native, never scaled up (R12); notice texts in FR-033 and
  FR-036; the server probe is a Rust example, not Python.
- No server is built into the app: the Server link choice, the CGNAT card's Server button and
  every server action appear only once the user sets a server that accepts them; hidden, not
  grayed; the settings' server fields are always visible (product.md F36, roadmap #12).

## Open questions

- Whether to commit the spike's code on `spike/live-delay` (reference only, never merged) or drop
  the worktree `D:\Arquivos\Projetos\CapturaX-spike`; P1b was its last use. T052 can reuse its
  clock page (`clock.html`) if the app's debug page does not replace it.
- The Windows firewall rules `p3-listen.exe` (scratchpad probe) and
  `capturax_platform-bea850e794675892.exe` (T018's platform tests) can be deleted.
- **Viewer sounds (maintainer, 2026-12-11)**: the maintainer made `viewer-in.wav` and
  `viewer-out.wav`, left **uncommitted in the repository root** until their task. They add a
  sound when the viewer count goes up or down during a live. Specified (spec Clarifications
  2026-12-11, FR-025a, edge case, data-model `quiet_until`, task T079): one sound per viewer, no
  limit, played one after another as Discord does (maintainer's choice); no sound from an Apply
  until 10 s after the live resumes (maintainer, 2026-12-11: Apply would otherwise replay every
  sound). T079 moves the files to app/sounds/.

## Next step

1. Kicking a viewer out stays out for now (maintainer: always used with no limit).
   Then Phase 8, from T076 (the long runs). T089 (the page remembers the viewer's sound) is an idea the maintainer
   asked about on 2026-12-15, for when it fits; it needs their go and a spec change.
2. When the iPhone is available: T052 (SC-004 delay with the iPhone and the PC clock page; the maintainer's friend with the
   iPhone): also look at the key frames' quality with T087's VBV.
3. The hardening spec (its own branch, from this one) holds the rest of reference-comparison.md;
   it merges after this spec.
4. Before the next CachyOS build: check out this branch there (the clone may be on hardening), then the bundle, `git fetch /tmp/capturax.bundle
   feat/20261210-141616-direct-link` and `git reset --hard FETCH_HEAD` (no upstream there).
