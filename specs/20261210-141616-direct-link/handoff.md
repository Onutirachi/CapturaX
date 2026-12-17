# Handoff: Direct Link Live

**Updated**: 2026-12-17 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

What was done in each session is in `git log`, [tasks.md](tasks.md) and [measurements/](measurements/).
The old session notes are in [handoff-history.md](handoff-history.md): search it, do not read it whole.

## State

User Stories 1, 3, 4 and 5 are complete; US2 waits only for T052. Everything up to 6ad85dd is committed,
nothing is pushed. Open tasks: T052, T076 (CachyOS half), T077, T078; T089 is an idea, not approved.

## Last session (2026-12-17, T077 on Windows)

- Go live with a chosen window that closed: passed ("No source to stream", **Choose source**).
- The PC's sleep during a live (28 s, S3): the live ended with the right reason, but two faults showed:
  1. The notice went out as a system notification about 5 s after the wake (the window had no focus) and
     the maintainer did not see it. Windows kept it in the notification center.
  2. The ezcap did not come back. The card or its driver was stuck, not CapturaX: another program got
     `0x8007001f` too, while the C920 worked. `woke` (app/src/preview.rs) makes every error after a wake a
     "Disconnected", so the app opened it again every 5 s without end. Opened again, the app said
     "in use", which was false.
- Restarting the card's own controller brought it back without opening the PC (the app reconnected by
  itself): as administrator, `pnputil /restart-device` on `PCI\VEN_1B73&DEV_1100…`.
- A device really in use gives another code, `0xc00d3704`. Both reach the app as the same GStreamer
  error; whether the app can read the code is not checked.
- None of this is in measurements/acceptance.md yet.

## Open questions

For the maintainer:

- **After a wake** (proposed, not approved; device preview's and this spec change first): stop trying after
  30 s and show the error with **Try again**; show the live's end in the app too once it has focus; do
  not say "in use" when the device is not working.
- **A webcam with no Resolution or FPS chosen** streams in its largest mode even at 2 fps (the C920:
  2304×1536), and at 480p in 5 fps (`live::open_mode`, `stream_panel::largest_mode`, FR-010).
- T089: the page remembers the viewer's sound. Needs their go and a change to FR-027.
- `spike/live-delay` (worktree `D:\Arquivos\Projetos\CapturaX-spike`, uncommitted changes): commit for
  reference or drop. T052 may use its `clock.html`.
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

The full reasons are in spec.md "Clarifications" and research.md (R1–R21). The ones easy to undo by mistake:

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

- The ezcap is **inside** the Windows PC though Windows lists it as USB: never ask to unplug it. Before it
  moves to CachyOS, finish every Windows check that needs it.
- Build with `cargo build --release`: a plain `cargo build` leaves the old release in place.
- `capturax.log` turns over at 1 MB with one backup: after a long run or a retry loop look in
  `capturax.log.1` too.
- The PC ran on the High performance plan until 2026-12-16, T076 included; it is on Balanced now. Repeat one
  latency run (5 min). Latency runs need Lowest latency; the maintainer uses Follow monitor: put it back.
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

1. The maintainer decides on the changes after a wake (above); specs first, then the code, then the sleep
   test again. Record both edge cases in measurements/acceptance.md.
2. T077: the Android phone (Chrome); the iPhone when it is available, with T052 (look also at the key frames'
   quality, T087, and the delay: a chunk may take one frame more than 100 ms). Chrome and Edge on Linux
   are not installed there.
3. T076 on CachyOS once the ezcap is there; it starts with T043's open check.
4. T078, then the pull request. The hardening spec (its own branch, from this one) merges after it and holds
   the rest of reference-comparison.md. Before building on CachyOS: the bundle, then `git fetch
   /tmp/capturax.bundle feat/20261210-141616-direct-link` and `git reset --hard FETCH_HEAD`.
5. After this spec, asked by the maintainer (2026-12-17): a spec for the code's structure. Other people will
   run the app on their PCs and networks: it must be complete, reliable and stable, without duplicates,
   workarounds or dead code. Their direction: `App` becomes a thin router and each feature (preview, audio,
   recording, live, screenshot, hotkeys, tray) owns its state and follows `handle(event) -> Vec<Command>`,
   its logic pure and tested. They do not know Rust or Slint: the agent makes the technical choices and
   explains each decision in plain words, with a recommendation. No guide for people for now. A diagnosis comes first;
   no code before the spec is approved.
6. Also asked by the maintainer (2026-12-17): a working design system (tokens, reusable elements, rules), since each
   new panel brings its own one-off pieces. Recommended: its own spec, before the fixes of roadmap #17, which
   then use it. Counted that day in app/ui: one `Select` (12 uses, fine); buttons in `ActionButton`,
   `IconButton` (its `text` makes it a text button too), `AddButton`, `WindowButton`; four text fields written
   apart (`FieldRow`, `MbpsField`, `PasswordRow`, `ExecutableField`); corners of 12 px written by hand, no token;
   spacing mostly literal (4, 6, 8, 10 px). Wanted: a page with every element, and a test that fails on a
   one-off, as the i18n and platform boundary tests do.
