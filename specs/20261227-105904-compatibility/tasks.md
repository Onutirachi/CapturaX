# Tasks: Compatibility

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md),
[data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

Each code task ends with quickstart §1 green (logs in `scratch/`), then its own commit. Each fix's test
is written with it and run once without it: it must fail (FR-032), and the result line says so. No
existing test is removed or weakened. A task that touches Linux code is also built and tested on the
Linux PC over SSH. A new text comes with its Portuguese in `app/lang/pt-BR/LC_MESSAGES/capturax.po`,
both word for word from FR-030.

Phases follow the plan's steps, not one story each: US1's parts depend on each other, and texts come
with their step. `[P]` = other files than the open tasks around it, no dependency on them.
**Foreground** = opens a window, plays sound, captures the screen or changes a display setting: announce it
and wait for the maintainer's go. There are three such sessions: T006, T021 and T055.

Never stage `scratch/`.

## Phase 1: Setup

- [x] T001 Record the baseline in `specs/20261227-105904-compatibility/handoff.md`: number of tests of
  `cargo test --workspace` on Windows and on Linux, and of `npm --prefix viewer test`; the numbers never drop
- [x] T002 [P] Build `main` at `f1b4f1d` in a git worktree outside the repository's folder, on both PCs, and keep the
  binaries for the latency comparison (quickstart §2) and T006; note where they are in the handoff
- [x] T003 [P] Mockup in `mockups/` (ignored by git), both themes and languages, for the maintainer to choose: the
  "Video reduced to…" warning under Codec (Record) and Resolution (Stream), and **Color standard** beside **Color
  range** in the toolbar and in the Record panel. T013 and T030 wait for the choice; the rest does not

## Phase 2: The black first frame (plan step 1; US1, P1)

**Goal**: a recording or live starts with the picture (FR-009).
**Independent test**: the roadmap's test passes 50 of 50 runs, 8 at once; 50 of 50 real recordings.

- [x] T004 [US1] The test `fed_pictures_are_scaled_with_bars_and_follow_a_new_size` in `crates/capture/src/screen.rs`
  feeds real Direct3D 11 pictures from a device of its own (research R1), and checks the first frame; it must
  fail by chance under load before T005. Without a graphics card it is skipped, as today
- [x] T005 [US1] `open_fed` in `crates/capture/src/screen.rs` takes the capture's Direct3D 11 context and sets
  `gst.d3d11.device.handle` on its pipeline before it plays; `crates/platform/src/windows/gpu_capture.rs` gives its own
  context; caller in `app/src/services/screens.rs`. T004 then passes 50 of 50, 8 at once. If the system memory path
  still gives a black first frame, follow it to its cause: the fallbacks of T018 may use it
  Results: [measurements.md](measurements.md)
- [x] T006 [US1] **Foreground**, Windows: a script in `scratch/` makes 50 short recordings of a screen with the
  processors loaded and reads each first frame, with T002's build and with T005's (quickstart §3, 1 and 2); both
  counts in `specs/20261227-105904-compatibility/measurements.md`

**Checkpoint**: it is known whether the fault reached users, and it is gone.

## Phase 3: Encoders and their limits (plan step 2; US1, P1)

**Goal**: every usable hardware encoder is found, with its card, its limit and its rate held (FR-001, FR-003, FR-007).
**Independent test**: simulated registries (only low-power, a second card, two makers) give the right list.

- [x] T007 [US1] `Encoder.element` in `crates/record/src/encoders.rs` owns its name instead of `&'static str`; follow it
  in `crates/record/src/pipeline.rs`, `app/src/core/{mod,route}.rs`, `app/src/features/{live,recording}/logic.rs`. No
  change in behavior
- [x] T008 [US1] Candidates from the registry in `crates/record/src/encoders.rs`: type encoder, rank NONE and up, by the
  name pattern of today's families plus `lp` and device numbers (research R3). New fields `card` (LUID on Windows, render
  node on Linux; none for software or when not told) and `low_power`. Order: today's, then normal before low-power, then
  the lower device number; one per format. A VA encoder's maker comes from `/sys/class/drm/<node>/device/vendor`, read in
  `crates/platform/src/linux/`. `CAPTURAX_ENCODER` also takes `nvidia`, `amd` and `intel`. One log line per
  candidate: kept or left out and why, card, limit
