# Handoff: Direct Link Live

**Updated**: 2026-12-21 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

What was done in each session is in `git log`, [tasks.md](tasks.md) and [measurements/](measurements/).
The old session notes are in [handoff-history.md](handoff-history.md): search it, do not read it whole.

## State

**Accepted by the maintainer on Windows 11 and on CachyOS** against User Stories 1 to 5 (SC-011,
2026-12-21). Every task is done (T078 included); T089 is an idea, not approved. The branch is pushed and its
pull request opened; it waits for the maintainer's merge.

## Last session (2026-12-21, T078)

- The acceptance summary opens measurements/acceptance.md: one row per criterion, Windows and Linux, then the
  phones, what is open by decision, never run, and found outside CapturaX.
- docs/roadmap.md #10 and AGENTS.md: built and accepted.
- Checks on Windows before the commit: `cargo fmt --check`, `cargo deny check licenses bans`, the viewer's `tsc`
  (dist unchanged) and its 72 tests, clippy with `-D warnings`, `cargo test --workspace`.
- The pull request's text follows #13's: what the live delivers, the criteria table, known limits.

## Session before (2026-12-21, T052 and T077's iOS)

- **No iPhone at hand**: iOS 27.2 ran under [iDroid](https://github.com/tiann/iDroid) on the maintainer's Xiaomi 12
  Pro (maintainer's choice). It is right for Safari's behaviour, not for delay or smoothness: it shows about 28 of
  60 frames a second. T052 and T077 say so; the real iPhone's delay stays the spike's (live-delay.md).
- **SC-004 passes** (latency.md "SC-004"): continuous 0.41 to 0.89 s on every real viewer (CachyOS PC, the S23 FE on
  Wi-Fi and on 5G at 2 Mbps, the portal on CachyOS), HLS 3.3 to 4.5 s. The S23 used the public address on Wi-Fi too.
- **US2 on CachyOS through the portal** (acceptance.md): sound, closed window ("Sharing stopped", page "Live ended" in
  0.4 s). A minimized window keeps casting under KWin and the portal gives no window state: accepted, FR-007 and US2
  scenario 2 amended (spec Clarifications 2026-12-21).
- **iOS findings → T095 (done) and the UI review** (acceptance.md "Safari on iOS 27.2 under iDroid"): (1) in iOS's own fullscreen
  (`webkitEnterFullscreen`; the iPhone has no element fullscreen, so no ambient light there, accepted) the live's end
  leaves the last frame frozen: leave that fullscreen at "Live ended"; (2) Safari paints the status bar and toolbar
  strips in the theme's background, the ambient light not reaching them: moved to docs/roadmap.md #17 (UI review)
  by the maintainer, research first there.
- T095 (viewer/src/screens.ts `leavesVideoFullscreen`, main.ts `draw`): the page leaves the iPhone's video fullscreen
  whenever it hides the video, stays over the last frame; FR-027 amended; checked in iDroid.
- Scripts in `target/t052/` (clock.html, lan.mjs, us2.mjs; copies on CachyOS in `~/capx/`); screenshots in
  `clips/t052/` (not in git). Windows: the app's `[live]` restored to source screen; CachyOS: its `[live]` set back to
  the device, the portal token cleared, app, tones and the clock window stopped.

## Earlier (2026-12-21, T094: the live's sound drifting)

- **The cause is the card, not CapturaX** (research R22, measurements/acceptance.md "The cause is the card"). It
  holds its sound before sending it and the hold shrinks by about 2 ms a minute (the sound less and less
  late, never ahead of the game), while its picture's delay stays the same: the same with
  GStreamer alone (`target/t094/g1.mkv`: beep −2.37 ms a minute, flash −0.04). The card's audio drives the
  PipeWire graph at 48 002 samples a second (its own clock, +44 ppm); our `captured` and follower follow the
  samples within 0.01 ms (`target/t094/t094_probe.rs` and `p1.txt`, the probe not in git; it was built in the
  CachyOS clone and removed after).
- The two T076 lives were one drift (the second began where the first ended, less 4 min), even with the app
  and mpv closed for 2 min between them. The card restored its hold some time in the next 40 idle minutes
  (unseen; research R22 finding 6). The recording's
  "other way" was the feeder's ±10 ms picture steps.
- Nothing to fix (the rule for faults outside CapturaX). T094 done; SC-003 on CachyOS judged on what CapturaX
  adds. The maintainer accepted it: **T076 is done** (both systems).
- Left on CachyOS: the clone clean at 05cfa31, mpv stopped; `~/capx/t094/` (probe output, `g1.mkv`).

## Earlier (2026-12-21, T076's CachyOS half)

- The ezcap is now **inside the CachyOS PC**. Its HDMI input is the PC's own HDMI output and its passthrough feeds
  the monitor, which so runs at 1920x1080@60 (the card's EDID). No PS5 (maintainer's choice).
- Passed: T043's open check, SC-001 (+0.1 ms median both modes; p95 +1.0 maximized, at the limit, +0.8
  fullscreen), glass to glass (+0.3 ms with a live), SC-002 (Chrome, Edge 100 %; Firefox alone 99.99 %), SC-010.
  measurements/latency.md and acceptance.md "The long run on CachyOS"; scripts in `target/t076l/`.
- **SC-003 fails on CachyOS**: in the stream as sent, the sound drifts about −1.6 ms a minute (+25.9 → −21.4 ms
  and −31.2 → −77.0 ms in two 30-minute lives); the recording of the same capture drifts the other way
  (−66 → −52 ms in 10 min). New task T094: diagnosis and research first, no code before.
- The closed loop (card and screen on one clock) fixes the preview's phase at each start: fullscreen
  `ready_ms` read 0.7, 8.3 or 24.7 ms by start. Compare with and without a live only within one app run.
- The phone on 5G reached CachyOS through `target/t076l/relay.mjs` on Windows (the router forwards 8787 to
  Windows); stopped. A port scanner connected once through it (the port is public, as in the Windows tests).
- Left on CachyOS: the app closed, its settings restored exactly (`~/capx/capturax.toml.bak-t076l`), ufw's 8787
  rule deleted. Kept for T094: the test recording `~/Vídeos/CapturaX/CapturaX 2026-12-21 12-45-17.mp4` (970 MB)
  and the saved streams in `~/capx/t076l/` (copies in `target/t076l/`); clips `clips/t076-l-g2g-*.mp4`.

## Earlier (2026-12-21, T077: Chrome and Edge on CachyOS)

- Chrome 159 and Edge 159 installed on CachyOS from the AUR (maintainer's ok); the CachyOS clone updated to 05cfa31
  and built. Both pass: play, sound after the speaker, both themes and languages, nothing cut at the four sizes
  (measurements/acceptance.md "Browsers and the page's look", `target/t077/cr.sh`). Left in T077: the iPhone.
- Over SSH both browsers loaded no page at all: they waited for the KDE wallet (an empty one nobody knew the
  password of), its window reopening at each Cancel. The KDE wallet is now off on CachyOS (maintainer's ok:
  `kwalletrc` `Enabled=false`, the empty wallet moved to `~/capx/kwallet-bak/`); both browsers load at once.
- The clone's `target/release/capturax.toml` was restored after the run.

## Earlier (2026-12-21, T093 checked with the maintainer)

- T093 passed on Windows (measurements/acceptance.md "After a wake, and "In use""): "In use" with OBS
  holding the ezcap and **Try again** after OBS closed; the live's end shown in the app at the next focus;
  after a wake the stuck ezcap shows "Cannot open" with **Try again** after about 35 s, never "In use".
- The ezcap sticks after **every** real sleep, with the app, with OBS, or with nothing open (GStreamer tests
  without the app, same file). Outside CapturaX, not worked around. Only `pnputil /restart-device` on
  `PCI\VEN_1B73&DEV_1100…` (as administrator) brings it back; the first open right after may fail.
- A sleep that only turns the displays off: Logitech G HUB's agent, stuck while closing, held an away mode
  request (`powercfg /requests` as administrator). Stopping `lghub_agent.exe` freed it; it made the first
  OBS sleep look like a success.
- What T093 built (2026-12-17): `Event::WakeOver` (app/src/preview.rs) and `WAKE_TRIES` (app/src/app.rs),
  about 35 s of tries in all; the Windows "In use" query (crates/platform/src/windows/camera.rs, device
  preview research R6; by hand `cargo run -p capturax-platform --example camera_use -- "mf:<symbolic link>"`);
  `UnseenEnd` (app/src/notices.rs). Clippy and every test pass on Windows and CachyOS.

## Open questions

For the maintainer:

- **A webcam with no Resolution or FPS chosen** streams in its largest mode even at 2 fps (the C920:
  2304×1536), and at 480p in 5 fps (`live::open_mode`, `stream_panel::largest_mode`, FR-010).
- T089: the page remembers the viewer's sound. Needs their go and a change to FR-027.
- `spike/live-delay` (worktree `D:\Arquivos\Projetos\CapturaX-spike`, uncommitted changes): commit for
  reference or drop (T052 used a copy of its `clock.html`, `target/t052/`).
- Windows firewall rules left by probes, can be deleted: `p3-listen.exe`,
  `capturax_platform-bea850e794675892.exe`.

Known and left as they are:

- app.rs `tick` takes a clock adjustment of more than 10 s for a wake and opens the preview's device again
  (also on `main`); `platform::uptime` would tell them apart.
- After an Apply that removes the password, a page already on the password screen stays there.
- While the recording and the live share a screen opened at another size, the live's Quality shows the
  screen's own size, not the session's.
- A page left in a background tab may reconnect about once a minute at 35 Mbps; not seen in front.
- More than ten pages opened at once from one address may leave one on the spinner (the rate limit).
- miniupnpd routers refuse an IPv6 pinhole asked over IPv4 (research R14).
- docs/roadmap.md #14 still says Ctrl+Shift+F9 / F10 open the panel as a compact window; its spec decides.

Never run: a real UPnP router, a real IPv6 viewer, HDR screens, the capture fallback before Windows 11
24H2, the portal's **View in preview**, an Apply with the view on, the page stopped in the background on
Firefox, Safari or a phone.

## Decisions and why

The full reasons are in spec.md "Clarifications" and research.md (R1–R22). The ones easy to undo by mistake:

- **`isofmp4mux`, not `mp4mux`**: `mp4mux streamable` writes one `moof` per track (R2).
- **Encoder GOP of 2 s, a key frame each second asked by the muxer**: at 1 s, x264 doubles them (R3).
- **The port is bound in `crates/platform`**, exclusive on Windows: otherwise two programs split the port
  (R6). On Linux `SO_REUSEADDR`, or the port is refused for a minute after Stop.
- **`server.input()` is taken again for each pipeline, after `restart`**: the old one's last bytes must not
  enter the new stream (contracts/live.md).
- **Limits sized for ten viewers behind one router** (64 connections, a burst of 400 requests): the page
  makes 26 requests (contracts/http.md).
- **Our own Windows capture**: GStreamer's caps at 48 new pictures a second on a 144 Hz screen (R21).
- **The feeder sends each frame at its slot's exact time**: rounded times broke the 100 ms chunks and the
  recording's plain copy (R21).
- **Quality is the live's output, not the device's mode**; never scaled up (R10).
- **Changes during a live need Apply**, only volumes go at once (spec D8).
- **A sleep is uptime without new chunks**, not a wall clock jump, which a clock adjustment also makes (R16).
- **Under the Wayland portal each hotkey has its own key**: KDE runs one action per key (FR-031).
- **Devices' colors are read in the matrix they declare**: the C920 is BT.601 at 1080p (recording R6).
- **No server is built in**: every server action stays hidden, not grayed, until the user sets one.
- Kicking a viewer out stays out for now (maintainer: always used with no limit).

## Warnings for the next sessions

- The ezcap is an internal card (Windows lists it as USB): never ask to unplug it. **Since 2026-12-21 it is
  inside the CachyOS PC**, fed by that PC's own HDMI (its passthrough to the monitor). Before it moves back to
  Windows, finish every CachyOS check that needs it (none left after T094 unless the maintainer asks one).
- Build with `cargo build --release`: a plain `cargo build` leaves the old release in place.
- `capturax.log` turns over at 1 MB with one backup: after a long run or a retry loop look in
  `capturax.log.1` too.
- The PC is on the Balanced plan since 2026-12-16 (SC-001 repeated on it, 2026-12-21). Latency runs need Lowest
  latency; the maintainer uses Follow monitor: put it back.
- The maintainer's 5G (1.6 to 7 Mbps) proves the link works from the internet, not smoothness.
- A new test executable that binds every interface raises the Windows firewall question.
- **CachyOS**: the clone may be on the hardening branch: check before a `reset --hard`. `~/capx/t055src` is a
  copy, not a clone, without c2aa14d. `~/capx/t055.sh` deletes the app's log and restarts the simulated
  camera when sourced. ufw denies 8787 from outside. Check that the monitor is on
  (`/sys/class/drm/card*-*/status`) before any UI test. The simulated capture card: handoff-history.md, "T043
  on CachyOS".
- **Two fixes exist on both this branch and hardening, written apart**: displays kept on (6ad85dd here; T010, T011
  there) and a still screen or window (c2aa14d here; T019 there). When merging, keep one of each, on purpose.
- `target/t047/lib.ps1` `Get-Window` may pick the wrong window: do not use it as it is.
- Useful scripts (not in git): `target/t076/` viewer.mjs (a viewer measured inside the page),
  `target/t062/` front.mjs and wire.mjs, `target/t067/proxy.mjs` (times any browser by itself).

## Next step

1. Every test (T052, T076, T077, the CachyOS part and the iPhone included) runs before the merge; none is
   left pending (maintainer, 2026-12-17).
2. T095 and T077 are done (2026-12-21). T087's key frames were not judged on the phones (iDroid
   stalls).
3. T078 done; the pull request waits for the maintainer's merge (squash, as #13). The hardening spec (its own branch, from this one) merges after it and holds
   the rest of reference-comparison.md. Before building on CachyOS: the bundle, then `git fetch
   /tmp/capturax.bundle feat/20261210-141616-direct-link` and `git reset --hard FETCH_HEAD`.
4. After this spec, asked by the maintainer (2026-12-17): a spec for the code's structure. Other people will
   run the app on their PCs and networks: it must be complete, reliable and stable, without duplicates,
   workarounds or dead code. Their direction: `App` becomes a thin router and each feature (preview, audio,
   recording, live, screenshot, hotkeys, tray) owns its state and follows `handle(event) -> Vec<Command>`,
   its logic pure and tested. They do not know Rust or Slint: the agent makes the technical choices and
   explains each decision in plain words, with a recommendation. No guide for people for now. A diagnosis comes first;
   no code before the spec is approved. The review also takes each technique in use (capture, audio,
   encoding, the live's server and page, the platform code) and searches how similar open source programs
   and the systems' own APIs do it: is ours correct, is there a more robust one? Findings with their
   sources go in research.md (maintainer, 2026-12-17; the same for the reviews in the specs after it).
5. Also asked by the maintainer (2026-12-17): a working design system (tokens, reusable elements, rules), since each
   new panel brings its own one-off pieces. Recommended: its own spec, before the fixes of roadmap #17, which
   then use it. Counted that day in app/ui: one `Select` (12 uses, fine); buttons in `ActionButton`,
   `IconButton` (its `text` makes it a text button too), `AddButton`, `WindowButton`; four text fields written
   apart (`FieldRow`, `MbpsField`, `PasswordRow`, `ExecutableField`); corners of 12 px written by hand, no token;
   spacing mostly literal (4, 6, 8, 10 px). Wanted: a page with every element, and a test that fails on a
   one-off, as the i18n and platform boundary tests do.
