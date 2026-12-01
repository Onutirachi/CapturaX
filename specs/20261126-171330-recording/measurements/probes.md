# Probes: Recording

Results of the probes P1–P6 ([research.md](../research.md), tasks T003–T008). Probe code was
throwaway and is not in the repository.

## P5. System sound through an app-owned sink (Linux, research R11)

**Date**: 2026-12-01 | **Task**: T007 | **Machine**: CachyOS (PipeWire 1.6.10, WirePlumber
0.5.18, Plasma 6.8 Wayland) | **Run by**: the agent over SSH | **Result**: pass, with two
changes to R11

**Setup**: a test output `p5.out` (`support.null-audio-sink`, so nothing was audible) and the
probe sink `capturax.system.probe` (`support.null-audio-sink`, `media.class=Audio/Sink`,
`node.passive=true`, `object.linger=true`), both made with `pw-cli create-node adapter`. App A:
`mpv` playing a 440 Hz sine to `p5.out`, its two output ports linked to the probe sink with
`pw-link`. The probe sink's monitor recorded with `pw-record` (`stream.capture.sink=true`) and
analysed for each tone in 20 ms windows (Goertzel). App B: `mpv` at 880 Hz, linked by a watcher
reading `pw-mon` events (the app will use the registry in-process, which is at least as fast).

| Check | Result |
|---|---|
| Links survive pause and resume | Pass. Paused through mpv's IPC: node `idle`, both links kept; resumed: node `running`, same node id, same links. The recording has 440 Hz off at 2.000 s and back at 4.060 s, matching the pause (2.004 s) and resume (4.088 s) commands with no other gap. |
| A new app node joins in under 100 ms | Pass. Node reported → both ports linked in 11.2 ms (`pw-link` 3 ms per port); 880 Hz is in the recording at the link time within the recording's start uncertainty (< 30 ms). |
| WirePlumber does not move streams to the sink | Pass. App B with no target and `p5.out` as default went to `p5.out`. With `p5.out` removed, A and B fell back to the default hardware output, not to the probe sink. A new stream with no target went to the default output. |
| Not offered as a default output | Pass for WirePlumber: the default output did not change when the sink was created. **Change**: without `node.virtual=true`, `pactl` reports the sink with the `HARDWARE` flag, so desktop sound settings list it like a real output; with `node.virtual=true` the flag is gone (KDE hides devices without it unless "Show virtual devices" is on) and the links work the same. Not looked at in KDE's sound applet; checked again in US3's manual acceptance. |
| Other: app identity | **Change**: mpv's stream node has `application.name` and `application.icon-name` but no `application.process.binary` or `application.process.id`; those are on its client object (`client.id`). The app watcher reads each key from the node, else from its client. |

**Research and tasks updated**: R11 (`node.virtual=true`; keys from the node, else its client),
T047, T050.

**Side note**: the `vban` user service (the old default output `vban_out`) was already stopped and
disabled before the probe; the default output was the onboard IEC958 output and was the same
after the probe.

## Windows, run by the agent before the session with the maintainer

**Date**: 2026-12-01 | **Machine**: the maintainer's PC (RTX 5070 Ti, AMD Radeon iGPU, 32
threads), GStreamer 1.28.8 MSVC | **Result**: partial; the parts that need the maintainer are in
the session below

### P2 (offline part): D3D12 frames into each encoder

`d3d12testsrc` 1800 frames 1080p60 BGRA → `d3d12convert` → NV12 in D3D12 memory → encoder →
`fakesink`, as fast as possible (wall time includes start-up). Sink templates:
`nvh264enc`, `nvh265enc`, `nvav1enc` take CUDA, D3D12 or GL memory; `d3d12h264enc` D3D12;
`amfh264enc`, `amfh265enc` only D3D11.

