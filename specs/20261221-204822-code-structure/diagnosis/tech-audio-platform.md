# Technique review: audio and platform layer (CapturaX, main @ 8a2fa9d)

Read-only review. Scope: preview audio (WASAPI / PipeWire / bridge), recording audio taps and
per-app capture, event sounds, and the platform layer (hotkeys, tray, single instance, autostart,
keep-awake, snap/placement, theme, folder picker, clipboard, app lists). UPnP not covered.

Priority: **MUST** = reliability on other PCs; **SHOULD** = robustness/quality; **NICE** = polish.

## 0. Does the code do what the research decided?

Yes, closely. Checked against preview-audio research R1–R9, R16, R17; recording R2, R10–R12;
hardening R10, R11; app-shell R10, R11.

- R2 shared `IAudioClient3` min period, else `Initialize` 20 ms buffer: `stream.rs:429-489`. Exclusive
  probe samples × rates × channels, min period, `BUFFER_SIZE_NOT_ALIGNED` retry: `stream.rs:492-586`.
  MMCSS "Pro Audio", MTA per thread, 100 ms wait: `stream.rs:199-232, 311-351`.
- R17 queue rule (1.5 periods, or the whole buffer on a period of 10 ms or more): `stream.rs:751-755`.
- R16 resync after 5 min at the first quiet moment: `stream.rs:797-803`, `audio/src/resync.rs`.
- R4 bridge (2 ms margin, 500 ms control, ±1000 ppm, 40 ms cut, 200 ms ring, Catmull-Rom, channel
  map, 10 ms ramp): `crates/audio/src/bridge.rs:13-297`, `resample.rs`.
- R6 monitor (`IMMNotificationClient` posts only; registered before the first list):
  `endpoints.rs:66-133, 241-290`.
- R7 error map, including "invalidated while the endpoint is active = taken": `stream.rs:271-284, 596-603`.
- R3 PipeWire (`node.group`, `node.latency=128/48000`, F32 in the node's channels, rate left to
  the graph, reconnect every 1 s after a loss): `pipewire.rs:76-85, 193-272, 1020-1185`.
- Recording R2 PI follower on capture times (`follower.rs`), R10 per-app process loopback
  (`loopback.rs`), hardening R10 timestamp flags (`packet.rs`), R11 retries 5 × 3 s (`loopback.rs:59-94`).

Deviations: none found. The problems below are gaps the research did not cover. Most come from
setups the maintainer's PC does not have.

## 1. Audio, Windows (WASAPI)

### 1.1 "Invalidated, endpoint still active" becomes Held and waits for Try again (MUST)
- Ours: `taken()` (`stream.rs:596-603`) maps `AUDCLNT_E_DEVICE_INVALIDATED` on an active endpoint to
  `InUse`. `audio.rs:1004, 1033` show it as `Held`, which only the user's **Try again** clears. On
  the input side the whole session closes (`audio.rs:1026`).
