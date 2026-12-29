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