| Encoder | Direct (D3D12) | Via `d3d12download` | Via `d3d12download ! d3d11upload` |
|---|---|---|---|
| `nvh264enc` | links, 528 fps | 559 fps | — |
| `nvh265enc` | links, 421 fps | 423 fps | — |
| `nvav1enc` | links, 506 fps | 506 fps | — |
| `d3d12h264enc` | links, 560 fps | 563 fps | — |
| `amfh264enc` | **does not link** | 297 fps | 295 fps |
| `amfh265enc` | **does not link** | 261 fps | 259 fps |

Every chain is at least 4× real time at 1080p60. NVENC and D3D12 take `d3d12convert`'s output
directly; AMF needs `d3d12download` (an extra `d3d11upload` gains nothing). Still to see in the
session: the same with the real screen source.

### P1 (offline part): screen numbers

| GDI order | `\\.\DISPLAYn` | `QueryDisplayConfig` path | Monitor |
|---|---|---|---|
| 0 | `\\.\DISPLAY11` | 0 | C24FG7x |
| 1 (primary) | `\\.\DISPLAY12` | 1 | 27G2G4 |
| 2 | `\\.\DISPLAY13` | 2 | Philips 221EL |
| 3 | `\\.\DISPLAY14` | 3 | S2-TEK TV |
| 4 | `\\.\DISPLAY5` | 4 (other adapter: the iGPU) | ARZOPA |

The GDI numbers (11–14, 5) are not 1–5, so R7's rule "N is the GDI device number" cannot match
Settings here. To compare with Settings → Display in the session.

### P4 (b): 30 include streams at once

30 process-loopback include streams (the 7 apps with audio sessions plus 23 other processes),
each read on its own thread for 30 s: 5.5 % of one core, **0.17 % of the machine**. Pass (< 2 %).

## Windows session with the maintainer (P1, P2, P3, P4, P6)

**Date**: 2026-12-01 | **Tasks**: T003–T006, T008 | **Machine**: the maintainer's PC |
**Result**: P1 passes (no border; screen names changed to the model, maintainer), P2 and P3
decide T036 and T040, P4 passes, P6 changed the file's mode (maintainer)

### P1: WGC capture, border, screen numbers

- `d3d12screencapturesrc capture-api=wgc show-border=false show-cursor=true` from
  `gst-launch-1.0` (unpackaged): the primary screen and a Notepad window, 10 s each. **No yellow
  border** (maintainer). No `GraphicsCaptureAccess` request needed.
- `window-capture-mode=client` vs `default` on Windows 11's Notepad: 1580 × 1018 vs 1582 × 1020.
  Notepad draws its tabs and caption buttons inside its client area, so `client` removes only
  the thin frame; apps with a standard title bar (most windowed games) lose it. Expected, noted
  for the **Title bar** switch's text.
- Screen numbers in Settings → System → Display (maintainer) against the system's orders:

  | Monitor | Settings | GDI (`\\.\DISPLAYn`) | `QueryDisplayConfig` path | Target id (UID) |
  |---|---|---|---|---|
  | ARZOPA (iGPU) | 1 | 5 | 4 | 516 |
  | C24FG7x | 2 | 11 | 0 | 4353 |
  | 27G2G4 | 3 | 12 | 1 | 4355 |
  | S2-TEK TV | 4 | 14 | 3 | 4352 |
  | Philips 221EL | 5 | 13 | 2 | 4358 |

  No order the APIs give matches Settings (GDI order is closest: Philips and S2-TEK swapped).
  Settings' numbers are not exposed by a public API. **R7's "Screen N" rule fails**; decision
  for the maintainer.

### P2: the real screen into the encoders

The primary screen (1080p) for 15 s into `nvh264enc` straight from `d3d12convert`, and into
`amfh264enc` through `d3d12download`: both files 1920 × 1080, no QoS, drop or lost-frame warning
(`GST_DEBUG=2`). With the offline table above: **T036's chain is direct for NVENC and
`d3d12h264enc`, `d3d12download` before AMF**.

### P3: minimize, restore, close