- [x] T009 [US1] `limit` in `crates/record/src/encoders.rs`: the sink template's largest width and height, held under the
  table of ceilings per codec of research R2; tests with a template that says 8192 for all, one with no limit, and one
  that uses its longest side for both
- [x] T010 [US1] Peak and buffer per maker for a live in `crates/record/src/encoders.rs`, as research R5's table: peak
  and buffer within 1.5 times the bitrate together, 0.5 s as VA's buffer; a VA encoder with neither VBR nor CBR is left out, with its log
  line. Test: noise encoded at each live setting, with NVIDIA's, AMD's and x264's encoders where present: no 1 s window
  over 1.5 times

## Phase 4: Size and overload (plan step 3; US1, P1; needs phase 3)

**Goal**: any screen records and streams, reduced only when needed and never silently (FR-002, FR-002a, FR-008).
**Independent test**: 5120 × 1440 and 7680 × 2160 sources in every codec offered, 5 of 5 each (SC-001).

- [x] T011 [US1] Pure `fit(size, limit, live)` in the new `crates/record/src/fit.rs`: `size` when it fits, else one factor
  for both sides, rounded down to even; `live` adds at most 4096 px on the longest side and the area of 4096 × 2304. Table
  test: 5120 × 1440 and 7680 × 2160 → 4096 × 1152 in H.264, unchanged in a codec that takes them; for a live, 4096 ×
  2560 reduced, 3840 × 2160 kept, upright too
- [x] T012 [US1] Recording and live encode the fitted size: applied after the Resolution choice and again at Start with
  the source's size then, in `app/src/features/recording/logic.rs` and `app/src/features/live/logic.rs`. A window that
  grows later keeps the size chosen at the start, with bars. A saved Native choice is not changed. Log line: from and
  to. Pipeline test of SC-001 in `crates/record/tests/pipeline.rs`
- [x] T013 [US1] The warning, as chosen in T003, for as long as `fit` changes the size: under Codec in
  `app/ui/components/record-panel.slint` with `app/src/features/recording/logic/panel.rs`, under Resolution in
  `app/ui/components/stream-panel.slint` with `app/src/features/live/logic/panel.rs`; and the notice when started by the
  key, in `app/src/features/notices/logic.rs`. The size shown is the size made: one test compares both
- [x] T014 [US1] Overload: `crates/record/src/pipeline.rs` counts frames pushed and lost at the encoder (`appsrc`'s `in`
  and `dropped`); pure window of the last 10 s, told once when lost ÷ pushed is over 5 % in a full window, nothing in the
  first 10 s; notice in `app/src/features/notices/logic.rs` for a recording and a live; total in the log at the end.
  Tests: a short burst says nothing, a lasting one tells once, and the output goes on

**Checkpoint**: the wide screen, US1's outright failure, works.

## Phase 5: Two graphics cards and HDR (plan steps 4 and 5; US1, P1; needs phases 2 and 3)

**Goal**: the picture is right and no frame is lost with a screen on either card, HDR included (FR-004 to FR-006, FR-010).
**Independent test**: 60 s of a 1080p60 screen of each card with each card's encoder lose 0 frames (SC-002).

- [x] T015 [US1] `cards()` in the new `crates/platform/src/windows/cards.rs`: LUID, maker and name; every card is logged
  at start; `app/src/render/gpu.rs` logs the preview's
- [x] T016 [US1] The capture takes a card (LUID, or none for the default) in
  `crates/platform/src/windows/gpu_capture.rs`; `app/src/services/screens.rs` and
  `app/src/features/screen_source/io/sessions.rs` give it the encoder's, chosen in one place. Desktop duplication keeps
  the screen's own card; a session shared by a recording and a live keeps the card of the first. Both cards in the log