- Reference: Microsoft, "Recovering from an Invalid-Device Error"
  (https://learn.microsoft.com/en-us/windows/win32/coreaudio/recovering-from-an-invalid-device-error).
  Invalidation also comes when "the preferred stream format changed for the device", when "the
  Windows audio service has shut down", and when hardware is reconfigured. The documented recovery
  is to release the client and activate the same device again, automatically. OBS
  `plugins/win-wasapi/win-wasapi.cpp`: on invalidation it logs "Device invalidated. Retrying", and
  a `ReconnectThread` calls `Start()` again every `RECONNECT_INTERVAL` = 3000 ms, without end.
- Risk on other PCs: the user changes the sample rate in the Sound control panel (44.1 / 48 / 96
  kHz). Other triggers: spatial sound or enhancements switched on or off, a USB DAC whose control
  panel changes the rate, Voicemeeter or another virtual driver restarting its engine, an HDMI
  monitor waking up, some Bluetooth profile switches. Each of these leaves the preview silent with
  "Device in use" until the user clicks.
- Recommendation: on `Gone`/`InUse` from a running stream whose endpoint is still active, reopen at
  once on the same endpoint and in the same mode, then retry with a backoff (for example 0.5, 1,
  3, 3… s), as OBS does. Show `Held` only after the first retries fail, and keep retrying while it
  is shown. A device held exclusively by another app is then picked up when that app releases it,
  which today needs a click (R7 says "Windows does not say when it is released"; polling is the
  usual answer). This belongs in the audio session thread (`run`/`idle`, `stream.rs:199-246`).
  The bridge already rebuilds on a format change (`app/src/sound.rs:98-117`).

### 1.2 Exclusive render writes a whole buffer after a 100 ms timeout (SHOULD)
- Ours: `Event::wait` ignores the result of `WaitForSingleObject` (`stream.rs:348-351`). On a timeout,
  `render` still does `GetBuffer(buffer)` with padding 0 in exclusive mode (`stream.rs:764-787`). If
  the device stalls without invalidating, which happens on some HDMI and USB endpoints, the call
  can fail (`AUDCLNT_E_BUFFER_TOO_LARGE`) and the output goes to `Failed`. Capture and shared render
  are safe, because they read the packet size or the padding.
- Microsoft's exclusive-mode sample
  (https://learn.microsoft.com/en-us/windows/win32/coreaudio/exclusive-mode-streams) treats a wait
  timeout as an error or a skip, and fills the first buffer before `Start`.
- Recommendation: return a bool from `wait`, skip the write on a timeout, and count consecutive
  timeouts (for example 2 s) as a failure that goes into 1.1's reopen. Also pre-fill one buffer of
  silence before `Start` on render (`stream.rs:655`), as the Microsoft samples do (NICE: avoids a
  start-up click on some drivers).

### 1.3 Property changes ignored by the monitor (NICE)
- `OnPropertyValueChanged` does nothing (`endpoints.rs:287`), so an endpoint renamed in Sound
  settings or a changed mix format (`PKEY_AudioEngine_DeviceFormat`) keeps its stale name and
  format in the lists. Chromium's AudioDeviceListenerWin also ignores most property changes. Low
  impact, unless 1.1 is fixed through the monitor instead of the stream thread.

### 1.4 MMCSS, COM, threading (correct)
- MTA per audio thread with `CoUninitialize` after the interfaces drop (`mod.rs:23-43`); MMCSS
  "Pro Audio" with revert (`stream.rs:311-335`). OBS uses the "Audio" task; both are valid MMCSS
  tasks. The notification client only posts, as Microsoft requires. Correct.
- Three `std::Mutex` locks per callback on the real-time threads (`sound.rs:103` Formats,
  `bridge.rs:198/223/230` ring and reader). On Windows these are SRW locks; contention is between
  two MMCSS threads and is short. NICE: make the bridge and the format check lock-free (an SPSC
  ring and atomics), as Chromium's and cpal's callbacks do, to rule out priority inversion when
  the UI thread calls `set_gain` or the stats lock.

### 1.5 Process loopback (per-app sound, System track)
- Activation, fixed format with `AUTOCONVERTPCM`, event mode, retries: correct and close to OBS
  and Microsoft's ApplicationLoopback sample. `ManuallyDrop` on the PROPVARIANT is right.
- SHOULD: gate the feature on the Windows build. Process loopback needs Windows 10 2004
  (19041) or later. On older builds every part fails 6 times and the System and app tracks are
  silent; only the log says so. Check `RtlGetVersion` once and give the Record panel a state ("Not
  available on this Windows version"). This applies to unsupported Windows 10 builds only.
- Known and accepted: system sounds (pid 0) are missing; exclusive-mode and ASIO apps are not
  captured by any loopback.

### 1.6 Event sounds open a stream per burst (NICE)
- `sounds.rs` opens an output-only session when no preview runs and closes it 3 s after. On
  Bluetooth A2DP outputs, a new stream often loses the first 100–300 ms (the headset wakes up),
  and `OPEN_WAIT` = 300 ms may drop the sound. If testers report clipped sounds on Bluetooth,
  keep the session open longer (for example 30 s) or play a short silent lead-in.

## 2. Audio, Linux (PipeWire)

### 2.1 No PipeWire at start: audio is gone for the whole run, with no UI state (MUST)
- Ours: `send()`/`start()` (`pipewire.rs:157-191`) returns an error when the first connection
  fails, and the thread ends. `Sound::start` only logs "audio monitor unavailable"
  (`app/src/sound.rs:449-457`), and the Audio dropdown waits for a list that never comes. The 1 s
  reconnect exists only after a connection was lost (`pipewire.rs:250-271`).
- Risk: (a) PulseAudio-only systems. Ubuntu 22.04 LTS and Linux Mint 21.x use PulseAudio for
  sound. They do have libpipewire, so the app loads, connects to a PipeWire daemon that runs only
  for screen sharing, and lists no audio nodes: an empty list with no explanation. (b) Systems
  without systemd, where an autostarted app can come up before PipeWire.
- References: OBS uses the PulseAudio API on Linux (`plugins/linux-pulseaudio`), which works on
  both servers through `pipewire-pulse`. The constitution (IV) requires that "the spec defines the
  degraded behavior and the UI states it".
- Recommendation: (1) retry the first connection like a lost one (1 s timer) instead of giving up.
  (2) When connected and no `Audio/Sink` or `Audio/Source` node is ever listed (PulseAudio
  handles sound), show a state such as "PipeWire audio required". (3) A PulseAudio fallback is a
  scope decision for the maintainer, not a fix: recommend it for the roadmap only if Ubuntu 22.04
  and Mint 21 matter. The libpipewire link itself is fine: the library is on every current desktop.

### 2.2 Quantum 128 for the whole graph (SHOULD, measure)
- `node.latency=128/48000` (`pipewire.rs:77`) lowers the quantum of the whole graph while the
  preview plays. It was measured only on the maintainer's CachyOS PC. On weak laptops, some USB
  interfaces and Bluetooth-heavy setups, 128 can cause xruns in other apps. PipeWire raises the
  quantum for Bluetooth nodes itself.
- Recommendation: keep 128. Watch the bridge's gap and drop counters: when an output keeps
  reporting gaps, reopen with 256 (one step), much as R17 does for WASAPI. NICE unless a tester
  reports crackle.

### 2.3 What is correct on Linux
- `node.group` scheduling, format held explicitly, `target.object` by `node.name`, refusing a missing
  target (`pipewire.rs:1038-1043`), the default output followed by PipeWire itself, `pw_stream_get_time`
  for capture times (`pipewire.rs:92-104`), reconnect after a server restart. This matches
  `libpipewire-module-loopback` and PipeWire's own pw-cat and pw-loopback.
- The System and per-app recording (own passive null sink, app ports linked to it, the sink's
  monitor recorded) is the same technique as obs-pipewire-audio-capture (dimtpap). Correct.

## 3. Bridge, resampling, follower (crates/audio)

### 3.1 Catmull-Rom for every ratio (SHOULD)
- `resample.rs:19-38` serves both the ±ppm correction and real rate changes (44.1↔48, 96→48),
  and the event sounds (`sound.rs:173-206`).
- A 4-point cubic has no anti-alias filter and loses treble that depends on the fractional
  position. With the ratio near 1 (drift correction), the fraction sweeps slowly, so treble above
  about 10 kHz rises and falls by a dB or two in a cycle of a few tenths of a second. On 96→48 or
  192→48 inputs, ultrasonic content folds into the audible band.
- References: PipeWire's audioconvert uses a windowed sinc with an adaptive rate
  (`spa/plugins/audioconvert/resample-native.c`); Chromium uses `SincResampler`; speexdsp
  (quality 3–5) and `rubato` give a windowed sinc with an adjustable ratio and about 1 ms of
  delay.
- Recommendation: first measure the treble modulation (a sweep or 15 kHz tone through the bridge,
  in a unit test). If it shows, use a short polyphase windowed sinc (16–32 taps) for both cases.
  Research R4 already listed `rubato` as the alternative.

### 3.2 Channel mapping (SHOULD)
- `resample.rs:60-97`: the downmix adds LFE to both sides at −3 dB, sums without normalizing and
  then hard-clips. It also assumes the FL FR FC LFE order: a quad input (FL FR BL BR) puts its rear
  channels into center and LFE. Upmix copies by index: stereo into 5.1 is right, quad into 5.1 is
  wrong. Mono goes to every channel, LFE included.
- References: FFmpeg swresample (`rematrix.c`) builds a matrix from the channel layout, leaves
  LFE out by default and normalizes to avoid clipping. PipeWire's `channelmix` maps by position.
- Recommendation: map by the positions the platform already knows (the WASAPI `dwChannelMask` in
  `format.rs:108-119`, PipeWire positions in `pipewire.rs:1046`). Leave LFE out, normalize the
  coefficients, and send mono to FL and FR (or FC) only. This only matters for 5.1 and 7.1 sources
  (HDMI capture of a console set to surround), which a capture card can deliver.

### 3.3 Bridge follower and recording follower (correct)
- Bridge: a P-only loop on the lowest spare level, the right choice for a jitter-tolerant preview.
  The steady error under drift is small (300 ppm gives about 0.6 ms). ±1000 ppm covers consumer
  devices. Recording follower: a critically damped PI loop on a low-passed time error, with a
  restart past 100 ms. This handles drift better than OBS, which only smooths timestamps. No change.
- NICE: the ring is a `Vec` drained with a memmove on each pull (`bridge.rs:256`). A `VecDeque` or
  fixed ring avoids it. The cost is small at 200 ms.

## 4. Platform layer

| Technique | Ours | Reference | Verdict / recommendation |
|---|---|---|---|
| Windows hotkeys | `RegisterHotKey`, no window, thread queue, `MOD_NOREPEAT` (`windows/hotkeys.rs:96-146`) | Microsoft docs; ShareX does the same. OBS polls `GetAsyncKeyState`, which does not consume the key | Correct; consuming the key is the intended behavior. Works over elevated windows, unlike `WH_KEYBOARD_LL` (UIPI). |
| Linux hotkeys | X11 `XGrabKey` × Lock/NumLock, MappingNotify (`linux/hotkeys/x11.rs:26, 197, 255`); Wayland GlobalShortcuts portal with host Registry; else window-only (`linux/hotkeys.rs:38-52`) | KDE and Hyprland portals implement GlobalShortcuts; GNOME since 48; xdg-desktop-portal-wlr (Sway, river) does not | Correct, and degrades as the spec says. Wayland sessions with XWayland only: fine (portal). SHOULD: the window-only notice should name the reason ("Desktop has no global shortcuts", Sway) so Sway users know to bind `capturax --screenshot`-style commands in their compositor, if the CLI offers such actions. |
| Single instance | Named pipe `FIRST_PIPE_INSTANCE` + `PIPE_REJECT_REMOTE_CLIENTS`, identification QoS; abstract Unix socket; name from the settings path (`single_instance.rs:34`) | Chromium: a process singleton with a lock file and socket (Linux), a mutex and window (Windows) | Correct. The per-user settings path keeps two users with Fast User Switching apart. NICE: Linux abstract sockets are per network namespace (Flatpak or firejail can break them); only relevant if a sandboxed package is planned. |
| Autostart | HKCU `Run` + `StartupApproved` read (`windows/autostart.rs`); XDG autostart with Hidden / X-GNOME-Autostart-enabled (`linux/autostart.rs`) | XDG Autostart spec; Task Manager semantics | Correct. |
| Tray | `tray-icon` 0.26 (re-adds on `TaskbarCreated`, checked in its source); `ksni` SNI; availability checked once at start (`linux/tray.rs:136-147`, `app.rs:621`) | Chromium on Linux: StatusNotifier with watcher monitoring | SHOULD: on Linux the check runs once. At login autostart, the app can start before the panel registers `org.kde.StatusNotifierWatcher` (KDE, XFCE, Cinnamon), so it opens a window and has no tray for that run. Wait for the watcher (NameOwnerChanged, up to about 10 s) when started with `--autostart`, or create the tray when the watcher appears. GNOME without the AppIndicator extension: handled (close quits). |
| Keep displays on | `PowerCreateRequest` + `PowerRequestDisplayRequired` (`windows/awake.rs`); Wayland `zwp_idle_inhibitor` on the surface, else `org.freedesktop.ScreenSaver.Inhibit` (`linux/awake.rs`) | Chromium on Windows: the same power request. Firefox `widget/gtk/WakeLockListener.cpp` tries in order: ScreenSaver, PowerManagement, portal Inhibit, GNOME SessionManager, XScreenSaver, Wayland idle-inhibit | Correct on Windows. SHOULD on Linux: one fallback is too few. Bare X11 window managers (i3, Openbox) have no ScreenSaver service and the screen blanks. Add the portal's `Inhibit` (flag 8, Idle) and, on X11, `XScreenSaverSuspend` or turning DPMS off, as Firefox does. The Wayland inhibitor holds only while the surface is visible, which is fine for a preview. |
| Snap layouts / DPI drag | Subclass `WM_NCHITTEST`→`HTMAXBUTTON` + `DwmExtendFrameIntoClientArea` (`windows/snap.rs`); `WM_DPICHANGED` suggested rect (`windows/dpi_rect.rs`) | Microsoft "Support snap layouts" doc; Chromium and Electron use the same HTMAXBUTTON technique | Correct (best effort, as specified). |
| Placement | Saved monitor by name, else position, clamped to the work area (`app/src/placement.rs:51-125`); Linux `work_area` → None (`linux/mod.rs:185`) | Windows `GetWindowPlacement`/`SetWindowPlacement` keeps workspace coordinates and fits them itself | Correct on Windows. NICE: `\\.\DISPLAYn` names can swap after docking or a driver update; the position check covers it. On Linux X11 read `_NET_WORKAREA` so a restored window does not sit under a panel; on Wayland the position is ignored by design. |
| Theme | winit on Windows; portal `org.freedesktop.appearance color-scheme` + `SettingChanged` (`linux/theme.rs`) | Chromium and Firefox: the portal first, then the GTK theme name containing "-dark" | Correct. NICE: on systems without the portal (bare X11 WMs) fall back to `gtk-theme-name` / `GTK_THEME` ending in `:dark` or `-dark`. |
| Folder picker | Windows `IFileOpenDialog` with `FOS_PICKFOLDERS` on its own STA thread, modal (`windows/files.rs:97-161`); Linux portal FileChooser, x11 parent, no parent on Wayland (`linux/files.rs:139-217`) | rfd: the same on Windows; on Linux the portal, then a zenity fallback; ashpd exports the Wayland parent through xdg-foreign | Windows correct. SHOULD on Linux: `portal_present` checks only the portal service. With only xdg-desktop-portal-wlr (Sway) or a minimal portal setup there is no FileChooser interface: the call fails, the user sees nothing, and `open_chooser` has already returned true. Check for the interface (or handle the error in the UI) and fall back to `zenity --file-selection --directory` / `kdialog`, or tell the user. NICE: export a Wayland parent through xdg-foreign v2 so the dialog stays on top. |
| Clipboard | `arboard` owned by a thread for the app's lifetime, wayland-data-control feature (`clipboard.rs:83-120`) | arboard falls back to X11 (XWayland) when the compositor lacks data-control (GNOME) | Correct. On GNOME Wayland it works through XWayland. Note for testing: GNOME without XWayland (an option since GNOME 47+/50) would have no clipboard path; low risk. |
| App lists | Windows audio sessions (`IAudioSessionManager2` + `OnSessionCreated`) + Toolhelp tree + same-executable root (`windows/apps.rs`); Linux `Stream/Output/Audio` nodes with client properties (`pipewire.rs:519+`) | OBS app-audio capture: by executable and window; obs-pipewire-audio-capture: by `application.name` / binary | Correct. Reused process ids and cycles handled (tests at `apps.rs:613`). |

## 5. Priority list

MUST
1. Windows: reopen automatically after invalidation (format change, engine restart, virtual
   driver restart) and retry with a backoff instead of `Held` + Try again (§1.1).
2. Linux: retry the first PipeWire connection, and show a state when there is no PipeWire audio
   (PulseAudio-only Ubuntu 22.04 / Mint 21; §2.1). A PulseAudio fallback is the maintainer's scope
   decision.

SHOULD
3. Exclusive render: skip the write on a wait timeout; a stall counts as a failure (§1.2).
4. Process loopback: check the Windows build and show a state (§1.5).
5. Measure Catmull-Rom treble modulation; a short windowed sinc if it shows (§3.1).
6. Channel map by speaker positions, no LFE, normalized downmix (§3.2).
7. Linux tray: wait for or watch the StatusNotifierWatcher at autostart (§4).
8. Linux keep-awake: the portal `Inhibit` and the X11 screensaver as fallbacks (§4).
9. Linux folder picker: check FileChooser, fall back to zenity/kdialog or a notice (§4).

NICE
10. Pre-fill render buffers; lock-free bridge; `VecDeque` ring; Bluetooth event sound lead-in;
    `OnPropertyValueChanged`; `_NET_WORKAREA`; GTK theme fallback; Wayland dialog parent; reason
    text for window-only hotkeys.

Sources: Microsoft Learn "Recovering from an Invalid-Device Error", "Exclusive-Mode Streams";
OBS `plugins/win-wasapi/win-wasapi.cpp` (master: RECONNECT_INTERVAL 3000, ReconnectThread,
AvSetMmThreadCharacteristics "Audio"); OBS `plugins/linux-pulseaudio`; Firefox
`widget/gtk/WakeLockListener.cpp` (backend order); PipeWire `spa/plugins/audioconvert`
(resample-native, channelmix), `module-loopback`; FFmpeg `libswresample/rematrix.c`;
tray-icon 0.26 `platform_impl/windows/mod.rs` (TaskbarCreated); GlobalShortcuts support: xfwl4
issue #93 and the Hyprland portal release notes (KDE and Hyprland yes, wlr no; GNOME 48 likely,
not confirmed from a primary source). Items without a URL in the text are named from knowledge
of those projects and were not opened in this session: the Chromium claims, PipeWire's
audioconvert files, FFmpeg's `rematrix.c` defaults, obs-pipewire-audio-capture, rfd's zenity
fallback, and the distro defaults (Ubuntu 22.04 and Mint 21 on PulseAudio). Check them before
quoting them in a spec.