A Notepad window captured with `window-capture-mode=client` into `identity ! fakesink`;
minimized at 3 s, restored at 6 s, closed at 9 s. The element sent a steady 30 frames per
second the whole time, **minimized included** (it repeats the last frame itself); on close it
logged `Item closed` and the pipeline got **EOS**, not an error.

### P4: process loopback per app

- (a) A 440 Hz tone played by `gst-launch-1.0` on Voicemeeter VAIO3 (not the default output),
  captured by an include stream on its process: opened in 2.4 ms, 6.00 s of audio at the
  source's level (−16.5 dBFS). The maintainer listened: clean.
- (b) 0.17 % of the machine for 30 streams (above).
- (c) A new tone process started during a 12 s watch on every render endpoint: stream opened
  8.3 ms after `OnSessionCreated`, its sound in the capture **65.8 ms** after it (pass, < 100 ms;
  this includes the app's own start of playback). The maintainer listened: clean. Also seen:
  `OnSessionCreated` fires for process id 0 (system sounds; the include stream fails with
  `E_INVALIDARG`, as R10 expects) and for the probe's own loopback stream (CapturaX must skip its
  own process, as R10 says).
- (d) Chrome playing YouTube: the session belongs to a child (pid 11100); including the main
  process's tree (31616, found as the top-most `chrome.exe` ancestor) captured it: 10 s, peak
  −12.3 dBFS. The maintainer listened: the video's sound, clean.
- **P4 passes**: the US3 Windows audio work (T049, T052) goes ahead as research R10 says.

### P6: track titles and the file's mode

Files made with `gst-launch-1.0` (NVENC 720p60 or 1080p60, `avenc_aac`), opened by the
maintainer in Premiere, HandBrake, VLC, the Windows Media Player app and Chrome (Firefox and
DaVinci Resolve are not installed).

- **Track titles**: three audio tracks titled `Mix`, `System`, `Microphone` (`taginject`, in
  each `trak/udta`; read back by `gst-discoverer`). Premiere shows no track names; HandBrake
  shows "Unknown" (the language) for all three; every track plays its own sound. The same file
  with each `hdlr` name rewritten to the title: no change in either. The finished file plays in
  the Windows player (first track only, as expected).
- **Killed after 20 s** (`taskkill /F`):

  | Mode | VLC | Windows player | Chrome / Premiere |
  |---|---|---|---|
  | `first-moov-then-finalise` | one still frame, no controls | freezes after 2 s | plays to the end |
  | same, first `moov` durations zeroed | one still frame | one still frame | — |
  | default fragment mode | plays to the end (seeking poor) | plays to the end (no seeking) | — |
  | `isofmp4mux` | — | plays to the end (no seeking) | — |

  `first-moov-then-finalise` writes `ftyp`, `free`, the first `mdat`, then a `moov` declaring
  0.98 s (`mvhd`, `tkhd`, `mdhd`, `mehd`), then `moof`/`mdat` pairs; `qtdemux` itself stops after
  the first second. The default mode writes an empty `moov` (durations 0) with `mvex` first.
- **Stopped normally, 20 s**:

  | Mode | VLC | Windows player | Chrome | Premiere |
  |---|---|---|---|---|
  | `first-moov-then-finalise` (plain MP4: `ftyp`, `free`, `mdat`, `moov`) | plays and seeks, sound kept | — | — | — |
  | default fragment mode (`moof`/`mdat` and `mfra`, 20 s) | plays; sound lost after repeated seeks | plays and seeks | plays and seeks | plays and seeks |
  | `isofmp4mux` | no `mfra`, reports 1 s: not tried | | | |

- **Copy into a plain MP4**: `filesrc ! qtdemux` → parsers → `mp4mux` (no fragments) of the
  stopped default-mode file: 165 ms for 20 s of 720p60 (4.8 MB), 20.02 s duration; with three
  titled audio tracks, the titles are kept.
- **Decision** (maintainer): record in the default fragment mode and copy into a plain MP4 after
  Stop (spec FR-028, SC-004; research R3).
