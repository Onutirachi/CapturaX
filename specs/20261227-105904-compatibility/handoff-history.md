# Handoff history: Compatibility

Finished sessions, moved from [handoff.md](handoff.md).

## T011 to T021b (2026-12-27 and 28)

- T011: `record::fit::fit`, the one place that reduces a size.
- T012: `plan` of the recording and of the live make the fitted size (`Reduced::of` in `app/src/panels/quality.rs`),
  scaled in the pipeline; the automatic bitrate is the made size's.
- T013: the amber card in both Quality lists (`QualityRow`'s `warning`), and the notice once it runs.
- T014: `record::overload` (the window) and `RecordEvent::Overloaded`; the notice, and the total in the log at the end.
- Found by SC-001's test: AV1 from 3840 × 2160 up never recorded. Fixed (`no_guessed_tier`, research R2).
- T015: `platform::cards()` (LUID, maker, name; empty on Linux). The log at start lists every card, on a thread of its
  own; the preview's line names its card (`presentation: on graphics card …`), without the LUID, which wgpu gives only
  through a Windows call (constitution IV). On this PC: the RTX 5070 Ti first, then the AMD Radeon. The log lines
  themselves were not seen in a running app: look at them in T021's session.
- T016: `capture_card` in `app/src/panels/source.rs` is the one place that chooses the capture's card: the encoder's,
  the one a **Try again** will use included. The hub keeps it for the session's life, also when it opens again. T021
  changes only that function if the screen's card proves better. Log: `screens: … opened … on card …` (the encoder's)
  and `screens: session N captures on card …` (the real one); not seen in a running app yet: T021.
