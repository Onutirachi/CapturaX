# Measurements: Code Structure

The regression pass (SC-001) and the measurements (SC-002), per system: `main` at `8a2fa9d` and the
branch built side by side, the same settings file copied into each (quickstart §3).

## Linux (CachyOS, KDE Plasma Wayland, RTX 3050, the card in the PC)

### Builds (T046)

- 2026-12-24: `main` at `8a2fa9d` in a worktree (`~/Projetos/CapturaX-main`) and the branch at
  `b21ab80` (`~/Projetos/CapturaX`), `cargo build --release -p capturax` one after the other with
  the same target folder (the dependencies built once; each workspace crate built for each path),
  2 min 8 s and 2 min 9 s, no warning. The binaries copied to `~/capx/sbs/main/` and
  `~/capx/sbs/branch/`, each run with its own `capturax.toml` copied from one base file
  (`~/capx/sbs/base.toml`, the settings of the earlier Linux runs: the card at 1920x1080@60,
  presentation Lowest latency, the recording of the preview's device with System and the card's
  input, the live's source the portal screen).

### Recording and live with the preview, unattended (T047, §3.2)

2026-12-24, 00:38 to 01:20, in the order m1 (`main`), b1 (branch), m2 (`main`), b2 (branch), each
10 min: the preview on the card (1920x1080@60, Lowest latency), a recording of the card (the
preview's session, NVENC H.264 12 Mbps, System and the card's input), a live of the portal screen
(the saved token, no picker; NVENC H.264 1080p60 6 Mbps) and one headless viewer
(`~/capx/viewer.sh`, the events stream and `live.mp4`, from 20 s after the start to 22 s before the
end), `--stats`. Started and stopped by the Record and Live keys (`ydotool`). Scripts:
`~/capx/sbs/t047.sh` and `t047-an.sh`; the stats in `~/capx/sbs/out/` (the files were deleted
after the analysis). The preview's figures are from t = 30 s to the end minus 5 s (sc001-stats).

| | m1 | b1 | m2 | b2 |
|---|---|---|---|---|
| Preview `ready_ms` median / p95 of the max / max | 0.90 / 1.2 / 4.3 | 0.90 / 1.4 / 3.6 | 0.90 / 1.1 / 1.6 | 0.90 / 1.1 / 1.5 |
| Preview `lat_ms` median, received = presented, repl | 10.1, 34982, 0 | 10.1, 34982, 0 | 10.1, 34982, 0 | 10.1, 34982, 0 |
| Recorder pushed / repeated / tap drops / queue max | 36007 / 4 / 0 / 0 | 36007 / 5 / 0 / 0 | 36007 / 5 / 0 / 0 | 36006 / 4 / 0 / 0 |
| Recording file: frames, gaps over 1.5 frames, max gap | 36059, 0, 16.7 ms | 36060, 0, 16.7 ms | 36060, 0, 16.7 ms | 36061, 0, 16.7 ms |
| Live pushed / tap drops / skips / chunks | 36012 / 0 / 0 / 6001 | 36012 / 0 / 0 / 6001 | 36013 / 0 / 0 / 6001 | 36012 / 0 / 0 / 6000 |
| Live repeated (no new screen frame) | 11 | 1172 | 750 | 59 |
| Viewer: frames, gaps, chunks, bytes | 34698, 0, 5783, 61.7 MB | 34698, 0, 5783, 61.6 MB | 34698, 0, 5783, 61.5 MB | 34698, 0, 5783, 61.2 MB |
| Warnings and errors in the log | none (the known `sctk_adwaita` button line only) | same | same | same |

Every recording: H.264 and 3 AAC tracks, a plain MP4. Result: **pass**. Every count the criterion
names (frames, gaps, chunks, drops, `ready_ms`) is the same in all four runs or within the spread
of the two `main` runs (`ready_ms` max: 3.6 and 1.5 between `main`'s 4.3 and 1.6), except b1's
p95 of the per-second max, 1.4 ms against `main`'s 1.2 and 1.1 (1.3 with the spread added again):
0.1 ms past the bound, its median and its max inside, and b2 at 1.1. Taken as noise, not a
regression; the glass-to-glass clips (T049) measure the same path again.

The live's repeated frames differ, and they are not a drop count: a repeat is a frame the live
sends again because the portal gave no new screen frame in time; the pushed count and what the
viewer received are the same. They come in bursts at random moments in both builds: m2 in its
first minute (104, 96, 81 … per 5 s), b1 in its last 80 s (from t = 8:40, up to 123 per 5 s), the
others a few at the start and one now and then. The preview, the card's recording and the
system's journal show nothing at those moments. Read as the screen source's (KWin's screen cast
pacing), not the build's; the screen sharing is not code this spec moved apart from its executor.

### Regression pass, agent part (T048, §4)

2026-12-24, on the branch build (`~/capx/sbs/branch/`, `b21ab80`; the later commits are docs) with
its own `capturax.toml` from the base file, the device a virtual camera (`/dev/video10`,
v4l2loopback) showing a still picture so that screenshots repeat. Driven over SSH with `ydotool`,
KWin scripts (the window's geometry and state), D-Bus (the tray item and its menu) and
`spectacle`. Where a step is visual, the same script ran on `main`'s build and the screenshots
were compared pixel by pixel (6 % fuzz, the box of the differences). Scripts and screenshots:
`~/capx/t048/` (`lib.sh`, `a1.sh` to `a6.sh`, `out/`).

#### App shell ("Manual acceptance")

| # | Result |
|---|---|
| 1 | Window in 0.65 s, Portuguese (the system's) and dark (the system's) |
| 2 | Moved by the title bar; double click maximizes and restores; dragged from maximized it restores under the pointer; each edge and corner stops at 640 × 360 |
| 3 | F11 and the dock's button enter and leave fullscreen; with the device menu open, Esc closes the menu (still fullscreen), the next leaves fullscreen, the third does nothing (app running) |
| 4 | Controls hide between 1 and 2.6 s after the pointer leaves and come back at the top; with a toolbar control focused by the keyboard (after Esc on its menu) they stay. Same as `main` (both cases measured on both builds) |
| 5 | 640 × 360, 799 × 519 and 800 × 520 with the controls shown: same as `main` (screenshots) |
| 6 | Windows only (T052/T053) |
| 7 | English and Portuguese, light, dark, Automatic following the system's BreezeLight and BreezeDark, the open language and theme menus: same as `main` (screenshots) |
| 8 | Start in fullscreen switched on in the panel, closed by the window's button: saved next to the executable, restart in fullscreen |
| 9 | The folder copied elsewhere: the copied settings used |
| 10 | Read-only folder: notice "Configurações em outra pasta … /home/clandini/.config/capturax"; a change made there is kept after a restart (`~/.config/capturax/capturax.toml`, removed after the test) |
| 11 | Garbage settings: starts with the defaults, notice "Configurações danificadas", `capturax.toml.damaged-<n>` kept |
| 12 | Start fullscreen on: fullscreen; `--windowed`: windowed; off with `--fullscreen`: fullscreen |
| 13 | Keep in tray: the close button hides (process alive); the tray item's Activate shows the window; a second start while hidden shows it (and the "already open" message, OK'd); the menu's Open shows it, Quit quits. Same as `main` |
| 14 | Start with the system writes `~/.config/autostart/capturax.desktop` (`Exec=… --autostart`); started from that line with the tray on: only the tray item; tray off: the window; the entry deleted: the panel's switch reads off. Same as `main`. The sign-out itself not done: the session runs the same line |
| 15 | Second start while open: the "already open" message (kdialog), the process ends at OK, the window stays. Same as `main` |
| 16 | 150 %: same as `main` (screenshots); moving between monitors of different scale not checkable (one monitor) |
| 17 | Not checkable (one monitor) |
| 18 | Tab 16 times from the video: focus ring and tooltips on each control, same as `main` (screenshots) |

Screenshots of the 35 visual stops differ from `main` only in the panel's clock and the latency
bubble's figure.

#### Device preview ("First checks", "Manual acceptance")

The card's input is the Linux PC's own HDMI output (no PS5 on this PC). "Unplugging" the card is
its USB device (4-3, alone on the card's controller) unbound and bound again in software; the
C920 is not on this PC. Scripts `d1.sh` to `d5.sh`; every step ran on both builds.

| Step | Result |
|---|---|
| First checks 1 | `--list-devices` output identical to `main`'s (the card's automatic and listed modes, the virtual camera, the audio inputs, outputs and pairing) |
| First checks 2 | No `[preview]` table: the card opens in 1920x1080@60; toolbar same as `main` |
| First checks 3 | `--stats`: `[source]` NV12, `limited(auto)` then `full(auto)`; `[loop]` lines |
| US1 | Restart: same device and mode. Range Auto → Full → Limited → back to Auto (`full(auto)`), each applied at once (`[source]` line) |
| US2 | Device and mode menus same as `main` (screenshots: Automatic with resolved modes, Modes largest first, no screens). Mode switch to 1280x720@60: first frame 398 ms (`main` 399); to the virtual camera 8 ms (`main` 4); back to the card in its own 1280x720 (404 ms). With the device menu open the card leaves and comes back in the list within 3 s, with the "desconectado"/"conectado · Abrir" notices; same as `main` |
| US3 | The latency bubble's hover buttons, its display menu (Medida, Medida + estimada, Total); Total kept after a restart ("~43 ms no total"); same as `main` |
| US4 no devices | "Nenhum dispositivo" in the video and the menu; the card bound again opens by itself (first frame 402 ms); same as `main` |
| US4 blocked | `chmod 000` on the card's node: "Nenhum dispositivo", not the blocked state; **the same on `main`** (the node is not listed at all once it cannot be opened). Not a regression; noted for the maintainer |
| US4 in use | `gst-launch-1.0 v4l2src` holding the card: "Em uso" with Tentar novamente; after it quits, Tentar novamente plays (first frame 528 ms; `main` 444) |
| US4 unplug while playing | "desconectado · Aguardando reconexão"; bound again: first frame 437 ms after the bind, same mode (1920x1080@60) |
| US4 notices | Window focused: in-app balloons "desconectado", "conectado · Abrir"; a quick unbind and bind gives one balloon with the latest message; another app focused, minimized, hidden in the tray: system notifications (D-Bus `Notify`: the same texts, the `open`/"Abrir" action on "conectado"); the balloon's Abrir opens the card; its × and a click on it close it; the system notification's Abrir shows the window and opens the card. Same as `main` |
| US4 placement | Each corner picked in General › Posição das notificações moves the balloon at once, under the toolbar at the top, in the bubble row at the bottom right; same at 640 × 360. Same as `main` (screenshots) |
| US4 settings notices | Covered by App shell 10 and 11 |
| US5 | Seguir o monitor: `[present] mode=fifo-follow`, `rep` > 0; back to Menor latência: `mode=mailbox`; no reopening. The G-SYNC cursor is Windows (T053) |
| 6 | Hidden in the tray the device is released (only the camera's writer holds it), shown again it reopens; minimize and restore: frames continue. Same as `main`. Sleep and wake: at the end of the Linux pass |
| 7 | Windows only |
| 8 | Two identical devices (two virtual cameras with one name): "Same Cam" and "Same Cam (2)", on both builds |
| 1080p120 with the PS5 at 60 Hz | Not checkable here (no PS5 on the Linux PC) |

#### Preview audio ("States and closing", "Acceptance")

The card's audio input carries a 440 Hz tone played on the PC's HDMI output (the card's input);
the app plays on a null sink `capx-test`, recorded with `pw-record` and cut into steps by marks
(level per 20 ms window); where the output moves, the app's stream is read from `pactl`
(`pw-record` itself follows the system default, so its recording does not show a move). Scripts
`pa1.sh` (states), `pa2.sh` (acceptance), `pa3.sh` (closes); `an.py`, `an2.py` (levels). States
and acceptance ran on both builds; every log line, sound step and screenshot the same as `main`
(the screenshots differ only in the panel's clock, the FPS bubble and the card's own live
picture of this screen).

| Step | Result |
|---|---|
| No paired audio (EN, PT) | Virtual Cam with Auto: `Auto (none)` / `Auto (nenhum)`, menu card `No paired audio` / `Choose an input` (`Sem áudio pareado` / `Escolha uma entrada`), silent; the card's input picked: Playing 196–197 ms after the pick, sound in the recording |
| Disconnected (EN, PT) | the card's input on the Virtual Cam, the card's USB device unbound: `Disconnected` tag, card `Device disconnected` / `Waiting to reconnect` (`Desconectado`, `Aguardando reconexão`), the row marked; silence; bound again: Playing 131–135 ms after the input returned, sound back. While unbound the Auto row reads `Auto (ezcap…)` though it read `Auto (none)` before: the same on `main` |
| Output fallback (EN, PT) | `capx-test` chosen, its module unloaded: card `CapturaX-Test` / `Using the system default` (`Usando a saída padrão`), the row marked `Disconnected`, the sound on the default output; loaded again: back on `capx-test`, the row unmarked |
| Blocked, In use, Failed | Windows only (T051-T053) |
| US1.1 | The card opens with Auto: Playing 121 ms after its video session, on the chosen output, no choice made |
| US1.3 | Mode 1080p60 → 720p60 → 1080p60, range Full, Limited, Auto, the Device and Audio menus, the settings panel with Light and Português, then Automatic for both: `video session N on the same device keeps the audio session`, no silent 20 ms window in the recording, `[audio] gap_ms=0.0` every second (8 ms once, at the start) |
| US1.4 | Card → Virtual Cam → card: the old session closes (3–4 ms) before the new plays, sound back after one 20 ms window; hidden in the tray (keep in tray): the audio closes with the video (35 ms); tray Activate: plays again; tray menu Quit: `closed 1–2 ms into the quit` |
| US2 | Mute: silent at once, unmute: the same level; the wheel: −8 notches 100 → 60, to 0 silent, +8 to 40; the button shows the muted speaker at Mudo/Muted and at 0 %; volume 40 and muted kept after a restart, unmuted at the same level |
| US3.1, 3.2 | The menu lists Auto (naming the pair or none), every input, No audio, the outputs, the current marked; the Virtual Cam keeps its own input (the card's), the card its Auto |
| US3.3 | System default picked: on the default (onboard) output; the default switched to `capx-test`, back, and again: the app's stream follows each time (`pactl`), no reopening |
| US3.4 | `capx-test` as the saved output at start plays there (the states run); missing: as Output fallback |
| US4.5 | Settings: General, Appearance, Preview, Folders, Hotkeys, Streaming, About: no Audio category |
| Closing | 101 closes in a row with sound, branch build, English and Portuguese alternating: 90 by switching the card and the Virtual Cam (`closed in` 1 ms ×68, 2 ×10, 3 ×8, 4 ×4), 11 by the close button (`closed 1–2 ms into the quit`); no `did not close`, every session reached Playing, no hang, `pactl` answers |

#### Screenshot ("Manual checks")

The device the virtual camera's still picture, so every 1080p file is the same bytes: the 16 files
of each build share one MD5 (`d74cc306…`), the branch's and `main`'s alike. The capture sound
recorded from the null sink `capx-test` chosen as the app's output. Scripts `ss1.sh` (1, 2, 4–10),
`ss10.sh` (10 alone), `ss14.sh`, `ss15.sh`, `ss16.sh`; 13 driven by hand over SSH. Every step ran
on both builds: log lines the same but for the times, screenshots differ only in the panel's clock,
the system notification's timing and the moving test video.

| # | Result |
|---|---|
| 1 | Window focused: capture sound (−16.4 dBFS peak), the outline drawn in a print right after the key, "Captura de tela salva" with Mostrar; 1920×1080 file (taken +2–16 ms, rgb 66–69 ms, png 2 ms); pasted in Dolphin: the same pixels as the file. Same as `main` |
| 2 | kcalc focused over the window: system notification "Captura de tela salva", kcalc keeps the focus; minimized: the same, no flash. Same as `main` |
| 3 | Windows only (T053) |
| 4 | Held 2 s: one screenshot. Same as `main` |
| 5 | 6 presses (ydotool, ≈ 70 ms apart): 6 written in order, ` (2)`, ` (3)` in one second; the limit of 4 waiting not reached at this pace, on both builds |
| 6 | 700 × 420 with the toolbar, docks and bubbles, then fullscreen: both files the same bytes as the others (no interface, no outline). Same as `main` |
| 7 | Test video 3840x2160@30: notice 341 ms after the key (taken +29, rgb 264 ms; `main` 325 ms, taken +12, rgb 265 ms) |
| 8 | Card unbound ("desconectado" state): the key gives `not taken (NoImage)`, no sound, no notice; the dock's button dimmed with its tooltip, a click does nothing. Same as `main` |
| 9 | Closed to the tray: `not taken (NoImage)`, no notification. Same as `main` |
| 10 | Output `capx-test` (not the default): sound −16.4 dBFS with the preview muted and at 5 %; the Virtual Cam's audio "none": output-only session, −21.5 dBFS peak (the same on `main`). Exclusive is Windows only |
| 11, 12 | Wayland: the keys are the desktop's (13) |
| 13 | KDE binding and desktop entry removed: the start writes the hidden entry and KDE asks for the 5 keys; OK → `screenshot on Ctrl+Shift+F8`, the key with kcalc focused saves and kcalc keeps the focus; Hotkeys row with the desktop's keys, no Clear or Reset; a click on the key opens System Settings › Shortcuts on CapturaX; Ctrl+Shift+F7 added and F8 unchecked there, Apply → the app logs `screenshot on Ctrl+Shift+F7`, F8 does nothing, F7 saves; row and dock tooltip follow. Restart: no question, F7 kept. `main`'s build from its folder: "desktop entry … now names this program", `Exec` its path, F7 works; the branch again: `Exec` back. Row and tooltip the same as `main`'s. A key set with kglobalaccel's D-Bus alone does not reach the app (no portal signal; the test's own method, not a finding). The binding restored to Ctrl+Shift+F8 |
| 14 | Pastas › Alterar: KDE's "Selecionar pasta" in the current folder; a vfat image on `/mnt/capxusb` picked: stored as `/mnt/capxusb`, Restaurar shown; Abrir opens Dolphin there; two in one second: `…` and `… (2)`; Mostrar on the notice opens Dolphin with the newest selected; Restaurar: `default`. Same as `main` |
| 15 | Drive unmounted: "sem permissão"; mount point removed: "pasta não encontrada" (`cannot make /mnt/capxusb`); read-only: "sem permissão"; each "Copiada para a área de transferência" with Configurações, which opens the panel on Pastas. Same as `main` |
| 16 | English light and Portuguese dark: the saved and failure notices, the dock's tooltip, the Folders and Hotkeys rows. Same as `main` (screenshots) |

#### Preview extras ("Manual checks")

The virtual camera's still picture (a blue-to-orange gradient) for the light, the bubbles and the
layouts; the card (the PC's own screen, a 440 Hz tone on its input, the app on `capx-test` at volume
60) for hiding the preview. Scripts `pe1.sh` (1, 1a, 2, 4, 6, 12–14, 16, 17), `pe2.sh` (5, 7–10),
`pe3.sh` (2, 3, 11), `pe4.sh` (15), `cmp.sh` (the pixel compare). Every step ran on both builds; the
glow is read as the mean colour of a patch of each bar. Script outputs (glow colours, saved settings,
what holds the device, log lines, sound per step) are the same on both builds; the 92 screenshots
differ only in the panel's clock, the FPS bubble's figure (which moves the bubbles beside it by its
width), the card's live picture of this screen and hover fades caught at another moment.

| # | Result |
|---|---|
| 1 | Bulb clicked at 1720 × 720: the bars take the picture's side colours (glow L 186,145,91 from 13,14,18), orange chip; resting on it opens the popover after 300 ms, no tooltip |
| 1a | Slider 100 → 50 → wheel −3 (35) → 0 (no glow) ; off, then the slider moved: on again at 70; restart: 70 kept; Tab ×6 focuses the bulb, ←×2 60, →×3 75, Space off and on, 75 saved |
| 2 | Shadow "With ambient light": shown with the light, gone when the bulb turns it off. Scene changes (`pe3`, a 12 s loop of three two-colour scenes): the glow settles within 0.4–0.8 s of the first screenshot showing the new scene (`main` 0.5 s); the glow updates 54–60 times a second on both |
| 3 | White frames at 4.5, 5.5, 6.5, 7.5 s of the bright scene: the glow's luminance in that scene stays within 105–119 of a median 109 (`main` 108–120 of 108), a trace of at most ~10 levels; the dark scene keeps a dark glow (41,44,92 / 93,43,47), never off |
| 4 | 1200 × 700, 1720 × 400: the glow follows the bars in the first screenshot; fullscreen 16:9: no bars, no glow; the virtual camera at 1440 × 1080: glow at the sides |
| 5 | Card unbound: no glow in the "desconectado" state; the bulb still toggles; hidden: no glow; the light kept after restarts (1a) |
| 6 | Dark and light, Theme and Black backgrounds, watermark on: glow under the watermark and the shadow; same as `main` (screenshots) |
| 7 | Hidden: "Preview oculto" with its icon, no bubbles; the card released at once (`fuser`: nothing) and read by another program (`gst-launch v4l2src`, exit 0); sound silent; the screenshot button dimmed with its tooltip, a click and the key take nothing (`not taken (NoImage)`, no notice, as the screenshot spec's FR-008 says) |
| 8 | Shown: same device and mode, first frame 443–530 ms, the sound back at the same level. While hidden the toolbar names the hidden device, range reads "Auto" alone; the Virtual Cam, then the card, 1280 × 720 and Completa picked: nothing opened; shown: the card in 1280 × 720 with Completa (484 ms). Hidden with the Virtual Cam picked, the card unbound and bound: "conectado · Abrir"; Abrir shows the preview with the card (394 ms) |
| 9 | Hidden: the unbind and bind give their notices ("desconectado", "reconectado"), nothing opens; closed to the tray and Activate: still hidden, nothing held; restart: still hidden, the card not held |
| 10 | Show and hide 120 ms apart on the card: `Hidden -> Opening -> Hidden`, no first frame, nothing held. No device (Virtual Cam removed, card unbound): "Nenhum dispositivo", the button dimmed, a click does nothing |
| 11 | 30 s each: hidden CPU 0.00–0.03 %, GPU 0 %; no source CPU 0.00–0.03 %, GPU 0–0.6 % (playing the still picture: 9.5–9.7 % CPU, 3 % GPU) |
| 12 | Latency bubble hovered: pin and settings buttons; pinned; controls hidden: only the latency bubble, packed in its corner |
| 13 | Dragged to the top left: the corner glows, an orange slot; dropped: saved `top-left = ["latency"]`; mode dragged before source: `["mode", "source", …]`; both kept after the restart |
| 14 | Press without moving: nothing; Alt+Tab mid-drag: the drag cancelled, order unchanged |
| 15 | A bubble in every corner at 640 × 360, 800 × 520, 1280 × 720 and fullscreen, dark Portuguese and light English; the settings panel over them; a device notice in each corner: no overlap; same as `main` (screenshots) |
| 16 | Restaurar: all at the bottom right in today's order, only recording and live pinned |
| 17 | English and Portuguese: Hide preview/Ocultar preview, Show preview, Preview hidden/Preview oculto, Pin, Unpin, Info bubbles/Bolhas de informação, Reset/Restaurar on screen; "Ambient light" and "Ambient light intensity" in `capturax.po`, unchanged since `main` |

One log difference, not a behaviour: when the current device comes back, "session N: opening" and
the "Reconnected" notice share a millisecond and are written in the other order (the notices as
queued messages, T042's accepted differences); "window hidden in the tray" likewise.

#### Recording ("Manual checks")

The card (the PC's own screen) as the preview, the app on `capx-test`, a test folder per build
(`~/capx/t048/rec-b`, `rec-m`). Scripts `rlib.sh` (helpers), `r1.sh` (1), `r2.sh` (2, window shown),
`r3.sh` (2 in the tray, unwritable folder, no source; 16), `r4.sh` (15, 14, 3), `r5.sh` (4), `r6.sh`
(9–11, with `bands.py`), `r7.sh` (12), `r8.sh` (6, 8), `r9.sh` (7, 13), `r10.sh` (17), `r11.sh` (18). Every step ran on both builds; the screenshots differ only in
the panel's clock and the card's live picture of this screen (seen through the panels); the script
outputs (saved settings, files, tracks, levels, log lines, sounds) are the same but for times and
sizes.

| # | Result |
|---|---|
| 1 | First time (no recording settings): Fonte › Dispositivos, the card checked with **Preview**; Áudio: Mix and System only. Adicionar dispositivo lists the onboard input and the card's; the card's added as track 3, saved, kept after a restart and after picking the Virtual Cam and the card again. Same as `main` |
| 2 | Start from the panel: the panel closes, the start sound (−15.6 dBFS) 0.3 s after the click; REC bubble with time and size, the dock's button red with a stop beside it, Mode and Range locked "Em uso pela gravação"; the panel meanwhile: footer dot, time, size, stop, everything locked; the bubble's menu Tempo, Tamanho, Tempo e tamanho, Só REC. Record key: stop sound, finished 15–30 ms after the key, plain MP4 copied in 89–214 ms, no other file; "Gravação salva … Mostrar"; Mostrar opens Dolphin on the file (`FileManager1.ShowItems`). The 60 s files: H.264 1920 × 1080 60 fps, tracks Mix, System, the card's input titled, decode with no error, seek to 30 s. In the tray: the key records and stops without showing the window, the tray icon changes while recording, system notifications "Gravação salva"; folder made read-only: "Gravação não iniciada: Pasta sem permissão de escrita" with Configurações, which opens Settings › Pastas with Gravações lit until the pointer passes; no source (card unbound, no Virtual Cam): "Nenhuma fonte para gravar · Escolher fonte", which opens the panel on Dispositivos; no sound for either refusal. Same as `main` (one `main` run's Mostrar click missed, the script's: on the rerun it opens Dolphin) |
| 3 | 10 `kill -9` 15–43 s after the start, per build: every file decodes with no error, lost 0.27–0.72 s (`main` 0.27–0.93 s) |
| 4 | Levels image fullscreen in mpv on the HDMI: preview 0 → 0, 255 → 253/255/255, 16 → 14/16.8/15.3; the file within 3 levels of the preview; the branch and `main` within 0.4 of each other |
| 5, 6a | Windows only (T051–T053) |
| 6 | Firefox (1200 × 760, a moving clock) picked in KDE's picker, recorded 28 s: covered by CapturaX, raised, resized to 800 × 500, minimized, restored, closed. The file 1200 × 760 60 fps: the whole window while covered, the resized one filling the frame, decode with no error; the close ends the recording as "the sharing stopped" ("Gravação salva … Compartilhamento encerrado"): the portal does not tell a closed window from a stopped sharing. KWin keeps sending a minimized window's frames (the clock runs on in the file), so no "Janela minimizada" on Linux. Same as `main` (`r8.sh`) |
| 7, 13 | One 10-minute run per build (`r9.sh`): the portal's screen (saved token, no picker), 1080p60, automatic (`nvh264enc` 12000 kbps, "≈ 5.6 GB por hora"), mpv playing `gta25.mkv` fullscreen with its sound into the card; the monitor off (`kscreen-doctor --dpms off`) at 300 s and on 20 s later. Branch: 35 968 frames in 599.47 s (100.0 %), no gap over 1.5 frames, 981.6 MB = 5.89 GB per hour (+5.2 % on the estimate); `main`: 35 978 in 599.63 s, no gap, 981.1 MB, 5.89 GB per hour. While the monitor is off KWin keeps the screen and sends black frames (19.7 s of black in both files, ending as it comes back); no "missing" and no notice, as Windows' DDC standby in the recording's acceptance: the source's picture, not ours. Decode with no error. Same as `main` |
| 8 | No token: Escolher opens the picker; the screen picked and recorded (5 s); the Record key again: no picker; KDE's indicator › Finalizar: the recording ends, saved, "Compartilhamento encerrado"; after a restart the Record key records with no picker (the saved token). Same as `main` (`r8.sh`) |
| 9, 10 | Tones: an app (gst-launch, 1 kHz) in System, paplay 3 kHz on the HDMI into the card, mpv 5 kHz as its own track, pw-play 7.3 kHz, paplay and pw-play excluded. Tracks Mix, System, the card, the onboard input, mpv, each titled; System has 1 kHz (−11 dB) and the rest ≥ 89 dB below, the card's track only 3 kHz, mpv's only 5 kHz, Mix all three, the input noise below −108 dB. Choose apps: gst-launch on, mpv **Faixa própria** disabled, paplay and pw-play off. Same as `main` (levels within 0.1 dB) |
| 11 | System's slider clicked to 26 % while recording: the file's 1 kHz drops 11.7 dB at 0.10 s after the click's mark (`main` the same); delete and Add device do nothing while recording |
| 12 | Virtual Cam (not in the preview): Mode menu (Automático, Modos) and Range open; the card: Mode and Range locked "Em uso no preview"; Codec H.264 and HEVC, NVIDIA; Bitrate 8: "≈ 3.8 GB por hora" (12: 5.6); the portal's screen (saved token): Resolution Nativa (1080p), 720p; FPS Nativo, 120, 60, 30. Same as `main` (the toolbar's Mode menu after closing the panel did not open from the script on either build) |
| 14 | `CAPTURAX_ENCODER=software`: Codec lists only H.264 Software; the card at 1920 × 1080 30 fps: `x264enc` 8000 kbps, 901 frames in 30.05 s. Same as `main` |
| 15 | Windows only: where the desktop owns the keys (KDE's portal) a key runs one action (hotkeys `registered`); the Recording screenshot set to the Screenshot's key: one picture per press, recording or not, the same on `main` |
| 16 | Tray menu Abrir, Gravar, Ao vivo, Sair; Gravar shows the window with the panel; while recording Parar gravação, which stops it with the window minimized (no taskbar badge on Linux). Same as `main` |
| 17 | The folder on a 1.3 GB FAT loop image (`r10.sh`): with 941 MB free the Record key is refused, "Menos de 1 GB livre em /mnt/capxdisk · Configurações", no file; with 1.36 GB free it records the card (12 Mbps) and another file then leaves 60 MB: 47 s in, `filesink` "No space left", "recording: failed: the disk is full", the file kept as recorded (no room for the plain copy), "Gravação salva: … · Disco cheio · Mostrar"; the file plays to its last whole fragment (only the cut one at the end fails to decode). Same as `main` |
| 18 | 640 × 360, dark Portuguese and light English (`r11.sh`, the steps of the recording's `lnx/small.sh`, its dock click moved to the Record button's place now): the compact panel's Fonte (both tabs), Áudio (scrolled), Adicionar dispositivo, Adicionar app, Apps no áudio do sistema, Qualidade (scrolled), the REC bubble, the panel while recording (footer time, size, stop), the saved notice; every text translated (Devices, Screen or window, Track, Source, Volume, Mix, All sources together, Add device, Add app, Apps in system audio, Color range, Automatic, "≈ 5.6 GB per hour", Recording saved, Show). Branch against `main` pixel by pixel: 18 of 24 identical, the rest differ only in the recording's size, the file name's time and the live picture (≤ 276 pixels). Same as `main` |

#### Direct link ("Network", "Manual acceptance")

The card as the live's source (the PC's own screen), the app on `capx-test`, UPnP off unless said.
Scripts `llib.sh` (helpers on top of `rlib.sh`), `l1.sh` (US1, Access), `l2.sh` (Network), `l3.sh`
(US4, US5), `l4.sh` (server probe), `l5.sh` (sleep), `l6.sh` (the live screenshot). Viewers: `curl`
(`~/capx/viewer.sh`) and the page in headless Chrome on the same PC (`~/capx/us2.mjs`); the fake router
`~/capx/fakeigd.py`; `hold_port` and `probe` from the direct link's examples. Every step ran on both
builds; the screenshots differ only in the clock and the live picture of this screen, the outputs
and the log lines but for times.

| Step | Result |
|---|---|
| US1, first opening | Fonte with the card checked (**Preview**), Áudio System and the card's input, Qualidade 1920 × 1080 and 60 with the Preview tag, 6 Mbps automatic, "≈ 6.1 Mbps/espectador"; Acesso the STUN address, no tag (UPnP off) |
| US1, Go live | first key chunk 0.26 s after the click; the bubble `AO VIVO · <eye> 2` with a `curl` viewer and the page (plays in 0.33–0.34 s) |
| US1, Stop and back | the port closed at once; the page "ended", then playing again by itself after the next Go live (0.21 s to the first chunk), not reloaded by the script |
| Password, viewer limit | typed in Acesso (password, limit 1), saved at once; a wrong and an empty password 401, the right one 200; a second viewer `403 {"full":true}` while the first plays (H.264 1920 × 1080 and AAC); the password not in the log |
| Network: the fake router | Acesso its address with the green **UPnP**; Go live maps 8787, Stop deletes it (`openings = []`); killed while live: the opening stays in the file and the next start removes it ("1 opening(s) left by an earlier run", `cleaned port 8787`); Sair from the tray while live: deleted, the app exits |
| Network: no router, UPnP off, public address | no answer: STUN's address with the amber **Sem UPnP**; UPnP off: no tag, the router asked nothing; Copy puts `http://<STUN IPv4>:8787` in the clipboard, with a public address `http://teste.example.org:8787` |
| Network: port held (`hold_port`) | Acesso red **Porta fechada** and "Porta 8787 indisponível." with Configurações, Copy off; Go live refused (no server), the notice with Configurações, which opens Transmissão with Porta lit |
| Network: IPv6 | a made-up global address on the card: **IPv4 · IPv6 · Rede local** offered |
| US4, dots and Apply | System off: a dot on Áudio and Aplicar; on again: none; System off and 720p: dots on Áudio and Qualidade, kept after the panel is closed and opened; Aplicar: `plan 1280x720@60 … 4000 kb/s, 1 audio source(s)`, the dots and the button gone; back to native and System: `plan 1920x1080@60 … 2 audio source(s)`; the page followed both Applies without a reload |
| US4, the port locked | Configurações › Transmissão during the live: the port grayed with the padlock; 9000 typed: nothing, 8787 kept |
| US5, the Live key, the tray | the window closed to the tray: the Live key starts the live (no window), again stops it, the port free; tray menu Abrir, Gravar, Ao vivo, Sair; with a live and a recording Parar gravação and Parar transmissão; each stops alone, the other going on |
| US5, the live screenshot | its action invoked through kglobalaccel (no key on KDE by default): "Live does not run" without a live and after it; during the live one 1920 × 1080 PNG per press, the window minimized too (the system's notice), three quick presses three numbered PNGs |
| Server probe (SC-008) | 3 runs from the LAN address and one over `::1`: only refusals, the answers the same line by line on both builds; the settings file, `/api/status` and the app's open files unchanged; the viewer played through (68 s) |
| Sleep (edge case) | suspend to RAM for 20 s (`rtcwake`) during a live: at the wake "the PC slept", the notice "Transmissão encerrada" (Sleep), the port free; the preview back; the Live key then starts a new live |

#### Hardening ("Manual")

Scripts `h1.sh` (1, 4), `h2.sh` (3), `h3.sh` (5). 2 (the window's pointer) is Windows only.

| # | Result |
|---|---|
| 1 | The simulated card (the Virtual Cam, its writer stopped 10 s): preview `no frame for 3.1 s after frames flowed`, **No signal**, then **Disconnected** while v4l2loopback refuses the open and Playing again at the next list read after the writer is back (as in the hardening's own run); while recording: "missing: NoSignal", "back", the file 24.56 s for the whole recording, decodes with no error. Same as `main`; the branch's log line adds "; the last frame holds" |
| 3 | KDE's requested inhibitions, read 8 s after each change: preview "CapturaX: preview"; hidden none; a live with the preview hidden "CapturaX: live"; stopped none; a recording "CapturaX: recording"; stopped none; shown "CapturaX: preview"; the app quit none. Same as `main`. KDE lists an inhibition only once it has lasted about 5 s (checks after 3 s read none on both builds) |
| 4 | A 40 s recording with System (a 1 kHz tone) and mpv on its own track: no `cut` line; tracks Mix, System, mpv, the card's input; decodes with no error. Same as `main` |
| 5 | Firefox picked and recorded, then closed: the Record key opens the picker once; the screen picked there records (1920 × 1080), and the next Record uses it with no picker. Same as `main` |

### Maintainer sitting (T049, §3.1 and what needs eyes or ears)

2026-12-25, the maintainer at the Linux PC, the agent driving the app over SSH (`~/capx/t049/`).

#### Glass-to-glass latency (§3.1, SC-002)

The PS5 showing `flash.html` through the card at 1920x1080@60 (NV12), each build fullscreen (F11)
with `--stats`, presentation Lowest latency, the pointer off the video; one 25 s clip per build at
240 fps (Galaxy S23 FE), `main` then the branch, analyzed with `--fps 240`
([summary.md](measurements/summary.md), samples in
[video-samples.csv](measurements/video-samples.csv)).

| Build | n | Median | p95 | Min | Max |
|---|---|---|---|---|---|
| `main` | 20 | 30.5 | 33.1 | 25.5 | 34.1 |
| branch | 23 | **29.9** | 33.3 | 25.1 | 34.0 |

**Pass**: the branch's median is 0.6 ms below `main`'s (the bound: at most 2 ms above). Both as the
device preview's Linux run L4 (30.1 / 34.4). The `--stats` of the same runs, from 15 s (after
F11) for 190 s each: `ready_ms` median 0.8 and p95 of the per-second max 0.9 on both, `lat_ms`
median 9.9 on both, every frame received presented (`main` 11396, the branch 11453, no
replacement), the GPU at P0 throughout ([raw/t049/](measurements/raw/t049/)).

#### Picture, sound, tray, C920 (the branch build)

| Spec | Check | Result |
|---|---|---|
| Preview audio | the PS5's sound by ear on the onboard analog output (a speaker plugged in for the sitting) | clean, no clicks, the delay natural. A hiss on the speaker stays the same with the app's stream muted in the mixer: the analog cable's, not ours |
| Preview extras | the ambient light at 100 % with a game | smooth, follows the picture |
| Preview extras | the bubbles: open hand on hover, closed while dragged, dropped in another corner and back | as expected |
| Preview extras | the C920's light at Hide | off at once (`Playing -> Hidden`, the device released) and back at Show (first frame in 0.4 s) |
| Screenshot | Ctrl+Shift+F8: the outline flash, the capture sound, a paste in Discord or WhatsApp Web | as expected, the paste shows the picture |
| Recording | a 20 s recording of the card (1080p60, 1202 frames, three AAC tracks) in VLC 3.0.24 (installed for the check), Haruna (KDE's player) and Firefox | plays with sound in all three. Haruna goes on to the folder's other files (its own playlist of the folder) |
| Direct link | the page in Firefox on that PC, sound after the speaker; the phone on Wi-Fi and Windows' browser through `http://192.168.0.30:8787/` | plays with sound everywhere. Other devices reached it only after a ufw rule for 8787/tcp (CachyOS's ufw denies incoming; left in place at the maintainer's request; the Configure firewall action of #13 covers Linux) |
| Tray | the icon during a live, then during a recording (Keep in tray on) | each state shown |
| Device preview | the C920 plugged in (notice "Conectado"), picked, unplugged and plugged back | `Disconnected`, then `Playing` 0.3 s after the replug |

During the live the System track was turned off with Apply (Firefox's sound on the same output would
otherwise come back through it).

## Windows (Windows 11, RTX 5070 Ti)

### Builds (T051)

- 2026-12-25: `main` at `8a2fa9d` in a worktree (`D:\Arquivos\Projetos\CapturaX-main`) and the
  branch at `5148898`, `cargo build --release -p capturax` one after the other with one target
  folder apart from the daily one (`target\sbs-build`), 3 min 34 s and 2 min 29 s, no warning. The
  binaries copied to `target\sbs\main\` and `target\sbs\branch\`, each run with its own
  `capturax.toml` copied from one base file (`target\t051\base.toml`: the maintainer's settings with
  the card's preview shown at 1920x1080@60, presentation Lowest latency, the recording of the card in
  H.264 with System and the card's HDMI input, the live of the AOC screen at 60 fps, no password, no
  UPnP, Keep in tray off). The §3.2 script: `target\t051\t051.ps1`; its analysis runs on the CachyOS
  PC (`target\t051\analyze.sh`, T047's).

### Recording and live with the preview, unattended (T051, §3.2)

2026-12-25, 19:40 to 20:22, in the order m1 (`main`), b1 (branch), m2 (`main`), b2 (branch), each
10 min, as T047: the preview on the card (1920x1080@60, Lowest latency), a recording of the card
(NVENC H.264 12 Mbps, System and the card's input), a live of the AOC screen (NVENC H.264 1080p60
6 Mbps) and one headless viewer (`curl`, the events stream and `live.mp4`), `--stats`. The PS5 played
a 30 min video (it ended during m2). Script: `target\t051\t051.ps1 -Seconds 600 m1:main b1:branch
m2:main b2:branch` (`-Seconds` must be named, else it takes the first run's label). The stats and
logs are in `target\t051\out\` and `~/capx/sbs/win/`; the videos were deleted after the analysis.

| | m1 | b1 | m2 | b2 |
|---|---|---|---|---|
| Preview `ready_ms` median / p95 of the max / max | 0.80 / 1.2 / 1.5 | 0.80 / 1.2 / 1.4 | 0.80 / 1.3 / 1.6 | 0.70 / 1.2 / 1.7 |
| Preview `lat_ms` median, received / presented, repl | 2.0, 35028 / 35027, 0 | 2.0, 34851 / 34850, 0 | 2.0, 35030 / 35029, 0 | 2.0, 35031 / 35030, 0 |
| Preview lines counted (one per second) | 584 | 581 | 584 | 584 |
| Preview audio: gaps, drops, mean wait | 0, 0, 10.9 ms | 0, 0, 11.0 ms | 0, 0, 11.1 ms | 0, 0, 11.0 ms |
| Recorder pushed / repeated / tap drops / queue max | 36007 / 40 / 0 / 0 | 36005 / 40 / 0 / 0 | 36006 / 40 / 0 / 1 | 36005 / 39 / 0 / 0 |
| Recording file: frames, gaps over 1.5 frames, max gap | 36025, 0, 16.7 ms | 36016, 0, 16.7 ms | 36014, 0, 16.7 ms | 36008, 0, 16.7 ms |
| Live pushed / tap drops / skips / chunks | 35714 / 0 / 0 / 5951 | 35714 / 0 / 0 / 5951 | 35713 / 0 / 0 / 5951 | 35713 / 0 / 0 / 5951 |
| Live repeated (no new screen frame) | 23949 | 21895 | 29990 | 33877 |
| Viewer: frames, gaps, chunks, bytes | 34686, 0, 5781, 302 MB | 34734, 0, 5789, 165 MB | 34740, 0, 5790, 324 MB | 34740, 0, 5790, 260 MB |
| Warnings and errors in the log | none | none | none | none |

Every recording: H.264 and 3 AAC tracks, a plain MP4. Result: **pass**. The counts are the same or
within a few frames, and `ready_ms` within 0.1 ms of `main`'s two runs.

- b1's 3 lines fewer are its start: the first log line came about 2 s after the process started, and
  the next 1 s later (22 ms in m1). The lines are one per second with no jump in every run. Not seen
  in b2; read as the first run of a new binary on this PC, not proven.
- The live's repeated frames and the viewer's bytes follow what the AOC screen showed (a still screen
  gives no new frame), not the build: m2 and b2, mostly still, are at about 286 of 300 per 5 s.

### Regression pass, agent part (T052, §4)

2026-12-25, `main` (`8a2fa9d`) and the branch (`b21ab80`; the later commits are docs) from
`target\sbs\`, each with its own `capturax.toml` from `target\t051\base.toml`, the card with the PS5
as the device. Every step ran on both builds with the same script (Python driving Win32: mouse,
keys, window, screenshots compared pixel by pixel). Scripts and logs: `target\t052\` (`lib.py`,
`go.sh`, `out\*.log`); the screenshots, recordings and sound files were deleted after the analysis,
since they showed the maintainer's desktop.

Result: **pass**. No step behaves differently from `main`; "same" below means the same on both
builds. What was not done is listed under each spec.

#### Command line

`--list-devices` and `--help`: same, apart from the log's times.

#### App shell ("Manual acceptance")

| # | Result (same on both) |
|---|---|
| 1 | Window in 1.1 to 1.2 s (one start at 1.69 s) |
| 2 | Move, double click to maximize and restore, drag from maximized; each edge and corner stops at 640 × 360 |
| 3, 4 | F11, the dock's button, Esc (menu, then fullscreen, then nothing); the controls hide and return |
| 5, 7 | 640 × 360, 799 × 519, 800 × 520; English and Portuguese; light, dark, Automatic following the system |
| 6 | Win+Left snaps to 960 × 1022 and Win+Right comes back; F11 twice from the snap; drag to the left edge |
| 8, 12 | Start in fullscreen kept after a restart; `--windowed`, `--fullscreen` |
| 9, 10, 11 | Copied folder uses its settings; read-only folder: notice, settings in `%APPDATA%\capturax`, kept after a restart; damaged settings: notice and the `.damaged-*` copy |
| 13, 15 | Close to the tray; a second start shows the window, hidden or covered, and ends with code 0 in 0.1 s |
| 14 | The Run entry is `"…\capturax.exe" --autostart`; started from that line: tray only with the tray on, the window with it off; the entry removed: the panel reads off |
| 18 | 16 Tab stops |

The 41 screenshots differ only in the desktop behind the window's 1 px edge, one tab's hover fade
and the live picture. Not done: 16 (150 %, two scales), 17 (a monitor removed), the sign-out of 14.

#### Device preview ("First checks", "Manual acceptance")

| Step | Result (same on both unless figures are given) |
|---|---|
| Start | No `[preview]` table: 1920x1080@60 NV12, `full(auto)`; first frame 488 to 489 ms |
| Range, mode | Limited and Auto; 720p60 and back, first frame 447 to 514 ms |
| Card and C920, 12 switches, two runs | 13 of 13 sessions play. The card closes in 18 to 31 ms; the C920 in 303 to 335 ms on `main` and 361 to 389 ms on the branch in the first run, 312 to 334 and 321 to 340 in the second, with the order of the builds reversed |
| Latency bubble | Total kept after a restart |
| Presentation | `mailbox` → `fifo-follow` (`rep` > 0) → `mailbox`, no reopening |
| In use | The card held by `gst-launch-1.0`: "Em uso"; released, Tentar novamente plays |
| Minimize, tray | Frames continue after minimize; in the tray the device is released, shown again it plays in 479 to 487 ms |
| Microphone access off in Windows | No change while playing; at start the "Bloqueado" tag; back on, it plays |

- A log line that reads differently, not a slower switch: "first frame N ms after the choice" for
  the card after the C920 is 807 to 869 ms on the branch and 485 to 513 ms on `main`. The branch
  counts from the choice; `main` counted from after the C920 had closed (its 303 to 335 ms are left
  out). With the close added, `main` is at about the same figure as the branch.
- Camera access switched off through the registry (`NonPackaged` = `Deny`) had no effect on either
  build, so the camera's "Bloqueado" state is **not covered**: T053, through Windows Settings.
- Not done: the C920 unplugged, sleep and wake (T053).

#### Preview audio ("States and closing", "Acceptance")

Measured on `Steam Streaming Speakers`, an output nothing else used, against the card's own input.
Not on `Voicemeeter VAIO3 Input`: its strip has B3 off in Voicemeeter now, so B3 recorded silence
(Voicemeeter was not changed). The maintainer's path by ear is T053.

| Step | Result (same on both) |
|---|---|
| Level | The output equals the input within about 0.1 dB in the steady steps: playing, minimized, restored, shown again |
| Mute, volume | Mute silent, unmute at the same level; 60 % about −9 dB, 40 % about −16 dB, 0 % silent; both kept after a restart |
| Hidden | Silent |
| Exclusive | Opens on VAIO3 (I24, 2 ms) |
| Closing | 5 to 19 ms on a switch, 8 to 10 ms into the quit; no "did not close", no warning |

#### Screenshot ("Manual checks")

Same: flash, notice, a 1920 × 1080 PNG and the same pixels in the clipboard; with another app in
front the focus stays there, and minimized a system notice shows; the key held for 2 s gives one
file; a small window and fullscreen still give 1080p; hidden in the tray, `not taken (NoImage)`; the
Hotkeys rows and key field.

- Six fast presses: 5 written and 1 refused on `main`, 6 written on the branch. The limit is 4
  waiting to be written, so the count depends on the disk (a hard disk: one file took 558 ms to
  write in one run and 1132 ms in the other); not a difference in the code's rule.
- Not done: 3 (over a game), 11 and 12 (setting another key), 14 (the folder picker), 15 (a drive
  removed).

#### Preview extras ("Manual checks")

Same: the light's button and popover, slider, wheel, 0 as off, moving it while off turns it on, the
arrows and Space; no bars in fullscreen; bubbles by hover, pinned, dragged to another corner and
reordered, kept after a restart, Alt+Tab cancelling a drag, Reset; the four corners at 640 × 360,
800 × 520 and 1280 × 720 in both themes and languages without overlap; hide and show, hide while the
device opens, hidden kept after a restart with the device released. A changed setting reaches the
file in under 1 s on both, and one followed at once by the close button is kept.

#### Recording ("Manual checks")

| Step | Result (same on both unless figures are given) |
|---|---|
| Panel | First opening, Add device, Screens, Windows, Quality; the small panel (18 screenshots) |
| Start and stop | Starts in about 0.1 s, the bubble, the locks, stop by the key, the saved notice, Mostrar opens the folder; from the tray no window shows |
| Folder not writable | Not started, logged |
| Shared screenshot key | 2 PNGs while recording, 1 when not |
| Killed while recording, 10 times each | Every file decodes with 0 errors; lost at the end 0.07 to 1.00 s on `main`, 0.04 to 1.00 s on the branch |
| Software encoder | Only H.264 Software offered; records |
| A window | The pointer only while the window is in front; resized with bars; "Janela minimizada"; "Janela fechada" ends it; 0 decode errors |
| A screen | 1920x1080@144 for 12 s, 1729 and 1730 frames |
| Tracks | A 1 kHz tone only in System, a 5 kHz one only in its app's track, the excluded app's 7.3 kHz in none; System at 26 % is −11.7 dB, from the same moment |

Not done: 17 (disk full), 7 (monitor off), 4 (the levels' picture). The long recording is T051's
(four 10 min runs), not repeated here. The system notice for the folder that cannot be written was
not visible in the screenshots of either build: T053.

#### Direct link ("Network", "Manual acceptance")

| Step | Result (same on both) |
|---|---|
| Panel and start | Every tab; first key chunk 0.25 s after Go live; the port field locks |
| Apply during a live | 1280x720@60 at 4000 kb/s, 1 audio source; the page (headless Chrome) follows |
| Page at Stop | Shows "ended". Its log stops before showing whether it played again at the next Go live: **not covered** |
| Live and live screenshot keys | From the tray, starts and stops with no window; one file per press, minimized too; "Live does not run" after the end |
| Access | Empty or wrong password 401, right 200, second viewer over the limit 403; the password is not in the log |
| Probe | Every answer a refusal and equal to `main`'s; settings and status unchanged, the viewer kept |
| Port already taken | Not started, with its notice |

Not done on Windows: UPnP with the fake router (done on Linux, T048), a public address, IPv6, sleep.

#### Hardening ("Manual")

2 (pointer) and 4 (no `cut` in any recording's log): pass, same. Not done: 1 (No signal, needs the
C920) and 3 (the screens kept on: `powercfg /requests` needs an administrator): T053.

### Maintainer sitting (T053, §3.1 and what needs eyes or ears)

2026-12-25, the maintainer at the Windows PC, both builds from fresh copies of `target\t051\base.toml`
with the sound on `Voicemeeter VAIO3 Input` (exclusive).

#### Glass-to-glass latency (§3.1, SC-002)

Method as T049: the PS5 showing `flash.html` through the card at 1920x1080@60 (NV12), each build
fullscreen with `--stats`, presentation Lowest latency (`mailbox`), one 25 s clip per build at
240 fps, `main` then the branch ([summary.md](measurements/summary.md)).

| Build | n | Median | p95 | Min | Max |
|---|---|---|---|---|---|
| `main` | 24 | 29.2 | 31.7 | 26.2 | 32.8 |
| branch | 25 | **29.7** | 33.0 | 26.3 | 33.4 |

**Pass**: the branch's median is 0.5 ms above `main`'s (the bound: at most 2 ms above). The
`--stats` of the same runs, from 15 s (369 s of `main`, 275 s of the branch): `ready_ms` median 0.7
and `lat_ms` median 2.0 on both; p95 of the per-second `ready_ms` max 1.1 on `main` and 1.4 on the
branch; every frame received presented (`main` 22140, the branch 16500, no replacement)
([raw/t053/](measurements/raw/t053/)).

#### Picture, sound, tray, C920, Windows' own settings (the branch build)

By eye and ear unless the log is named; each step was also checked in the app's log.

| Spec | Check | Result |
|---|---|---|
| Preview audio | the PS5's sound on `Voicemeeter VAIO3 Input` | as expected |
| Preview extras | the ambient light with a game; the bubbles dragged between corners | as expected |
| Device preview | Follow the monitor on the G-SYNC monitor and back | the cursor smooth; `mailbox` → `fifo-follow` (`rep` > 0) → `mailbox`, the device not reopened |
| Screenshot, Recording, Direct link | the three global keys with a PC game in front | as expected; the recording: 52.8 s, H.264 and three AAC tracks |
| Tray | the icon during a recording and a live, the menu, close to the tray | as expected, but see the menu held open below |
| Device preview, Preview extras | the C920 unplugged and back, Hide and Show with it | `Disconnected`, then the first frame 0.4 s after it is back; its light follows Hide and Show |
| Screenshot | another key set and reset; the folder picker and Reset | the new key works after it is set, the default one after Reset; one file in the picked folder |
| Recording | a folder that cannot be written, the window in the tray | not started, `RecordingNotStarted(NotWritable) -> system` |
| Direct link | the page after Stop and a second Go live (agent: headless Chrome, the Live key) | shows "ended" and plays again by itself, 5 s after the second live's first chunk or less (it asks every 5 s) |
| Hardening | `powercfg /requests` as administrator | `CapturaX: preview` under DISPLAY and SYSTEM while it plays, gone while it is hidden |
| Device preview | camera access off in Windows Settings and back on | `Blocked`, then playing again by itself 0.5 s after the app saw the access back |
| Device preview | sleep (about 40 s) and wake | the wake is noticed and the card reopened when Windows lists it again, but it gives no frames: **Could not open**, the same on Try again. The card's, not ours (below) |

- **The tray menu held open, the same on `main`**: while the menu is open the app's main loop stands
  still (31 s in two tries on the branch, 80 s on `main`), and past 10 s it then takes the pause for a
  wake from sleep and reopens the preview. A recording and a live running during it went on (the
  recording at 60 fps). Not a regression: written in the roadmap's #10c.
- **The card after sleep**: with CapturaX closed, `gst-launch-1.0 mfvideosrc` on the card failed with
  the same error (`streaming stopped, reason error (-5)`), and on the C920 it gave its 30 frames.
- Not covered: No signal on Windows (the card sends its own picture without a source, and
  unplugging the C920 is a disconnection; accepted in the hardening spec with a simulated card on
  Linux).
