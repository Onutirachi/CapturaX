# CapturaX

Watch and hear your capture card with the lowest possible latency, good enough to play a
console through it. Capture screens and windows, take screenshots, record, and share a live
stream with friends by link. A simple alternative for these tasks, not a replacement for OBS.

> **Status:** early rewrite. The app shows a capture card or webcam in its native mode and
> plays its sound with low latency, takes screenshots with a global key, records a device, a
> screen or a window to crash-safe MP4 with hardware encoding and each app's sound on its own
> track, and streams any of them live to friends by a direct link, with ambient light, a
> hideable preview and movable info bubbles, settings, tray and device notices. The previous
> version is in
> [CapturaX-old](https://github.com/Onutirachi/CapturaX-old).

## Planned

- Peer-to-peer live streaming through a self-hosted server
- Windows and Linux, portable (settings stay in the program folder)

## Building

Prerequisites:

- Rust: `rust-toolchain.toml` pins the version; rustup installs it on the first build.
- GStreamer 1.28 with its development files (needed to build and to start):
  - Windows: the MSVC x86_64 installer, complete (devices come through its Media Foundation
    plugin), with the development components. `.cargo/config.toml` points `PKG_CONFIG_PATH`
    at its `lib\pkgconfig` folder; add `C:\Program Files\gstreamer\1.0\msvc_x86_64\bin` to
    `PATH` to run.
  - Linux: Arch / CachyOS `gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad
    gst-plugins-ugly gst-libav gst-plugin-pipewire gst-plugin-isobmff`; Ubuntu `libgstreamer1.0-dev
    libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-good gstreamer1.0-plugins-bad
    gstreamer1.0-plugins-ugly gstreamer1.0-libav gstreamer1.0-pipewire libxkbcommon-dev
    libwayland-dev libdbus-1-dev libfontconfig1-dev`. Devices open through V4L2
    (plugins-good); MJPG modes also need `jpegparse` (plugins-bad), and NVIDIA's `nvjpegdec` is
    used when present. The live needs `isofmp4mux` (`gst-plugin-isobmff` on Arch / CachyOS);
    Ubuntu and Debian package no build of it (checked 2026-12-10), so there it comes from
    building the `gst-plugin-isobmff` crate of
    [gst-plugins-rs](https://gitlab.freedesktop.org/gstreamer/gst-plugins-rs) (`cargo cinstall`).
- Linux audio: PipeWire (the app plays through it directly). Building needs its development
  files and `clang` (the `pipewire` crate generates its bindings): Arch / CachyOS `pipewire
  clang`; Ubuntu `libpipewire-0.3-dev clang`. Windows needs nothing more (WASAPI).

Build and run:

```sh
cargo run -p capturax                                      # debug build
cargo build --release                                      # target/release/capturax
cargo run -p capturax --release -- --test-video 1080p60 --stats
```

At start the app opens the device you last used, or else the first capture card, or else the
first webcam, in its native mode. Device, mode and color range are picked in the toolbar at
the top of the video, and each device remembers its mode. The color range menu also has the
**Color standard** (**Auto**, **BT.601** or **BT.709**), for a device whose reds and greens look
slightly wrong; it is kept per device and used by the preview, screenshots, recordings and lives.
Settings are kept in
`capturax.toml` and the log in `capturax.log`, both next to the executable.

### Preview audio

The sound of the device being previewed plays on the chosen output with the lowest delay the
system allows. The **Audio** dropdown in the toolbar picks the input (**Auto** is the input of
the same physical device, remembered per video device; **No audio** turns it off) and, in its
**Output** group, the output (**System default** follows the system's choice). The volume button
in the left dock mutes with a click and shows the volume slider when the pointer rests on it;
it changes only the preview's sound, never the system's volume. Surround played on a stereo output
is mixed into its two channels, quieter so that it does not distort, without the low-frequency channel.

On Windows the settings' **Audio** category has an **Exclusive** switch per input and output:
an exclusive device skips the Windows mixer for the lowest delay, and no other app can use it
while the preview does. On Linux the app plays through PipeWire with a 128-frame quantum
(about 2.7 ms at 48 kHz) and has no exclusive mode; where the system's sound does not go through
PipeWire there is no audio, and the app says **PipeWire required**.

### Ambient light

The bulb button in the left dock lights the area around the video (the bars of a capture that
does not fill the window) with the video's colors, as a strongly blurred copy of the frame that
follows the picture smoothly, without flashing on a single frame. Off by default. Resting the
pointer on the button shows an intensity slider (0 to 100 %), and the wheel over it changes the
intensity by 5 %. The choice applies to every device. The glow never holds a video frame back,
so it adds no latency. **Video shadow → With ambient light** in the settings draws the shadow
only while the light is on.

### Hiding the preview

The first button in the right dock hides the preview to save resources: the video and its sound
stop, the device is released (a webcam's light turns off, another app can open it) and the
video area says "Preview hidden". The toolbar keeps working: a device, mode, range or audio
choice made while hidden is saved and used when the preview shows again. Hidden lasts through
restarts, so an app started hidden opens no device until the button shows the preview again.

### Info bubbles

The bubbles over the video (source, mode, frame rate, latency) can each sit in any of the four
corners. Drag a bubble to move it: the corner it would land in glows and a slot shows its place
in that corner's order. Its hover controls (or Enter on a focused bubble) hold a **Pin** toggle:
pinned bubbles stay on screen while the controls are hidden, packed against their corner. The
arrangement is one for the app; the settings' **Preview** category has an **Info bubbles** row
whose **Reset** puts them all back at the bottom right, unpinned.

### Screenshots

**Ctrl+Shift+F8**, or the camera button in the right dock, saves the next frame of the preview as a
PNG at the device's native resolution, with the colors the preview shows and without the
interface, and copies it to the clipboard. A white outline flashes around the video and a short
capture sound plays on the preview's audio output (also when the preview is muted or has no
audio), so you know it was taken while playing. A notice then says whether the file was saved
and copied; **Show** opens the file manager on the file. When no frame can be taken (no image,
or too many screenshots still being written) nothing plays and nothing is saved.

Files are named `CapturaX <YYYY-MM-DD HH-MM-SS>.png` in local time and never overwritten. They
go to `Pictures/CapturaX` by default; the settings' **Folders** category changes, opens or
resets the folder. A chosen folder is kept as an absolute path, the default as "default", so a
copied installation uses the other system's Pictures folder.

The key works while another app (a game) has the focus, and while CapturaX is minimized or
hidden to the tray. The settings' **Hotkeys** category changes it: click the key and press the
new one (a function key alone, or a key with Ctrl, Alt or Win/Super), Esc to cancel; it can also
be cleared or reset. A key the system refuses (another program holds it) is logged and the row
says so. On Linux the key is global under X11 and, under Wayland, through the desktop's global
shortcuts portal: the desktop asks once to confirm the key and owns it from then on, so the
Hotkeys row shows the desktop's key and clicking it opens the desktop's shortcut settings. The
portal needs a `capturax.desktop` entry; when no package installed one, CapturaX writes a
hidden one in `~/.local/share/applications` (not shown in the menu). Without the portal the key
works only while CapturaX's window has the focus, and the Hotkeys row says so. The
copied image stays pasteable on Linux while CapturaX runs, and after it quits only with a
clipboard manager.

### Recording

The dock's **Record** button opens the Record panel (hovering it shows Start, View and Stop
without opening it). The panel has three categories:

- **Source**: a capture device (its mode on the right), or on Windows a screen or a window from
  their tabs with live preview images (a window without its title bar unless **Title bar** is
  on); on Linux **Screen or window** opens the system's picker, and the choice is remembered.
- **Audio**: **System** (every app's sound, except the ones switched off in **Choose apps**),
  then the sources added with **Add device** (any audio input) or **Add app** (one app's sound).
  Each source has a volume and its own track in the file: track 1 is the mix, track 2 System,
  then the sources in the list's order (drag the grip, or Alt+Up/Down, to reorder). A window
  chosen as the source records its own app's sound alone, without changing the saved list. On
  Windows, System and the apps need Windows 10 version 2004 or later.
- **Quality**: the device's **Mode**, **Color range** (locked to the preview's when the
  preview shows that device) and **Color standard**, or a screen's **Resolution** and **FPS**; **Codec** (H.264, HEVC,
  AV1, only those the computer encodes in hardware, each tagged with the encoder: NVIDIA, AMD,
  Intel, or Software for H.264 without one); **Bitrate**, **Automatic** or in Mbps, with the
  size per hour.

**Ctrl+Shift+F10**, **Start** or the tray's **Record** starts a recording with the saved
choices; the same key, **Stop** or the tray's **Stop recording** ends it. A sound plays at the
start and the end, the panel closes, and the recording bubble shows the time and size; the tray
icon and, on Windows, the taskbar button get a red dot. **View in preview** shows a source the
preview does not. Nothing in the panel changes while recording, except the volumes. A
**Recording screenshot** key (no key by default; the settings' **Hotkeys** category) saves the
recording's next frame at its own resolution, as a screenshot is saved; several actions may share
a key and then all of them run (Ctrl+Shift+F8 on both screenshots saves two PNGs), except under
Wayland, where the desktop gives each action a key of its own.

Files are named `CapturaX <YYYY-MM-DD HH-MM-SS>.mp4` in `Videos/CapturaX` by default (the
**Folders** category changes it). While recording the file is a fragmented MP4 that stays
playable up to about the last second after a crash; on Stop it is copied into a plain MP4 with
the same tracks, and "Recording saved" offers **Show**. Start is refused below 1 GB free.

Limits, each told by the app when it applies:

- A picture larger than the codec takes is reduced to fit, in its proportions: hardware H.264 takes up to
  4096 pixels on a side, HEVC and AV1 usually 8192. A live is never larger than 4096 × 2304.
- Before Windows 11 24H2, a window is captured at about 60 frames a second at most, and so is a
  screen when the usual way to capture it fails.
- When the encoder loses more than 5 % of the frames, a notice says so once.

HDR screens are recorded and streamed in standard range. Before Windows 11 24H2 the highlights of a
whole screen are cut; the app does not warn of this one.

In a window's capture the mouse pointer shows only while its app is in front, from Windows 10 2004 on;
before, it always shows.

If the hardware encoder fails or the files look wrong, set `CAPTURAX_ENCODER=software` before
starting the app: it records and streams H.264 with x264 only. `nvidia`, `amd` and `intel` keep only
that maker's encoders. The encoders, the audio and the file come
from GStreamer plugins: `d3d12`, `nvcodec`, `amfcodec`, `qsv`, `va`, `openh264` (plugins-bad),
`x264` (plugins-ugly), `avenc_aac` (libav), `isomp4` (plugins-good), `audiomixer`
(plugins-base) and, on Linux, `pipewire` for the portal's screens and windows.

### Live

The dock's **Live** button opens the Stream panel (hovering it shows Copy link, Go live, View and
Stop without opening it). Friends open the link in any current browser, on a phone too; nothing to
install and no server in between: this computer serves the page and the video. The link works only
while the live runs. The panel has four categories:

- **Source**: a device, a screen or a window, as in the Record panel. The live's choice is its own:
  it can be the same source as the recording's or another one, at the same time.
- **Audio**: the Record panel's list, kept apart from it. Viewers hear one track, the mix.
- **Quality**: **Resolution**, **FPS** (never above the source's) and **Bitrate**, **Automatic** or
  in Mbps. The video is H.264. Every viewer receives a full copy of it, so the upload needed is the
  "Mbps/viewer" shown times the number of viewers.
- **Access**: the **Link** to copy (**IPv4** for the internet, **IPv6** when the computer has it,
  **Local network** for the same network; all of them work at once), the **Viewer limit** and an
  optional **Password**. The link is plain `http`, so the password keeps out who was not invited
  but does not encrypt the video.

**Ctrl+Shift+F9** or **Go live** starts a live with the saved choices; the same key, **Stop** or the
tray's **Stop live** ends it. Volumes and the viewer limit change at once during a live; any other
change waits for **Apply**, which restarts the live while the viewers' pages come back by
themselves. Sounds mark the start, the end and each viewer who joins or leaves. The live bubble
shows the time and the viewers, and the tray icon and, on Windows, the taskbar button get a blue
dot. A **Live screenshot** key (no key by default) saves the next frame sent to the viewers. The
live ends by itself when the computer sleeps or its window is closed.

The page starts muted (browsers require it): the speaker in its dock turns the sound on. It also has
fullscreen, ambient light and its own look settings, kept in the viewer's browser.

#### Opening the port

Viewers on the internet reach this computer through one TCP port of the router. The settings'
**Streaming** category has:

- **Port**: 8787 by default (1024 to 65535), locked during a live.
- **Open the port on the router (UPnP)**: on by default. The app opens the port when a live starts
  and closes it when it ends. It needs UPnP turned on in the router.
- **Public address**: an IPv4 address or a name that points to the router (for example a DuckDNS
  name), used in the IPv4 link instead of the address the app finds.

Without UPnP, forward the port by hand in the router's settings: external TCP port 8787 to port
8787 of this computer's local address (the one in the **Local network** link). Reserve that address
for the computer in the router (DHCP reservation), or the forwarding breaks when it changes.

#### When the link does not open

| What you see | What it means | What to do |
|---|---|---|
| **No UPnP** on the IPv4 link, amber | No router answered UPnP. The address was found, but the app cannot tell whether the port is open | Forward the port by hand (the link then works, the tag stays), or turn UPnP on in the router |
| **No UPnP** on the IPv4 link, red | No router answered and the address was not found either | Set **Public address**, and forward the port by hand |
| **CGNAT**, red | The provider shares one internet address among customers, so nobody outside can reach yours by IPv4; forwarding does not help | Use the IPv6 link (viewers need IPv6 too), or ask the provider for a public IPv4 address |
| **VPN/CGNAT**, amber | The address the internet sees is not the router's: the computer uses a VPN, or the provider shares the address in a way the router does not show | With a VPN the link may work: test it from outside. Otherwise treat it as **CGNAT** |
| **No UPnP** on the IPv6 link, amber | The router did not confirm that it lets viewers in by IPv6 | Test the link from outside; if it fails, allow incoming TCP port 8787 to this computer in the router's IPv6 firewall |
| **Port closed**, red | The router refused the port, or another program on the computer uses it | Choose another **Port** |
| No warning, or only the amber one, and nobody can open the link | The computer's firewall blocks the port, or the router does not forward it; the app cannot see either | Try the **Local network** link from another device: if it fails too, it is the firewall (below) |

Without UPnP the app cannot detect CGNAT, so it also shows as the amber **No UPnP**: compare the
internet (WAN) address on the router's status page with the one in the link; if they differ, it is
probably CGNAT. Test the IPv4 link from outside (a phone on mobile data): some routers do not open
their own internet address from inside the network.

**Firewall.** On Windows the first live makes Windows ask whether CapturaX may communicate on the
network: choose **Allow**. If it was refused, allow CapturaX in **Windows Security → Firewall &
network protection → Allow an app through firewall**. On Linux, open the port in the firewall when
one is active (CachyOS enables ufw): `sudo ufw allow 8787/tcp`.

### Developer options

`--help` lists every option:

| Option | Effect |
|---|---|
| `--list-devices` | Prints every device (name, id) with its modes and the automatic modes it shows, the audio inputs and outputs, and the audio input paired with each device, then exits |
| `--test-video <PRESET>` | Plays a moving test pattern (`1080p60`, `1440p60` or `WxH@FPS`) instead of a device |
| `--stats` | Prints presentation statistics once per second (also to `capturax.log`), a `[record]` line every 5 s while recording and a `[live]` line every 5 s during a live |
| `--no-audio` | Starts without the preview audio, to compare the video's measurements with and without sound |
| `--screenshot-every <MS>` | Debug builds: takes a screenshot every `MS` milliseconds, as the key would, to measure their cost on the preview |
| `--present-log <FILE>` | Writes one line per acquire, present and window event, to match against PresentMon |
| `--backend`, `--present` | Force the graphics backend (`dx12`, `vulkan`, `gl`) or the present mode |

To measure a live's delay, start the app with `CAPTURAX_LIVE_DEBUG=1` and open the viewer page with
`?debug` (for example `http://192.168.0.10:8787/?debug`): an overlay shows the PC's time synced
with the app, the buffer ahead, the playback rate and the frame counts. `?hls` forces the HLS
fallback.

### Viewer page

The page the live serves is in `viewer/`: TypeScript compiled by `tsc` into `viewer/dist`, which is
committed and embedded in the app. Building CapturaX does not need Node.js; only a change to
`viewer/src` does (Node.js 22, as CI). Compile and commit `dist` with the sources, as CI checks that
they match:

```sh
cd viewer
npm ci
npx tsc
node --test
```

### GPU performance request (Linux, NVIDIA)

At its default clocks an NVIDIA GPU on Linux adds several milliseconds to every frame. While
the preview shows video, CapturaX asks the driver to prefer maximum performance (PowerMizer,
through `libnvidia-ml.so.1`, NVIDIA driver 590 or newer) and withdraws the request when the
video stops or the app quits. The driver keeps one request per program, so this does not
change a mode set elsewhere. Without the NVIDIA driver nothing is requested; AMD and Intel
GPUs are not covered.

To see it, look for the `gpu performance:` lines in `capturax.log` ("PowerMizer prefers
maximum performance on ..." when video starts, "PowerMizer back to ..." when it stops) and
watch the GPU stay in `P0` while the preview plays:

```sh
nvidia-smi --query-gpu=pstate,clocks.gr,clocks.mem,power.draw --format=csv -lms 500
```

`nvidia-settings` shows only its own request, not CapturaX's.

Checks (as CI runs them): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`, `cargo deny check`.

### A test that crashes in the checks

On Windows, a test whose process crashes (`0xc0000005` and the like) leaves a `crash-…` artifact in the failed run,
kept for 14 days: the record (`.dmp`), the test's program and its symbols. To read it, install
[WinDbg](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/) and the GStreamer version of
`GST_VERSION` in `ci.yml`, with `/TYPE=debug` for the names of its functions. In PowerShell:

```powershell
$record = "<full path of the artifact's folder>"
$gst = "C:\Program Files\gstreamer\1.0\msvc_x86_64"
$folders = "$record;$gst\bin;$gst\lib\gstreamer-1.0"
$symbols = "$folders;srv*C:\symbols*https://msdl.microsoft.com/download/symbols"
cdbX64 -z (Get-Item "$record\*.dmp")[0].FullName -y $symbols -i $folders -lines -c ".ecxr; kn; ~*kn; q"
```

`.ecxr; kn` shows where it crashed and `~*kn` every thread. Windows' symbols, which come from Microsoft's server, are
needed for the other threads. Without `/TYPE=debug`, a GStreamer name with a large offset (`+0xe6a`) is only the nearest
one. Line numbers are those of the commit the run tested: in a pull request, its merge with `main`.

## Contributing

Development is spec-driven: every feature starts as a spec in `specs/`. Read the
[constitution](.specify/memory/constitution.md) and the [agent guide](AGENTS.md) first, and
[the design system](docs/design-system.md) before changing the interface or the viewer page.

## License

[GPL-3.0](LICENSE)