- T017: an encoder that takes Direct3D 11 and not 12 (AMD's) gets the screen's frames copied on the graphics card
  (`d3d12_input`), and the recording's screenshot reads them with `d3d11download`. Research R3, "As built (T017)". Its
  gain in a real recording was not measured: T021's session, with `CAPTURAX_ENCODER=amd`.
- T018: a screen whose capture fails to start opens the other way, once, in both directions (`other_way` in
  `app/src/features/screen_source/io/sessions.rs`; the hub's `lost`). Research R4, "As built": not seen with a real
  failure, and this PC (24H2 or later) cannot take the older Windows' path by itself.
- T019: `crates/platform/src/windows/hdr.rs` (the screen's HDR state and the shader) and the pool's format in
  `gpu_capture.rs`. Research R6, "As built": not seen on a real HDR screen. T021 must look, with HDR switched on **and**
  off during a recording of a still screen, the white level moved, and a window taken from one screen to the other; the
  log says `capture: the screen's HDR is on, SDR white at N nits`, and warns once if a picture cannot be converted.
- T019a, asked by the maintainer after T018 (FR-005a): before Windows 11 24H2 a window, or a screen duplication
  failed on, gives about 60 frames a second. `platform::capture::rate_capped`, the hub's `Seen::capped`, `Hold::capped`;
  the card under FPS (`QualityRows::with_cap`) and the notice (`tells_cap` in `app/src/panels/source.rs`). Tested with
  simulated sessions only: this PC is not capped, so neither the card nor the notice was seen in the running app.
- T020: `surface_format` in `app/src/render/gpu.rs`: the first of `Bgra8Unorm` and `Rgba8Unorm` in the surface's list;
  without one, the first that is not sRGB, as before. Tested on lists only; the window on an HDR screen: T021.
- T021: results in `measurements.md` (the two graphics cards, HDR). The encoder's card is kept. HDR is right, on a virtual
  screen, removed after. The notes "not seen" and "T021 must look" above are settled, but for T018's fallback and
  T019a's card and notice.
- T021a: AMD's encoders use `balanced` (maintainer's go; measured first). Whether it ends the losses is not proven.
- T021b: a window's screen is looked at with each picture (`look_at_screen` in `gpu_capture.rs`), and 8-bit pictures left
  over on an HDR screen are dropped; seen on the virtual screen, no frame wrong. Whole checks passed:
  Windows 1709, Linux 1676.
- T022, T023: the older Windows interface's cameras, `measurements.md`; T023's whole checks: Windows 1716, Linux 1681.
- T024: `sizes` in `crates/capture/src/mode.rs`; `measurements.md`, "Size ranges". Whole checks: Windows 1720, Linux 1685.
- T025: `measurements.md`, "Conversions on several threads". Whole checks: Linux 1687; Windows 1721 and one failed, the D3D12
  test in real time (86 of 90 frames, PC loaded); on simulated time since then, and its whole suite passed.
- T026: the gate passed, FR-013 stays as written; research R8. `Recorder::set_input_color` made for it.
- T027: `color_standard` in `crates/settings/src/model.rs`. Whole checks: Windows 1726, Linux 1691.
- T028: `ColorChoice` and `Session::set_color`; research R8, "As built". Whole checks: Windows 1729, Linux 1694.
- T029: `Change::Color` in `device_source`, `Command::InputColor` in the recording and the live; research R8, "As built (T029)".
  Whole checks: Windows 1730, Linux 1695.
- T030: the control in the toolbar and Record; `ColorChoice` through the hub; Record's row locked while the live holds the
  device. Looked at off screen, before that lock. Whole checks: Windows 1734, Linux 1699.
- T031: `streak` in `RangeDetector`; research R8, "As built (T031)". Whole checks: Windows 1737, Linux 1702.
- T032: `Resampler` in `crates/audio/src/resample.rs`; research R9, "As built (T032)"; `measurements.md`. `capturax-audio` is
  optimized in debug builds too. Whole checks: Windows 1740, Linux 1705.
- T033: `Layout` in `crates/audio/src/layout.rs`, carried by both `Format`s; `capturax-platform` now needs `capturax-audio` on
  Linux too. Research R9, "As built (T033)". Tests only, no surround device tried. Whole checks: Windows 1747, Linux 1712.
- T034: `Matrix` in `crates/audio/src/layout.rs`, in place of `ChannelMap`; research R9, "As built (T034)". Tests only, no
  surround device tried. Whole checks: Windows 1753, Linux 1718.
- T035: `app_sound` in `crates/platform/src/windows/audio/loopback.rs`, `AudioRows::app_sound`; research R9, "As built (T035)".
  Looked at off screen, both panels, wide and compact, in English; no old Windows tried. Whole checks: Windows 1755, Linux 1718.
- T036: `AudioEvent::NoSound`, `AudioState::NoSound`, `Published::no_sound`; research R9, "As built (T036)". Looked at in the
  real app on the Linux PC, in Portuguese, with a PipeWire of the test's own without sound: the menu, both panels, and Record's
  list and the menu changing back when an output came. Not tried: the buttons' tooltips, a recording or a live there. Whole
  checks: Windows 1756, Linux 1719.
- T037: `stalled`, `resumed`, `reloaded` and the moving target in `viewer/src/edge.ts`; research R11, "As built (T037)".
  Simulated only, no real network or browser tried: the player tells no stall before T038. Viewer 88; `capturax-live` run on
  Windows, no other crate changed.
- T038: `isStall` and `dropped` in `viewer/src/edge.ts`, told by `viewer/src/player.ts`; the page frozen by a slow viewer's skip
  fixed; research R11, "As built (T038)". Tried in Chrome and Firefox with no window, against a test server, not a real live.
  Viewer 95; `capturax-live` run on Windows, no other crate changed.
- T039: `viewer/src/append.ts`, used by `viewer/src/player.ts`; 3 s kept behind; research R11, "As built (T039)". Tried in
  Chrome and Firefox with a refusal made by the test page. Viewer 104; `capturax-live` run on Windows, no other crate changed.
- T040: `default_gateway()` in `crates/platform/src/net.rs`; no router on a route that names none (a VPN's direct link). On both
  PCs it gives the system's own, `192.168.0.1`. Nothing uses it before T041. Whole checks: Windows 1757, Linux 1720.
- T041: the search and the choice in `crates/live/src/upnp.rs`, already used by the live and by Access; research R11, "As built
  (T041)". New questions `connected()` and `firewall_enabled()`, not used yet; `mapping()` now gives the PC and its port. Three faults
  put in the code were caught by the tests. No router answers UPnP on the maintainer's network (an independent search from both
  PCs, 2026-12-28), so it was tried only on simulated ones. Whole checks: Windows 1764, Linux 1727.
- T041a: a mapping refused with 402 is asked again without a lease (`crates/live/src/upnp.rs`), in a `fix:` commit of its own: the
  fault came with the direct link. Its test failed before the fix. Whole checks: Windows 1769, Linux 1732.
- T042: `Keeping` in `app/src/features/live/router.rs`, one step at a time with the caller's clock; research R11, "As built (T042)".
  Access needed no change: it already follows each state told. Simulated routers only. Whole checks: Windows 1768, Linux 1731.
- T051a: our code against the sources, 201 techniques; research R13 and `source-comparison.md`. Documents only, no code changed.
- T051b: eleven of its findings fixed (research R13). Those of `main` in a `fix:` commit each; SCR-2 folded into the 60 FPS notice's
  commit, LIV-2, LIV-4 and LIV-5 into the router choice's.
- T043: `Keeping::follow` in `app/src/features/live/router.rs`, told by Access's 30 s gathering; research R11, "As built (T043)". The
  contract changed first: a new IPv4 searches again too. Simulated routers only. Whole checks: Windows 1782, Linux 1745.
- T044: `look_up`, `network_changed` and `router_said` in `app/src/features/access/logic.rs`; research R11, "As built (T044)". Unit tests
  only, no real lookup made. Whole checks: Windows 1788, Linux 1751. Found on the way: `the_connected_service_of_one_router_is_used`
  failed by chance (2 of 12 runs), since the simulated router answered in order what the app asks side by side; answered by service
  now, 200 of 200, folded into the router choice's commit.
- T045: `Tag::MaybeCgnat` and `ipv6_unconfirmed` in `crates/live/src/links.rs`, `app/src/features/access/logic.rs` and
  `app/src/features/live/router.rs`; research R11, "As built (T045)". Simulated routers only; both tags and their Portuguese tooltips
  looked at off screen. Whole checks: Windows 1794, Linux 1757.
- T046: `ksni` 0.4 and `tray::watch` in `crates/platform/src/linux/tray.rs`, `Event::Available` in `app/src/features/tray/logic.rs`;
  research R10, "As built (T046)". Whole checks: Windows 1796, Linux 1763.
- T047: `Event::AwaitTray` and `Event::TrayShown` in `app/src/features/window/logic.rs`, `facts.tray_waits` in
  `app/src/features/tray/logic.rs`, `start_window` in `app/src/app.rs`; research R10, "As built (T047)". Whole checks: Windows 1799,
  Linux 1766.
- T048: `WAYS` and `suspend_x11` in `crates/platform/src/linux/power.rs`, `crates/platform/tests/display_hold.rs`; research R10, "As built
  (T048)". Stand-in services and an Xvfb only. Whole checks: Windows 1799, Linux 1772.
- T049: `ask_folder` in `crates/platform/src/linux/files.rs`, `FolderAnswer` in `crates/platform/src/files.rs`, `ShowPickerMissing` in
  `app/src/features/settings_panel/logic.rs`; research R10, "As built (T049)". Whole checks: Windows 1799, Linux 1776.
- T050: `version` and `serve` in `crates/platform/src/linux/hotkeys/portal.rs`, `WindowOnly { unsupported }`, the tests' own bus in
  `crates/platform/src/linux/test_bus.rs`; research R10, "As built (T050)". Whole checks: Windows 1800, Linux 1778.
- T051: `estimated-line` in `app/ui/components/info-bubbles.slint`. Whole checks: Windows 1800, Linux 1778.
- T052: the whole diff reviewed; `review.md` has each fault, its commit and the maintainer's decisions. Whole checks: Windows 1812,
  Linux 1792. Sixteen faults put in the code: all caught. Two tests of `app/src/core/route.rs` and three of Access changed with the corrected behavior.
- T053: the Linux half of the final checks; `measurements.md`, "The Linux half of the final checks". No code changed. Found T053a and T053b.
- T053a: `deep_caps` in `crates/record/src/pipeline.rs`; research R8, "As built (T053a)". T053b: `spareAt`, `thinner` and the seek in place in
  `viewer/src/edge.ts`; research R11, "As built (T053b)", contract rules 4, 11 and 12. Both tried in the real app on the Linux PC. Whole checks:
  Windows 1813, Linux 1792 without Xvfb (1791 before), viewer 109.
- T054: the Windows checks without the maintainer; `measurements.md`, "The Windows half without the maintainer". No code changed.
- T056: `measurements.md`, "Every requirement". The tests of the channels' positions were made stricter (in T034's commit); no change to the app.
- T055, the agent's part: `measurements.md`, "The Windows half in the foreground". No code changed. The maintainer's part: the same file, all right; the wide live's stops came from the measuring script.
- T057: `AGENTS.md`, `README.md`, `docs/product.md`, `docs/roadmap.md`. T002's worktrees (`CapturaX-main`) removed on both PCs.

## Test counts and T002's binaries (moved 2026-12-29)

The binaries went with the worktrees in T057; `f1b4f1d` builds them again.

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T020: Windows 1709, Linux 1676. After T024: Windows 1720, Linux 1685. After T025: Windows 1722, Linux 1687. After T026: Windows 1725, Linux 1690.
After T027: Windows 1726, Linux 1691. After T028: Windows 1729, Linux 1694. After T029: Windows 1730, Linux 1695.
After T030: Windows 1734, Linux 1699. After T031: Windows 1737, Linux 1702. After T032: Windows 1740, Linux 1705. After T033: Windows 1747, Linux 1712.
After T034: Windows 1753, Linux 1718. After T035: Windows 1755, Linux 1718. After T036: Windows 1756, Linux 1719. After T037: viewer 88. After T038: viewer 95. After T039: viewer 104. After T040: Windows 1757, Linux 1720. After T041: Windows 1764, Linux 1727. After T042: Windows 1768, Linux 1731. After T041a: Windows 1769, Linux 1732. After T051b: Windows 1777, Linux 1740. After T043: Windows 1782, Linux 1745. After T044: Windows 1788, Linux 1751. After T045: Windows 1794, Linux 1757. After T046: Windows 1796, Linux 1763. After T047: Windows 1799, Linux 1766. After T048: Windows 1799, Linux 1772. After T049: Windows 1799, Linux 1776. After T050: Windows 1800, Linux 1778. After T051: the same. After T052: Windows 1812, Linux 1792. After T053b: Windows 1813, Linux 1793 (1792 without Xvfb, as on that PC), viewer 109.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Decisions (moved 2026-12-29)

- In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
  distorting, HDR white at 240 of 255, Color standard shared by preview and Record.
- The comparison of the two graphics cards moved from the plan's step 4 to after step 5, to share one foreground
  session with HDR (T021).

- Taken by the agent in T010, open to correction: a live's peak is 4/3 of the bitrate (the bitrate itself on VA), so
  that peak and buffer together hold 1.5 (research R5); NVIDIA's `d3d12h264enc` is left out, also for recordings: it
  passes 3 times its bitrate. NVENC, first on that card, does not change.
- VA's bitrate was taken for the peak and is the target: its files were 1.5 times too big. Fixed, but neither VA nor
  QSV can be tried here (FR-032).

- Taken by the agent in T012, open to correction: the notice also comes for a start by a notice's **Try again** and by
  the toolbar's **Go live**, where the panel's warning is not seen either (FR-002a).
- Taken by the agent in T014, open to correction: an **Apply** is the same live, so the notice does not come again;
  a disk too slow to write also fills the encoder's queue and is told as an overload.
- Maintainer, from the mockups: the warning is an amber card (approved on `mockups/compatibility-card.html`); **Color
  standard** is a second group in the Color range menu (2A), a row under Color range in Record. That menu goes away
  in the UI review (roadmap #17).
- Taken by the agent in T016, open to correction: a live whose encoder changes at an **Apply** keeps its session's card.
- Maintainer, 2026-12-28 (FR-011): older interface's cameras open at their current size by themselves (T023); no In use and
  no Disconnected for them, accepted.

- Taken by the agent in T023, open to correction: the current size of those cameras is the existing **Auto source** mode; a
  saved device moves by name only from the older interface to the newer, never back (an unplugged camera must not become
  a program's camera), and not when two devices have its name.

- Taken by the agent in T024, open to correction: the input's own size, which V4L2 names beside the range, is offered
  too, common or not.

- Taken by the agent in T025, open to correction: `rayon` is a direct dependency now (it was already compiled for Slint).

- Maintainer, 2026-12-28 (FR-012): the automatic modes take no range's largest above 4096 × 2160 (`Mode::manual_only`); it stays
  in the list for a choice by hand. A size the device names has no limit.

- Taken by the agent in T030, open to correction: the Color range button names only the range, also with a standard chosen.
- Maintainer, 2026-12-28 (FR-013): Record's Color standard row is locked while a live uses the device ("In use by the live"),
  since a change there would change the live unseen. Its Color range row stays free: it is the recording's own.
- Taken by the agent in T032, open to correction: between two rates everything above half of the slower one is cut whole
  (FR-024 as written), which dulls the last treble (18 kHz about 5 dB down between 44.1 and 48 kHz); a longer filter would
  keep it, for more delay. At the same rate nothing is cut.

- Taken by the agent in T033, open to correction: without positions, 3 and 5 channels are taken as having no low-frequency one.
- Taken by the agent in T034, open to correction: a channel with no known place is left out when the layouts differ; mono in a
  surround output plays in the front pair only (it played in every speaker).
- Taken by the agent in T035, open to correction: a saved System or app that is unavailable keeps its track, silent, and its
  switch as saved; the volume and **Choose apps** leave the row, for the reason to fit.
- Maintainer, 2026-12-28 (FR-026), from `mockups/pipewire-title.html`: the panels show only the reason, **PipeWire required**, on
  System and the apps, without the title **Audio unavailable**, which stays in the toolbar's menu.
- Taken by the agent in T036, open to correction: the Record panel's Audio list now also follows inputs that come and go while
  it is open (Stream's did).

- Taken by the agent in T037, open to correction (FR-016 and contract rules 4 and 6 changed; the first ones failed the
  simulation): after a stall the page plays at 0.92 until the target is buffered, or jumps back once where the rate has no
  effect (iOS); the target goes down only when the last 30 s had data to spare for it.
- Taken by the agent in T038, open to correction (contract rules 8 to 10): a stop that ends in a slow viewer's skip or in a new
  load does not raise the target; a new load and a skip fill up to a raised target.

- Taken by the agent in T039, open to correction (contract, "Appending", rule 3): with nothing more than 1 s behind to remove, a
  full memory loads the live again at once.

- Taken by the agent in T041, open to correction: when the gateway does not answer and only one other router does, it is used
  without being asked its state.

- Taken by the agent in T042, open to correction (contract "Keeping"): this PC's own mapping answered with 718 is asked again
  every 60 s; a router with no IPv6 firewall service is not asked again; a renewal with no answer changes nothing on screen.

- Taken by the agent in T043, open to correction (contract "Keeping"): a new IPv4 searches for the router again, as Tailscale does; a
  live started with no IPv4 is told as no router and opens its port when there is one; an old opening not closed is tried again.

- Taken by the agent in T044, open to correction (contract "Lookup"): after a change of network during a live the lookup is made at
  once only while Access shows, else at the next showing or Copy link (constitution V); a failed lookup keeps the address known
  before; none is made when the router's own address is already a shared one.

- Maintainer, 2026-12-28 (FR-021, FR-030): the amber tag reads **VPN/CGNAT**, not **CGNAT**: a VPN gives the same sign, and the red
  **CGNAT** stays for the sure case.
- Taken by the agent in T045, open to correction: with the two addresses different, the IPv4 link keeps the router's; a refused
  IPv6 opening is still asked for every 60 s with the router's firewall off, since it may be turned on.

- Taken by the agent in T046, open to correction: while the panel is gone (it restarts), closing the window quits, since no
  icon would bring it back; a window already hidden stays so and the icon returns with the panel.
- Taken by the agent in T047, open to correction: a panel that comes within the 10 s ends the wait, also if it goes again; after
  the wait the window opens as by hand, Start in fullscreen included.

- Taken by the agent in T048, open to correction: PowerManagement joins the chain, since Xfce offers no other of its own that also
  stops its sleep; the portal is asked last, since its yes proves nothing.

- Taken by the agent in T049, open to correction: a portal whose backend failed (response 2) also leads to the next picker, as in
  Chromium; `pick_folder` answers "no picker" later instead of returning false, so the window never waits for the portal.

- Taken by the agent in T050, open to correction: a desktop with no portal at all is also told as having no global shortcuts.

- Maintainer, 2026-12-28: no other external port when the router's is taken (LIV-8): rare, left out, also of roadmap #10f. A new
  IPv4 on a router in secure mode may stay closed up to an hour (research R11, T043).

- Maintainer, 2026-12-28: T051a, before T052: the techniques approved only on earlier notes are compared again, our code
  against the sources. A sample of 21 claims of the last specs was checked that day: 20 hold; how Tailscale prefers the
  default gateway was confirmed only in part (it was not disproved). It found T041a.

- Maintainer, 2026-12-28 (T051b): what the comparison found goes here when it belongs to this spec, folded into its commits; the
  rest into a short spec right after this one (roadmap #10f).

- Maintainer, 2026-12-28: picking a program's file for its sound where the Linux portal has no file dialog (found in T049) goes to
  roadmap #10f.
- Taken by the agent in T051, open to correction: the new line is added under the estimated one, which stays, and is left out of the
  **Measured** display, which shows no estimate.

- Maintainer, 2026-12-28 (T052): the resampler's fault is fixed here though older; FR-010 holds from Windows 11 24H2 on, the limit told in the
  measurements and the pull request; Intel's live gets a limit for each frame, told as not tried.
- Taken by the agent in T052, open to correction: a reduced size is told also after a start from the panel when it is not the one the
  panel warned of; a screen that gives no picture for 4 s is opened the other way; the X11 hold's test runs in CI, which installs `xvfb`.
- Maintainer, 2026-12-28: OpenH264 stays though it passes FR-007's limit, as an exception written in FR-003 and FR-007; the pull request
  tells it.

- Maintainer, 2026-12-29: T053a through 16 bits, with the test's limit at 3; T053b's cause found and corrected in this spec.
- Taken by the agent in T053b, open to correction (contract rules 4, 11 and 12): a raised delay goes up another step when little is left ahead,
  before a stop; on an uneven network the page is a little further behind than before (Firefox about 0.25 s, simulated).

## Tools and scripts (moved 2026-12-29)

`scratch/` is local, not in git.

The scripts of T055, each alone: `scratch/f55/` (`lat.py 60 3`, `color.py`, `netrun.py 180`, `wide.py <lang> <theme> [watch]`, `locks.py`, `load50.py 50`,
`overload2.py 1`, `nvcam.py`, `ck14.py <live|rate|sound|tray>`, `auto.py`). They run the app from `target/sbs/`, which the firewall already allows.
The release build of this code is `E:/capturax-target/release/capturax.exe`. The hardware tests again: `scratch/t054-hw.sh` (2 minutes; it names
the capture tests' program, whose hash changes with the code).
The page in real browsers with no window and drawn delays, side by side: `bash scratch/t053b/bench/many.sh <name> <dist folder in scratch/t053b>
<chrome|firefox> <vary|harsh|steps> <seconds> <seed>...`; simulated as Chrome behaves: `node scratch/t053b/sim2.mjs`.
The Linux checks are repeated with `bash scratch/l53/go.sh <script>` (`LG=en TH=light` for the other look): `color`, `conv`, `net
branch-both-vary-180`, `texts`, `lock`, `picker`, `cgnat`, `nosound`, `vivid`, `panel2`, `kde`; `net` and `lat` first need the builds in
`/tmp/cx-l53/main` and `/tmp/cx-l53/branch` there.
The faults put back, one at a time: `scratch/t056-mut.py [name]`, in a git worktree at `E:/capturax-mut` (make it again; removed after T056).
The whole working tree there, tests and clippy, with uncommitted code: `scratch/t052/linall.sh`; faults put in: `scratch/t052/mut.sh`.
The shortcuts there, with uncommitted code, faults put in and the app against the real portal: `scratch/t050/linux.sh`.
The folder dialog there, with uncommitted code, repeated and with faults put in: `scratch/t049/linux.sh` (quick); the real programs: `scratch/t049/real.sh`.
The display hold there, with uncommitted code, repeated and with faults put in: `scratch/t048/linux.sh`.
The app on private buses there: `scratch/t047-app.sh` (four starts side by side, about 25 s; run it through `timeout`, output to
a file). Each leaves an `xdg-desktop-portal-kde` behind, with a KDE shortcuts window: end those by their process id.
Watch: with all 32 threads kept busy, two NVENC tests (ignored ones, GPU) once had no `Finished` in 10 s, in the first run after
the build; not again in 13 runs. One of the two had not been changed. Cause not known.
The build folders in `target/` were deleted on 2026-12-28 (disk full); the app's settings and logs are in `target/kept/`.
Disk D: is a hard disk that nearly stops after much writing (5 MB/s, a build held for 15 minutes on 2026-12-28): build on the SSD
with `CARGO_TARGET_DIR=E:/capturax-target` (11 GB, already built; delete it when the spec is merged).
Simulation of the delay: `node scratch/t037-sim.mjs`; against the earlier code: `node scratch/t037-old.mjs`.
The page in Chrome or Firefox with no window and late pieces: `bash scratch/t038n/run.sh <chrome|firefox> <steady|late|gap|short|reload> 22
<dist> <log>`, both paths absolute (`D:/...`); many at once make Firefox stall at its start. The same with a full memory: `scratch/k39n/run.sh`, `<steady|late|full|twice|other>`.
Tools: `scratch/t022/feed.py` (feeds OBS's camera), `alias.ps1` (a second entry, removable).
Checks: `scratch/k-check3.sh <name>` (Windows, whole, clippy on E: too; with `CARGO_TARGET_DIR` set, about 3 minutes), `scratch/k-linux.sh <log>` (Linux, committed code only); both can run side by side; one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`;
the app on the Linux PC with no sound: `scratch/t036-app.sh "<steps>"`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