- [x] T017 [US1] An encoder that takes Direct3D 11 and not 12 gets `d3d12download` to `memory:D3D11Memory` in
  `crates/record/src/pipeline.rs` instead of a processor copy (FR-006); test on the caps agreed with AMD's encoder,
  skipped where there is none. Results: research R3, "As built (T017)"
- [x] T018 [US1] Each way of capture falls back to the other, once, in `app/src/services/screens.rs` (FR-005): duplication
  to Windows Graphics Capture and back; the first's error in the log; tests in both directions and with both failing
- [x] T019 [US1] HDR in the new `crates/platform/src/windows/hdr.rs` and in `gpu_capture.rs` (research R6): on an HDR screen
  only, FP16 frames and our shader to today's 8-bit picture: divide by the SDR white level, keep up to 75 % of white,
  compress the rest on the brightest channel; the pool is made again when HDR is switched. Before 24H2: duplication with
  `reinhard`. Pure curve tested: grays to 224 exact, white 240, rising to the end, hues kept. Log: HDR on or off, white level.
  Results: research R6, "As built (T019)"
- [x] T019a [US1] Tell of a capture held at about 60 (FR-005a): the hub says it of its session, the hold carries it
  (`app/src/features/screen_source/logic.rs`), the card under FPS in both panels and the notice; tests of each
- [x] T020 [P] [US1] The preview's surface picks `Bgra8Unorm` or `Rgba8Unorm` by name in `app/src/render/gpu.rs` instead of the
  first that is not sRGB; test with a list that starts with a 10-bit and an FP16 format
- [x] T021 [US1] **Foreground**, Windows, one session: quickstart §3, 3, with the capture on the encoder's card and on the
  screen's, and 4 (HDR on for a virtual screen); also the preview's window moved to the other card's screen.
  Keep the encoder's card only if it is better; HDR off after. Results in `measurements.md`, the choice in research R3
- [x] T021a [US1] AMD's encoder in `crates/record/src/encoders.rs`: `preset=balanced` instead of `quality`, for recordings
  and lives, if a hard picture keeps its quality (measured before; T021 lost frames in some runs). Numbers in
  `measurements.md`, the choice in research R3
