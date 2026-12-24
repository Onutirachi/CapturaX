# Handoff: Code Structure

**Updated**: 2026-12-24 (T048 in progress: App shell, Device preview, Preview audio, Screenshot, Preview extras, Recording done) | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261221-204822-code-structure`

## State

Phases 1-3 (T001-T042) are built: plan steps 1 to 11 are done; T043, the coverage pass, T044, the scratch check, and T045, the SC-005 audit, too (phase 4 done). Twenty-one features live in
`app/src/features/` (`appearance`, `tray`, `power`, `notices`, `settings_panel`, `hotkeys`,
`screenshot`, `window`, `preview`, `bubbles`, `backdrop`, `view`, `preview_audio`, `inputs`,
`sounds`, `device_source`, `screen_source`, `source_tabs`, `recording`, `live`, `access`), each
with its logic, executor and interface where it has one; the shared services are in
`app/src/services/` (audio, apps, pipelines, cast, sources, screens), the panels' shared code in
`app/src/panels/`. The quit is one router step (T041). `App` (`app/src/app.rs`, 585 lines, no
`app/src/app/` folder) is the router: the queue and the facts, the features with their executors,
the window, its video thread, the shared services, the single-instance handle, the start sequence
and the router's own work (`Msg::Shell`: show the window, let it go, write the settings). `UserEvent`
and `Msg::Legacy` are gone; `app/src/ui.rs` keeps the Slint bridge and generic helpers. The
boundary test's `APP_FIELDS` is the final list, each field with its reason (SC-003). Earlier
sessions and the decisions of T010-T041: [handoff-history.md](handoff-history.md).

## Test count per step (Windows; never drops)

| Step | Passed | Ignored |
|---|---|---|
| Baseline `8a2fa9d` | 1191 | 11 |
| 1 hygiene (T002-T005) | 1193 | 11 |
| 2 core, router, boundary (T006-T009) | 1207 | 11 |
| 3 leaf features (T010-T014) | 1234 | 11 |
| 4 hotkeys, screenshot (T016-T017) | 1254 | 11 |
| 5 window (T018) | 1279 | 11 |
| 6 preview (T019) | 1297 | 11 |
| 6 bubbles (T020) | 1307 | 11 |
| 6 backdrop (T021) | 1311 | 11 |
| 6 view (T022) | 1320 | 11 |
| 6 router tests (T023) | 1323 | 11 |
| 7 audio service (T025) | 1324 | 11 |
| 7 preview audio (T026) | 1344 | 11 |
| 7 inputs (T027) | 1356 | 11 |
| 7 event sounds (T028) | 1365 | 11 |
| 8 hubs to services (T029) | 1365 | 11 |
| 8 device source (T030) | 1378 | 11 |
| 8 screen source (T031) | 1395 | 11 |
| 8 source tabs (T032) | 1411 | 11 |
| 8 router tests (T033) | 1414 | 11 |
| 9 shared panel code (T035) | 1414 | 11 |
| 9 recording, first commit (T036) | 1424 | 11 |
| 9 recording, Record panel (T036) | 1431 | 11 |
| 10 one pipeline shape (T037) | 1433 | 11 |
| 10 live, first commit (T038) | 1448 | 11 |
| 10 live, Stream panel (T038) | 1454 | 11 |
| 10 live, pipelines and taps (T038 3a) | 1460 | 11 |
| 10 live, the view reads its sources (T038 3b-1) | 1462 | 11 |
| 10 live, the release on the features (T038 3b-2) | 1463 | 11 |
| 10 live, the holds on the features (T038 3b-3, part 1) | 1466 | 11 |
| 10 live, the choice in the consumers (T038 3b-3, part 2) | 1475 | 11 |
| 10 live, View in preview in the view (T038 4a) | 1476 | 11 |
| 10 live, Starting… and the pending changes (T038 4b) | 1481 | 11 |
| 10 live, the stats lines by their wakes (T038 4c) | 1484 | 11 |
| 10 live, the empty token's tab (T038 4d) | 1485 | 11 |
| 10 access (T039) | 1495 | 11 |
| 11 quit as a router step (T041) | 1496 | 11 |
| 11 the inputs straight to their features (T042, 1) | 1497 | 11 |
| 11 power and screenshot read the facts (T042, 2) | 1500 | 11 |
| 11 what follows the preview, recording, live routed (T042, 3) | 1501 | 11 |
| 11 panels' view, app watcher, notice buttons (T042, 4) | 1509 | 11 |
| 11 test video to the view, `App` the router (T042, 5) | 1510 | 11 |
| 12 coverage pass (T043) | 1512 | 11 |
| 12 scratch check (T044, no code committed) | 1512 | 11 |
| 12 SC-005 audit (T045) | 1512 | 11 |

Linux after steps 3, 4, 6, 7, 8 and 10: handoff history (T024: 1304 passed, 10 ignored, and a run with
the card: tray hide and show, a recording with View in preview and Back to preview; step 7: 1346
passed, 10 ignored, and a run with the card: the event sounds, the output-only session, a
recording with the card's input, System and an app track, a preview input switch while it
records; step 8: 1395 passed, 10 ignored, and runs with the card: the card shared and on its own
for a recording and a live, missing and back; the portal's picker, cancel, saved token, the system
stopping each sharing; the Screen or window tab's restore, Change, take and hand back, close;
steps 9 and 10 (T040): 1476 passed, 10 ignored, and runs with the card: a live and a recording of
the card, Apply to another size and to the portal's screen, View in preview across an Apply, the
stats lines, Access with the real router and the fake IGD, the settings' Streaming rows and the
port's lock, the empty token's tab, "Starting…" while the picker is open, a recording of a window).
Linux not checked after step 5 alone (covered by the step 6 run). No app run on Windows for T026
to T042 (as T018: build, clippy and tests per step; the Linux runs covered them up to T040, the
regression pass, T046-T053, covers T041 and T042).

## Done in the last session (2026-12-24)

- T045 (SC-005 audit): [handoff-history.md](handoff-history.md), "step 12, SC-005 audit".
- T046: `main` at `8a2fa9d` (worktree `~/Projetos/CapturaX-main`) and the branch at `b21ab80`
  built on the Linux PC with one target folder; the binaries in `~/capx/sbs/main/` and
  `~/capx/sbs/branch/`, each run with its own `capturax.toml` written from `~/capx/sbs/base.toml`.
  Kept for T048 and T049. [measurements.md](measurements.md).
- T047, §3.2 on Linux, four 10-minute runs (main, branch, main, branch): pass. Frames, gaps,
  chunks, drops and the viewer's stream the same in all four; one figure 0.1 ms past the bound
  (b1's p95 of the per-second `ready_ms` max) taken as noise; the live's repeated frames (the
  portal giving no new screen frame) come in bursts at random moments in both builds. Table:
  [measurements.md](measurements.md). Scripts `~/capx/sbs/t047.sh` (`DUR`, arguments
  `label:main|branch`) and `t047-an.sh`; the live of the portal starts with the saved token
  (`~/capx/sbs/token`, carried from run to run), no picker.

## Decisions

- The maintainer (2026-12-21): #10b is the structure only; the faults in our own code go to #10c,
  the other-PC problems to #10d (written in the roadmap with their decisions).
- The maintainer (2026-12-22): spec and plan approved; glass-to-glass latency kept on both
  systems (SC-002); the regression pass is complete on both systems (SC-001); one screen-on
  request on Windows instead of two is accepted (research R9). The card is on the Linux PC now:
  Linux half first, then the card moves once to Windows.
- The maintainer (2026-12-22): the uncommitted `docs/roadmap.md` changes (UI review decisions,
  #19) are not part of this spec: never stage them here; they are committed with the UI review.
- The agent: order #10b → #10c → #10d → #10e; `QUIT_LIMIT` stays two values; device and screen
  hubs stay executor-side services (R1); behavior, faults included, stays as on `main` (FR-001).
- The agent (T042): the router's own work is `Msg::Shell` (`ShowWindow`, `WindowGone`,
  `FlushSettings`), done by `App::drain`, never by a feature. Raw inputs that need a hub to read
  them come as `Msg::Session { number, event }` (a device session) and `Msg::Cast { serial, event }`
  (a portal session) and become the feature's event in `features::Bound::handle` (the cast's
  `Handed` wrapper is gone). The tray's menu tells notes (`WindowAsked`, `QuitAsked`,
  `TrayRecordPicked`, `TrayLivePicked`); the platform's `tray::TrayEvent` and `apps::App` are in
  the boundary test's data list. Presentation is the settings panel's (`Command::Present`).
- The agent (T042): the power has its own 1 s wake (`power::logic::CHECK`) and reads what shows
  from the facts, the window's state read in `Bound::handle`; the screenshot reads the facts, knows
  `--test-video` from its construction, and asks a running pipeline's still through its executor
  (`Event::OutputAsked`). The window picked in this run is read by the source tabs from the
  recording's and the live's facts (the `*WindowPicked` notes are gone); a picked window's app name
  is filled in `Bound::handle`; the preview audio's `VideoChosen` gets the hidden device in its
  `Input`. The panels' view is read by the source tabs' executor and told (`Note::PanelsViewed`);
  the recording runs the app watcher (both panels' lists, `Note::AppsChanged`); Escape over a sheet
  is the window's (`Note::SheetEscaped`); a notice's button is the notices' `Event::Action`, its
  `Show` done by their executor, the rest told as `Note::NoticeActed` and routed to its feature;
  the Record panel's tabs lock while recording in the source tabs' logic. The test video is the
  view's (`Event::TestVideo`, closed at its `Exiting`, where `App` closed it). Every message from
  the proxy moves Slint's clock to now before its drain, as the old handling did. The router's
  `drain` and `Features::next_wake`/`quit_ready` are used only by its tests (`App` drains itself for
  `Shell`): marked so, with the reason, instead of the module-wide `dead_code` allowance.
- The agent (T042), accepted differences (FR-001 behavior kept): the inputs, the sheets' Escape and
  the notices' buttons reach their features as queued messages in the same drain (before: at once,
  nested); the power's tick comes last among the ticks; on a hide the power checks before the
  preview hears `WindowHidden` (before: after); "window hidden in the tray" is logged by the
  window's logic; the second's monitor check and the bubbles' second are two proxy messages; the
  extra redraw after `LiveShown` is gone (the footer redraws); the watcher's remembered apps are
  saved through the router's `Save` (saved only when changed, as before).

## Open questions

- None.

## T048 progress (Linux regression pass, agent part)

- Done, every step the same as `main` or as expected: **App shell**, **Device preview**, **Preview extras**,
  **Preview audio** and **Screenshot** ([measurements.md](measurements.md), "Regression pass"). One finding, the
  same on `main`, so not a regression: `chmod 000` on the card's node shows "Nenhum dispositivo",
  not the blocked state (tell the maintainer at the end of T048, with where it belongs). Noted, the
  same on `main`: while the card is unbound, the Virtual Cam's Auto row reads `Auto (ezcap…)`
  (before: `Auto (none)`); mention it with the other finding.
- Method: the branch build with its own settings; the device a virtual camera (`/dev/video10`)
  showing a still picture (`~/capx/t048/still.sh`, `still_on`), so screenshots repeat; visual
  steps run on both builds and compared pixel by pixel (only the panel's clock and the latency
  figure differ); the card "unplugged" by unbinding its USB device 4-3 (alone on its
  controller). Helpers in `~/capx/t048/lib.sh` (`run b|m`, `quit`, `win` and `setgeo` through
  KWin, `snap`, `kq`, `dlgok`); scripts `a1.sh`-`a6.sh` (App shell), `d1.sh`-`d5.sh` (Device
  preview), `pa1.sh`-`pa3.sh` (Preview audio), `ss1.sh`, `ss10.sh`, `ss14.sh`-`ss16.sh`
  (Screenshot; 13 by hand), `pe1.sh`-`pe4.sh` (Preview extras), `cmp.sh <prefix>` (b vs m screenshots,
  6 % fuzz). **Recording**: done, every check the same as `main`
  ([measurements.md](measurements.md), "Recording"); scripts `rlib.sh` (helpers: `setup`, `fresh`,
  `files`, `probe`, `reckey`, `sink`, `notif`), `r1.sh`-`r11.sh`, `bands.py` (tone level per track).
  Noted, the same on `main` (mention with the other findings): on Linux a closed window ends the
  recording as "Compartilhamento encerrado" (the portal does not tell it from a stopped sharing),
  a minimized window keeps sending frames (no "Janela minimizada"), and a monitor turned off (DPMS)
  gives black frames with no "missing" notice (KWin keeps the screen). KDE's picker (`r8.sh`):
  the window `org.freedesktop.impl.portal.desktop.kde` at 591,134; the screen's card 960,365, the
  first window's 777,640; KDE's sharing indicator is the Breeze-red (`#DA4453`) dot in the tray
  (its x moves; `r8.sh`'s `dot`), its menu's Finalizar 37 px right and at y 1011. At 640 × 360
  (window 100,100): dock Record 696,361, the panel's Fonte 140,224, Áudio 140,271, Qualidade
  140,319, its close 705,166 (`r11.sh`). Record panel coordinates (window 100,157 1720 × 720):
  dock Record 1776,560 (Live 1776,614); panel 580,270 800 × 540; Fonte 654,356, Áudio 654,404,
  Qualidade 670,452, Start 1294,752; Dispositivos 855,345, Tela ou janela 967,345 (its card 930,447);
  rows: card 940,397, Virtual Cam 940,461; Áudio: System apps 1068,450, System slider 1106–1200 at
  450, Adicionar dispositivo 905,506 with System alone (its list: card's input 1008,461, Concluir
  1266,749); Quality: Mode/Resolution 1180,417, FPS 1180,475, Codec 1215,534, Automático 1294,595,
  Mbps field 1100,595. A bottom-left in-app notice's button 561,827 ("Mostrar"), "Escolher fonte"
  415,833; KDE's notification button 1198,962; REC bubble 1712,835, its settings button 1734,780
  (glide up from the bubble). Tray menu by D-Bus (`r3.sh` `layout`, `menu <label>`). The SSH shell is
  fish: send scripts with `'bash -s' <<'EOF'`. Pitfalls: the preview button toggles, so check the state first (`pe2.sh`'s `hide`/`show`
  read the last `preview state` line); a KWin `setgeo` sometimes misses (rerun the shot); `top` needs
  `LC_ALL=C` (comma decimals); no `bc` there.
  More pitfalls: a virtual camera loaded while the app runs is not seen as plugged (use the
  card's unbind); keep the ssh timeout above the script's length (a cut run can leave the card
  unbound: check `/sys/bus/usb/drivers/usb/4-3`); the second start's "already open" kdialog must
  be OK'd (`dlgok`): killing it makes the app try zenity and wait. `lib.sh`'s moves are relative
  to `/tmp/capx.pos`: start a script's clicks with `home` (a wrong saved position misses by the
  difference). A KDE key change reaches the app only from System Settings (the portal's signal),
  not from kglobalaccel's D-Bus.
- Sound without a person: a tone on the PC's HDMI output (`alsa_output.pci-0000_01_00.1.hdmi-stereo`)
  reaches the card's input; the app plays on a null sink `capx-test` recorded with `pw-record`
  and marks (`an2.py` levels per step). `pw-record` follows the system default even with a
  target: read an output move from `pactl list sink-inputs` (the app's stream has
  `media-role:game`). Never pick the HDMI output as the app's output (feedback into the card).
  Screen coordinates (window at 100,157, 1720×720): toolbar selects Device 490,232, Mode 800,232,
  Range 1115,232, Audio 1425,232 (show it first: glide to 960,300 then 960,200); volume button
  144,559 (click mutes, wheel 5 points a notch); settings 144,613 (glide over 144,560 first). The
  Device menu: card 298, Virtual Cam 348 while showing; while hidden the short list has Virtual Cam
  288, card 340. Card mode 1280×720 row 700,684; range Completa 1012,331. Bulb 144,507 (slider
  204-345 at y 506); right dock preview button 1776,452; latency bubble 1736,834 (its pin 1715,780);
  Settings › Preview: Restaurar 1262,586; a "conectado" notice's Abrir 510,835. Right dock's camera 1776,506
  (glide over the top first); settings categories x 662, y 356 + 48 per row (Pastas 500,
  Atalhos 548); Pastas' Alterar 1127,357, Abrir 1227,357, Restaurar 1297,357; a bottom-left
  notice's first button 352,835.
- Left for the end of the Linux pass: sleep and wake with the preview (`rtcwake`), both builds.
- For T049 from these six specs: only the picture and sound themselves (Preview audio: the
  sound by ear, no clicks, the delay feel; Screenshot: the outline flash and the capture sound,
  the paste in Discord or WhatsApp Web; Preview extras: the glow's smoothness by eye with a game,
  the C920's light off within 1 s of Hide, the bubbles' grab and closed hands; Recording: a file
  played with sound in VLC, the system player and a browser).

## Next step

T048 continues with **Direct link** ("Network", "Manual acceptance") and **Hardening**
("Manual") (quickstart §4), the same way, on the branch
build (`~/capx/sbs/branch/`, its own `capturax.toml`), results in `measurements.md` ("same as
`main`" or the difference; a difference is checked on `main`'s build, `~/capx/sbs/main/`, before it
is called a regression); then sleep and wake. Collect the
steps that need a person (picture, sound, tray, the C920 unplug; the C920 is not on the Linux PC
now) for T049, the maintainer's sitting, announced before it starts. Then the card moves once to
Windows (T050) for T051-T053. The Linux clone is at `b21ab80` (send a new bundle if the branch
moves; fetch from a detached HEAD, since `main` is a local branch there too).