- [x] T021b [US1] A window that leaves an HDR screen is not recorded dark: its screen is looked at with each picture, not only
  every 250 ms (`gpu_capture.rs`, `hdr.rs`); seen on a virtual HDR screen as in T021 (**foreground**, with the maintainer's go)

**Checkpoint**: US1 complete except its final checks.

## Phase 6: Other capture cards (plan step 6; US2, P1)

**Goal**: devices of the older interface and those that report ranges play (FR-011, FR-012, FR-015).
**Independent test**: a virtual camera of the older interface and a virtual device with a size range show a picture.

- [x] T022 [US2] Prove GStreamer's path for the older interface on Windows with "Camera (NVIDIA Broadcast)" and a softcam:
  listed once, picture, recording, live, sound pairing, In use and disconnected states. In the background, with no window,
  through the tests' and examples' tools of `crates/capture`; sound and window wait for T055. The four limits
  of research R7 go to `measurements.md`. If a check fails, stop and take FR-011's decision again with the maintainer
- [x] T023 [US2] One entry per device in `crates/capture/src/device.rs`: an older interface's entry is left out when a newer
  one has the same name and vendor and product numbers; by default it opens in its current format (`GetFormat`, FR-011); the saved device is found again by name when it moves from one
  interface to the other; its sound pairs by name (`crates/audio/src/pairing.rs`). Tests: same card in both, two equal cards,
  the move with its saved settings
- [x] T024 [P] [US2] `modes_from_caps` in `crates/capture/src/mode.rs` expands a size range: research R7's fixed list inside the
  range and on its step, plus the largest; tests with a stepped range, one with no listed size inside, and today's
  lists unchanged. Then `vivid` with HDMI inputs on the Linux PC: sizes listed, picture (quickstart §3, 8)
- [x] T025 [P] [US2] Threads (FR-015): up to 4 for the preview's conversion in `crates/capture/src/session.rs`, 0 (all) for the
  portal's in `crates/capture/src/screen.rs`. Measure `videobalance` at 2160p60 in `crates/record/src/pipeline.rs`: over 4 ms a
  frame, a table applied on several threads takes its place, with the same output bytes. Numbers in `measurements.md`

## Phase 7: Color (plan step 7; US2, P1; needs phase 6)

**Goal**: a wrong declaration can be corrected, and Auto does not jump (FR-013, FR-014).
**Independent test**: color bars within 3 of 255 in the preview, a screenshot, a recording and a live (SC-006).

- [x] T026 [US2] **Gate**: test in `crates/record/tests/pipeline.rs` that new color caps on the running `appsrc` change the
  picture from the next frame on and do not restart the encoder (research R8, not proven). If it fails, the change waits
  for the next recording or live, and FR-013 is updated before T029
- [x] T027 [US2] `color_standard` per device in `crates/settings/src/model.rs`: values `auto`, `bt601`, `bt709`; default `auto`; "an
  unknown value reads as it"; a file without it is valid
- [x] T028 [US2] The session's color choice carries range and standard (`crates/capture/src/session.rs`); the standard replaces
  the declared matrix in `matrix_for` (`crates/capture/src/frame.rs`), before any consumer reads it. Color bar tests with each
  standard through the preview and a still
- [x] T029 [US2] `set_input_color(matrix, range)` in `crates/record/src/pipeline.rs`, sent by
  `app/src/features/device_source/` to a running recording and live; color bar tests with each standard in a file and a
  live stream
- [x] T030 [US2] **Color standard**, as chosen in T003: `app/ui/components/toolbar.slint`,
  `app/ui/components/record-panel.slint`, `app/src/features/preview/{logic,ui}.rs`, `app/src/features/recording/logic/panel.rs` and
  `app/src/panels/source.rs`. **Auto**, **BT.601**, **BT.709**; one value shown in both places, independent of the range, saved,
  applied at once, locked wherever Color range is
- [x] T031 [US2] Range detector in `crates/capture/src/analysis.rs` and `session.rs`: `streak` 0 to 3; Full at 3 samplings in a
  row with 0.1 % under 16; one without evidence sets it to 0; a new device or mode, or frames back after **No signal**, sets it to
  0 and the range to the declared one. Tests: stray dark pixels, a real full range, a signal that changes

**Checkpoint**: US2 complete except its final checks.

## Phase 8: Resampler and channels (plan step 8; US5, P2)

**Goal**: surround and other rates sound right (FR-023, FR-024).
**Independent test**: a tone per channel and per rate meets SC-009.

- [X] T032 [US5] `Resampler` in `crates/audio/src/resample.rs`: Kaiser sinc, 24 taps × max(1, input rate ÷ output rate), 256 phases
  with linear interpolation. It replaces `interpolate` in `bridge.rs`, `follower.rs` and `sound.rs`; no memory taken on the
  audio thread. Tests between 44.1, 48, 96 and 192 kHz: 15 kHz varies by at most 0.5 dB, nothing not in the source above
  −60 dB, at most 0.3 ms of delay; `crates/audio/tests/drift.rs` still passes. Note its processor time in `measurements.md`
- [X] T033 [US5] Channel positions in `Format` (`crates/audio/src/resample.rs`), given by
  `crates/platform/src/windows/audio/format.rs` (`dwChannelMask`) and `crates/platform/src/linux/pipewire.rs`; the standard layout
  when there is none
- [X] T034 [US5] Matrix by position in the new `crates/audio/src/layout.rs`, in place of `ChannelMap`: center and surrounds at
  −3 dB, low frequency left out of stereo, divided by its largest row; the same layout passes unchanged; mono to the front left and
  right. Used by the preview (`bridge.rs`) and by recordings and lives (`follower.rs`,
  `app/src/features/inputs/io/tap.rs`). Tests: 5.1, 7.1 and four channels, each on its side, no clipped sample at full level

## Phase 9: Sound that is not available (plan step 9; US5, P2)

**Goal**: missing sound says why (FR-025, FR-026).
**Independent test**: an old build number and a PipeWire with no sound, both simulated, show the state and its reason.

- [X] T035 [P] [US5] `app_sound()` in `crates/platform/src/windows/audio/loopback.rs`: false under build 19041 (`RtlGetVersion`) or after
  an activation refused as not supported; true on Linux. System and apps disabled with the reason in
  `app/src/panels/audio.rs` and `app/ui/components/audio-list.slint`; a recording or live with a saved one goes on with the others
- [X] T036 [P] [US5] `NoSound(bool)` in `crates/platform/src/audio.rs` and `crates/platform/src/linux/pipewire.rs`: connected, first full
  list received, no input and no output; false as soon as one is listed. "Audio unavailable" / "PipeWire required" in the
  toolbar and panels through `app/src/services/audio.rs`, `app/src/features/preview_audio/logic/controller.rs` and
  `app/ui/texts.slint`, apart from "Waiting for PipeWire". Check on the Linux PC that a PC with no sound card, which has
  PipeWire's dummy output, does not show it (research R9)

**Checkpoint**: US5 complete except its final checks.

## Phase 10: Viewer page (plan step 10; US3, P2)

**Goal**: an uneven connection stops the page a few times at most, then plays (FR-016, FR-017).
**Independent test**: 3 minutes of simulated uneven network: at most 3 stops, none after the first minute (SC-007).

- [x] T037 [US3] Delay in `viewer/src/edge.ts`, every rule of [viewer-delay](contracts/viewer-delay.md) "Delay": target 0.3 to
  1.5 s, `stalledAt`, `quietSince`, thresholds that move with the target; tests of each line in
  `viewer/test/edge.test.js`, with the uneven 3 minutes and, on a steady network, the same actions as today's code look by look. Results: research R11, "As built (T037)"
- [x] T038 [US3] `viewer/src/player.ts` tells `edge.ts` what is a stall and what is not (first start, our seek, pause, hidden
  page, slow viewer's skip, new load) and keeps the target over a new load; the target shown in `viewer/src/debug.ts`. Results: research R11, "As built (T038)"
- [x] T039 [US3] Appending in `viewer/src/player.ts`, its decisions pure and tested: everything queued in one append up to 1 MB;
  `QuotaExceededError` removes what is more than 1 s behind and appends the same data again; a second refusal in a row, or any
  other error, loads again; 3 s kept behind. Rebuild and commit `viewer/dist`

## Phase 11: Router and links (plan step 11; US4, P2)

**Goal**: the port opens on the right router and stays open, or the link says it may not work (FR-018 to FR-022).
**Independent test**: every simulated router of [router](contracts/router.md) ends with the right tag and no opening left.

- [x] T040 [US4] `default_gateway()`, the IPv4 of the default route, in `crates/platform/src/net.rs`, `windows/net.rs` and
  `linux/net.rs`; tested on both PCs
- [x] T041 [US4] Search and choice in `crates/live/src/upnp.rs`, contract "Choice": sent twice, 300 ms apart, every answer within 2 s;
  order by gateway, connected with a public address, connected, other. New questions: connection state, who has the port,
  the IPv6 firewall's state. Tests in `crates/live/tests/upnp.rs`, two routers with the wrong one first
- [x] T041a [US4] A mapping refused with 402 is asked again without a lease, as with 725 (FR-019), in `crates/live/src/upnp.rs`;
  found by comparing with Tailscale's code. Tests in `crates/live/tests/upnp.rs`, with the two routers' own answers
- [x] T042 [US4] The keeper in `app/src/features/live/router.rs` as one loop, contract "Keeping" up to conflicts: search, ask and renew,
  each with its next time; a failure asked again every 60 s; 718 told apart as made, conflict or refused. Each opening
  recorded for the cleanup before its state is told. Tests in simulated time: third search, refused twice, 718 with each answer
- [x] T043 [US4] The openings follow a new IPv4, IPv6 or gateway within 60 s, in `app/src/features/live/router.rs` and `logic.rs`, from
  Access's 30 s gathering: only the kind that changed, the old one closed; nothing while there is no address. Tests: each change, an
  address gone and back, no opening left at the end
- [x] T044 [P] [US4] The lookup also when the router gave an address, once per showing and per live and never with a Public address
  set, in `app/src/features/access/{logic,io}.rs`; a failure changes nothing (FR-021; constitution V). An address looked up
  before the PC's network changed (`router::Addresses`, T043) is forgotten: today it is kept for the whole live
- [X] T045 [US4] Two new rows in `crates/live/src/links.rs` and `app/src/features/access/logic.rs`: IPv4 with both addresses public and
  different, amber **VPN/CGNAT**, Copy on, no card, after Port closed and before UPnP; IPv6 in a live with UPnP on, no opening and the
  firewall not known to be off, amber **No UPnP**, Copy on. Tooltips and the tags' kinds in
  `app/ui/components/stream-panel.slint`. Tests: addresses equal, different, unknown; UPnP off in the settings: no tag

## Phase 12: Linux desktops and the last texts (plan step 12; US6, P3)

**Goal**: missing desktop services have a fallback or a reason on screen (FR-029, FR-030, FR-031).
**Independent test**: a private session bus with each service missing (SC-010).

- [X] T046 [US6] `ksni` 0.3 → 0.4 in `Cargo.toml`; `crates/platform/src/linux/tray.rs` is made with no panel, tells when one comes or goes,
  and shows the icon whenever one appears. Results: research R10, "As built (T046)"
- [X] T047 [US6] Started with the system, the app waits up to 10 s for the panel before it opens its window instead, in
  `app/src/features/tray/logic.rs` and `app/src/features/window/logic.rs`; tests: panel at 5 s (no window), never (window at
  10 s), at 20 s (window, then icon); a start by hand does not wait. Results: research R10, "As built (T047)"
- [X] T048 [P] [US6] `crates/platform/src/linux/power.rs`: ScreenSaver, else GNOME SessionManager, else PowerManagement, else the portal; and always
  `XScreenSaverSuspend` on X11 (`x11rb` feature `screensaver`) and today's Wayland inhibitor. A failure moves on to the next;
  the end releases all. Tests with each service missing
- [X] T049 [P] [US6] `pick_folder` in `crates/platform/src/linux/files.rs`: the portal when its `FileChooser` answers `version`, then
  `zenity --file-selection --directory`, then `kdialog --getexistingdirectory`, else false ("No folder picker on this
  desktop"). A cancel opens no other picker; tests with stand-in programs
- [X] T050 [P] [US6] Hotkeys: `crates/platform/src/linux/hotkeys.rs` and `hotkeys/portal.rs` say whether the desktop has no
  `GlobalShortcuts`; the reason in `app/src/features/hotkeys/logic.rs` and `app/ui/components/settings-panel.slint`. Other causes keep
  today's text
- [X] T051 [P] [US6] The estimate's tooltip in the latency bubble, `app/ui/components/info-bubbles.slint` (FR-031)

**Checkpoint**: every requirement has its code and its tests.

## Phase 13: Final checks

- [X] T051a Techniques approved only on earlier notes: every row marked "correct" with [E] or [?] in the code structure's
  [research.md](../20261221-204822-code-structure/research.md) R6 (capture, then audio, then recording, then the rest), and the
  older specs with few sources (screenshot, preview extras). For each: open the other project's code or the system's
  documentation, compare it with **our code**, not with our notes, and check that the answers saved as test data are handled the way
  their source does. Written in `research.md` R13: source, what it does, ours, verdict. A difference goes to the maintainer,
  who decides where its fix belongs; nothing is fixed here without that
- [X] T051b The findings the maintainer took into this spec (REC-1, REC-2, AUD-1, AUD-2, CAP-1, SCR-1, SCR-2, LIV-1, LIV-2, LIV-4, LIV-5), each with a
  test; the rest is roadmap #10f. Results in `research.md` R13
- [X] T052 Review of the whole diff against `main` for correctness, against FR-001 to FR-032 and, for what was built after T051a,
  against its sources (AGENTS.md, "Solutions"); corrections folded into their
  commits. Results in `review.md`
- [x] T053 Linux half, by the agent over SSH: quickstart §1, §2 on a virtual camera and input, §3, 8 to 11, and Linux's part of 12 to
  14; cleanup as at the quickstart's end. Results in `measurements.md`: "The Linux half of the final checks"
- [x] T053a SC-006: BT.601 is 4 of 255 off in files and lives (limit 3): converted through 16 bits (maintainer). Results in `measurements.md`: "Corrected"
- [x] T053b SC-007: Chrome stops once or twice after the first minute: cause found and corrected here (maintainer). Results in `measurements.md`: "Corrected"
- [x] T054 Windows half without the maintainer: quickstart §1, with SC-001's 5 tries per codec and SC-004's 50 runs. Results in
  `measurements.md`: "The Windows half without the maintainer"
- [X] T055 **Foreground**, Windows, one session, the scripts ready before asking: quickstart §2 with the card and the sound on
  `Voicemeeter VAIO3 Input`, then §3, 2, 5 to 7 and 12 to 14. The part that needs the maintainer (color, the phone) comes together,
  at the start or at the end. Cleanup as at the quickstart's end
- [x] T056 `specs/20261227-105904-compatibility/measurements.md`: "Every requirement", what covers each one, and what was
  **not tried on real hardware** (FR-032, the quickstart's list)
- [ ] T057 [P] Docs: `AGENTS.md` status, `docs/roadmap.md` #10d, `docs/product.md` (Color standard) and `README.md` where a changed limit is
  described, and its table of link tags (amber **VPN/CGNAT**, **No UPnP** on the IPv6 link); T002's worktrees removed; `handoff.md` updated
- [ ] T058 With the maintainer's go: push, pull request (surround is quieter in stereo: say so), CI green, and `main`'s own run followed
  after the merge

## Dependencies

```text
T001–T003 → everything (T003 only for T013 and T030)
Phase 2 ─┐
Phase 3 ─┼→ Phase 5
         └→ Phase 4 (needs phase 3 only)
Phase 6 → Phase 7
Phases 8, 9, 10, 11, 12: independent of the others and of each other
All → Phase 13
```

Inside a phase, tasks go in order except those marked `[P]`. Several phases add texts to `capturax.po` and notices to
`app/src/features/notices/logic.rs`: one at a time there. T033 and T034 come after T032.

**Parallel, when it pays**: T002 with T003; T020 beside T015 to T019; T024 with T025; T035 with T036; T044 beside T040 to T043;
T048 to T051 together. Work that waits for the maintainer (T006, T021) does not stop phases 6 to 12.

## Implementation strategy

**First useful result (MVP)**: phases 2 to 4. Every screen records and streams, with its first picture and with its
warning. Then US1's cards and HDR, US2, and the P2 and P3 stories in the plan's order. One pull request, at the end.

| Story | Tasks |
|---|---|
| US1 Any screen and card | T004–T021b (20) |
| US2 Other capture cards, color | T022–T031 (10) |
| US3 Viewer page | T037–T039 (3) |
| US4 Router and links | T040–T045 (7) |
| US5 Sound | T032–T036 (5) |
| US6 Linux desktops | T046–T051 (6) |
| Setup and final checks | T001–T003, T051a–T058 (12) |
