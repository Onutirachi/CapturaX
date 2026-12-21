# Probes P1–P6 (research "Probes")

Run by the agent on 2026-12-10, GStreamer 1.28.8 on both systems. Probe code was throwaway
(scratchpad), never committed.

## P1a — `mp4mux streamable` chunks (task T004)

Pipeline as in T004: `videotestsrc` 1280×720 at 60 fps, `x264enc tune=zerolatency key-int-max=60
bframes=0`, `audiotestsrc` 48 kHz through `avenc_aac bitrate=128000`, into
`mp4mux streamable=true fragment-duration=100`, 10 s. The same at 1080p60 with `nvh264enc
zerolatency=true gop-size=60 bframes=0`. Windows (x264, NVENC) and CachyOS (x264, NVENC). A box
parser read each output.

| Check | Result (all four runs) |
|---|---|
| `ftyp` + `moov` first | yes |
| A `moof` + `mdat` about every 100 ms | video yes: exactly 100 ms; audio every 4096 samples (85 ms) |
| **Each chunk holds both tracks** | **no: one `moof` per track**, video and audio fragments interleaved by time (`moof[audio] mdat moof[video] mdat moof[audio] mdat moof[audio] mdat moof[video] …`) |
| `tfdt` in every `traf` | yes |
| Sync flag on the first video sample of each key chunk | yes, one key video fragment every 1.00 s (10 in 10 s) |
| No box larger than one chunk | yes: largest `mdat` 5.5 KiB (x264 720p), 11 KiB (NVENC 1080p, test pattern) |
| Other boxes | an `mfra` at the end of the file (written at EOS; harmless for a stream) |

For comparison, `isofmp4mux fragment-duration=1000000000 chunk-duration=100000000` with the same
sources on Windows gives exactly R2's shape: `styp` at each 1 s fragment, then one `moof` with
**both** `traf`s and one `mdat` every 100 ms.

**Verdict**: P1a fails on "each chunk holds both tracks" on both systems. Two more findings below
(P2) also weigh on the muxer: `mp4mux` holds each chunk about 50 ms longer than `isofmp4mux`, and
only `isofmp4mux` asks the encoder for key frames (which AMF needs).

**Decision (maintainer, 2026-12-10)**: the live uses `isofmp4mux` (research R2 updated); the
CachyOS test PC gets a full `pacman -Syu` and `gst-plugin-isobmff`.

After the upgrade (kernel 7.3.8, NVIDIA 620.85.02, GStreamer 1.28.9, `gst-plugin-isobmff`
0.15.4) and a reboot, `isofmp4mux` on CachyOS with NVENC 1080p60 gives R2's shape: `styp` each
second, one `moof` with both `traf`s and one `mdat` every 100 ms (the last, at EOS, audio only),
key chunks every 0.98–1.00 s. P2 there: NVENC first chunk 182 ms, encoder 4.7 ms, chunk 33.4
(84) ms; x264 117 ms, 6.5 ms, 33.4 (80) ms. With x264 the first two key frames come one frame
apart (the encoder's own and the muxer's request at the start): harmless.

**CachyOS packaging**: `isofmp4mux` is in Arch's `extra` repository as `gst-plugin-isobmff`
0.15.4 (a split package of gst-plugins-rs). The plan's "not packaged for CachyOS" came from looking
for an `fmp4` package. It is not installed on the test PC, and installing it fails (404 and a bad
signature) because the PC's package database is old: it needs a full `pacman -Syu` first, which
changes the kernel, driver and KDE (maintainer's decision). Nothing was left installed.

Outputs kept in the scratchpad (`p1/win-x264.mp4`, `p1/lin-x264.mp4`, `p1/win-nv.mp4`,
`p1/lin-nv.mp4`, `p1/win-iso.mp4`); T015 makes the committed test data from the app's own
pipeline.

## P1b — playback of the `isofmp4mux` stream with audio (task T005, 2026-12-10)

The spike (`spike/live-delay`, worktree `D:\Arquivos\Projetos\CapturaX-spike`) changed for the
probe, never committed: the clock window (WGC) through `nvh264enc` with the live's switches
(GOP 2 s, `zerolatency`, `rc-lookahead=0`, no B-frames, 6000 kb/s) and an `audiotestsrc
wave=ticks` track through `avenc_aac` 128 kb/s and `aacparse`, both into `isofmp4mux` (1 s
fragments, 100 ms chunks); the server's codec string gains `mp4a.40.2`; the page gains a sound
button and audio counters. Chunks: 10 a second, one key chunk a second (the muxer's requests).

Delay = the PC's time on the page minus the clock inside the video, from screenshots (the agent's
on Windows, the viewer's on the iPhone). "Ahead" = buffered end minus playhead.

| Viewer | Path | Delay (each screenshot) | Ahead | Audio |
|---|---|---|---|---|
| Chrome 158, Windows, LAN | A (MediaSource) | 0.492, 0.506, 0.485 s | 0.37–0.42 s | decoded, 0 frames dropped |
| Chrome 158 | B (native HLS) | 3.540, 3.507 s | 2.26–2.51 s | decoded |
| Edge 158 (InPrivate) | A | 0.500 s | 0.45 s | decoded |
| Edge 158 | B (native HLS) | 3.624 s | 2.74 s | decoded |
| Firefox 162 | A | 0.519, 0.526 s | 0.30 s | `mozHasAudio` true |
| iPhone 14 Pro Max, iOS 27.2.1, another network over the forwarded port (RTT 26–33 ms) | A (ManagedMediaSource) | 0.751, 0.853, 0.724 s | 0.32–0.67 s | one audio track, heard |
| same | B (native HLS) | 4.121, 4.105, 4.109 s | 2.24–2.46 s | heard |
| same, second run, muted | A | 0.760, 0.898, 0.868 s | 0.60–0.76 s | muted |
| same, second run, sound on the speaker (no Bluetooth) | A | 0.899, 0.725, 0.785 s | 0.57–0.79 s | heard |

- Muxed audio and video play from one SourceBuffer everywhere (MSE on Chrome, Edge, Firefox;
  ManagedMediaSource on the iPhone), with no frame dropped. The HLS fallback cut by the server
  plays on the iPhone and, new since the spike, natively in Chrome and Edge 158.
- On the PC the delay is the spike's ~0.5 s. On the iPhone it is ~0.8 s, sound on or off: the
  page's playhead stays 0.6–0.8 s behind the buffered end instead of 0.3 s, with the rate at 1.08
  the whole time and never converging, and below the 1 s jump threshold. The server and the muxer
  deliver on time; the excess is the page's edge control on iOS (the rate change seemingly not
  applied with an audio track; the spike's stream had none). Within SC-004 (1 s).
- **Decision (maintainer, 2026-12-11)**: low delay is wanted but not at any cost; the iOS
  catch-up is an improvement for the viewer's edge control (T037, research R7), not a blocker.

## P2 — encoder low-delay settings (task T006)

`videotestsrc` 1920×1080 at 60 fps (NV12) → encoder with the recording's settings at 6000 kb/s
(VBR, max 1.5×, GOP 60, no B-frames) plus the live switch → `h264parse` → muxer → `appsink`;
audio `audiotestsrc` → `avenc_aac 128k`. 30 s per run. **Encoder**: time from a frame entering
the encoder to its output. **Chunk**: time from the last frame in a video fragment entering the
encoder to that fragment reaching the `appsink` (what the chunking adds on top of the frame
time). First 10 % of each run skipped. Medians, p95 in brackets, ms.

| System | Encoder + live switch | Muxer | First chunk | Encoder | Chunk | GOP |
|---|---|---|---|---|---|---|
| Windows | `x264enc tune=zerolatency` | mp4mux | 205 | 11.0 (24.6) | 92.8 (108) | 60 |
| Windows | `nvh264enc zerolatency=true rc-lookahead=0` | mp4mux | 259 | 11.2 (23.5) | 92.9 (110) | 60 |
| Windows | `amfh264enc usage=ultra-low-latency` (iGPU) | mp4mux | 220 | 17.9 (19.1) | 84.2 (94) | **none after the first** |
| Windows | x264 as above | isofmp4mux | 121 | 7.0 (16.8) | 39.3 (91) | 60 |
| Windows | NVENC as above | isofmp4mux | 176 | 8.2 (18.0) | 38.6 (86) | 60 |
| Windows | AMF as above | isofmp4mux | 201 | 17.9 (19.1) | 78.5 (96) | 60 |
| CachyOS | `nvh264enc zerolatency=true rc-lookahead=0` | mp4mux | 277 | 4.4 (12.7) | 82.7 (93) | 60 |
| CachyOS | `x264enc tune=zerolatency` | mp4mux | 190 | 4.2 (16.0) | 85.8 (93) | 60 |

Baselines without the live switch: NVENC the same on both systems (`rc-lookahead` is already 0,
`zerolatency` changes nothing measurable here); **AMF with its default `usage=transcoding`
(and `low-latency` through `mp4mux`) does not keep real time at 1080p60 on the iGPU**: 3.5 s
median, growing to 7 s in 30 s. `ultra-low-latency` is required.

Findings:

- **AMF in `ultra-low-latency` (and `low-latency`) ignores `gop-size`**: through `mp4mux` the only
  key frame is the first (checked in a 10 s file too: one key fragment; with `usage=transcoding`,
  ten). Through `isofmp4mux` the GOP is 60 because the muxer sends a `force-key-unit` event
  upstream at each fragment start (seen in its debug log). With `mp4mux`, a live on AMF needs the
  app to request a key frame every second itself. The recording (AMF in `transcoding`) is not
  affected.
- No B-frames anywhere (no reordered timestamps). Every property of R3 exists on its element;
  `vah264enc`/`vah264lpenc` do not exist on the CachyOS PC (NVIDIA only), so VA stays untested.
- `mp4mux` adds about 80 ms between a fragment's last frame and its delivery, `isofmp4mux`
  about 30 ms (median), with x264 and NVENC alike.
- Seen while making the chunker's test stream (T016, 2026-12-10, Windows, 640×360 at 30 fps):
  `x264enc key-int-max=30` (GOP of exactly 1 s) through `isofmp4mux` gives **two key frames a
  second** (0.7 s and 0.3 s apart): x264's own GOP and the muxer's `force-key-unit` requests fall
  out of step. With `key-int-max=60` (or 300) the key frames come only from the muxer's requests,
  exactly every second. P2b below does not see it with `tune=zerolatency` on Windows; without
  it, x264's lookahead takes the muxer's requests late (that stream's exact command was not kept).

## P2b — key frames through `isofmp4mux` against the encoder's GOP (task T013, 2026-12-10)

`videotestsrc is-live=true pattern=ball` 1920×1080 NV12, 20 s → encoder with the recording's
settings and the live switch (R3) → `h264parse` → `isofmp4mux fragment-duration=1000000000
chunk-duration=100000000` → file; a scratchpad parser lists every sync sample from the `trun`
flags. Key frames in 20 s (20 = exactly one a second, all 1.00 s apart):

| System | Encoder | fps | GOP 1 s | GOP 2 s |
|---|---|---|---|---|
| Windows | x264 `tune=zerolatency` (recording's `veryfast`, sliced threads) | 60 | 20 (×3 runs) | 20 (×3) |
| Windows | x264 `tune=zerolatency` | 30 | 20 | 20 |
| Windows | NVENC `zerolatency=true rc-lookahead=0` | 60, 30 | 20 | 20 |
| Windows | AMF `usage=ultra-low-latency` (iGPU) | 60, 30 | 20 | 20 |
| Windows | `d3d12h264enc`, `openh264enc` | 60 | 20 | 20 |
| CachyOS | NVENC as above | 60 | 20 | 20 |
| CachyOS | x264 as above | 60 | **21 (×4 runs)**: once 0.98 s then 0.02 s | 20 (×4) |

- Every encoder takes the muxer's request at each fragment start; the GOP only decides whether
  the encoder adds key frames of its own.
- x264 **without** `tune=zerolatency` (640×360 at 30 fps, as T016's stream was made): GOP 1 s
  gives 16 key frames in 10 s (gaps 0.1–0.43 s between pairs), GOP 2 s gives 9 at 1.17 s (its
  lookahead takes the requests late). The live always sets `zerolatency`.
- Decision (T013): the live's GOP is 2 s (research R3).

## P3 — the dual-stack socket and the Windows firewall (task T007, 2026-12-10)

A scratchpad program (`socket2` 0.6.5): `[::]:8787` with `IPV6_V6ONLY` off, answering `200` with
the peer's address; modes to hold the port as `0.0.0.0`, `127.0.0.1` or IPv6-only.

- **Reach**: on both systems `127.0.0.1`, `::1`, the LAN IPv4 and the other PC reach the one
  socket (IPv4 peers as `::ffff:a.b.c.d`); link-local IPv6 from the other PC too (with a zone).
  No global IPv6 on either PC (P5).
- **Windows firewall**: the first listen showed the prompt; the maintainer clicked **Allow**
  without looking at the boxes. It created two inbound rules named after the file
  (`p3-listen.exe`, TCP and UDP, "Query User" rules), Allow on **Private and Public**. Until the
  answer, connections from the other PC fail; loopback works regardless.
- **Linux**: CachyOS runs **ufw** with incoming denied by default: the other PC could not connect
  until `ufw allow 8787/tcp` (rule removed after). A Linux firewall is the Linux side of R19.
- **Bind errors on Linux**: `[::]:8787` fails with `AddrInUse` (os 98) when another program holds
  the port as dual-stack, `0.0.0.0`, `127.0.0.1` or IPv6-only.
- **Bind errors on Windows, plain bind**: `[::]:8787` dual-stack fails with `AddrInUse` (10048)
  only when the other program is also dual-stack on `::`. Held as `0.0.0.0`, `127.0.0.1` or
  IPv6-only, **the bind succeeds** and the two share the port: IPv4 connections go to the IPv4
  holder, IPv6 ones to us. Likewise, while we hold it, another program can still bind
  `0.0.0.0:8787` or `127.0.0.1:8787`.
- **With `SO_EXCLUSIVEADDRUSE`** (Windows) set before `bind`: our bind fails with `AddrInUse`
  (10048) whenever any other program holds the port (dual-stack, `0.0.0.0`, `127.0.0.1`,
  IPv6-only), and while we hold it, others get `PermissionDenied` (10013). A port inside a
  Hyper-V excluded range (`netsh int ipv4 show excludedportrange tcp`: 49692–50159, 55829–60031,
  63402–63501 here) also gives `PermissionDenied` (10013) to our bind.
- **Decision (agent, from P3; research R6, T018 updated)**: on Windows the server sets
  `SO_EXCLUSIVEADDRUSE` before `bind`; `AddrInUse` → `BindError::InUse`, anything else
  (`PermissionDenied` included) → `Refused`.

## P4 — UPnP test data (task T008)

38 files under `crates/live/tests/data/upnp/` with a README naming each source (URL, commit or
issue, license) and whether it is a verbatim capture, a re-indented capture or derived from
miniupnpd's `upnpsoap.c` (BSD-3-Clause). Device-identifying values masked (UUIDs, MACs, public
addresses, serials, a host name). The folder is `-text` in `.gitattributes` so the captured CRLF
bytes stay as sent.

- Descriptions: miniupnpd (OpenWrt, IGDv2; ASUS, IGDv1), Fritz!Box 7590 (`igddesc.xml` and
  `igd2desc.xml`), three TP-Link, Linksys, Orange LiveBox, ARRIS. Together: `WANIPConnection:1`
  and `:2`, `WANPPPConnection:1` (Linksys, ARRIS; none on a Fritz!Box), `WANIPv6FirewallControl:1`.
- SOAP answers for every action of R14, most from real captures; `UpdatePinhole`,
  `DeletePinhole` and the `501` fault have no public capture and are derived from miniupnpd's
  templates. Faults `718`, `725` (MikroTik), `606` (libupnp and Fritz!Box), `501`, plus two `402`.
- What R14's parser must tolerate: any envelope prefix (`s:`, `SOAP-ENV:`, `SOAP:`): match the
  namespace; `faultCode`/`faultString` case; a Fritz!Box `606` described as "Unknown Error Code"
  (use the code only); empty answers self-closed or not; broken namespaces (`xmlns:u="DeletePortMapping"`,
  an unbound `u:` prefix); extra attributes on value elements; no XML declaration, CRLF, LF or no
  line breaks, a leading space; whitespace inside start tags (`<friendlyName   >`) and trailing
  spaces in URLs; a `URLBase` absent, empty or full; absolute control URLs on another port;
  `SCPDURL` before or after `controlURL`; a LiveBox `WANPPPConnection:2` at a URL named
  `WANIPConn1`.
- Router behavior for R14: MikroTik answers `725` to any lease but 0 (retry with 0, as R14
  plans); TP-Link ER605 answers `402` to a lower-case protocol (always send `TCP`).

## P5 — the PC's addresses (task T009)

Dumps saved (no public address present, nothing to mask) under
`crates/platform/tests/data/net/` with a README giving the expected picks.

- **Neither PC has a global IPv6 address** on the maintainer's network today: only link-local
  addresses (Windows marks most of them Deprecated). The stable-first rule could not be checked on
  real addresses; `linux-if_inet6-global.txt` is a synthetic input in the kernel's format
  (stable, temporary, temporary and deprecated, ULA, tentative, link-local) for T027, marked as
  such.
- IPv4 by the default route works on both: CachyOS `enp3s0` → `192.168.0.30`; Windows interface
  10 → `192.168.0.10`. On Windows the default route's interface is a **Hyper-V external switch**
  (`vEthernet (Ethernet Bridge)`), and Hyper-V's internal NAT switch (`172.27.80.1`) and four
  `169.254.x.x` addresses (Tentative) are present and must not be picked: picking by the default
  route avoids them.
- `/proc/net/if_inet6` prints only the low 8 bits of the address flags. R13's "preferred lifetime >
  0" has no column there; the deprecated flag `0x20` stands for it. The **tentative** flag `0x40`
  (and Windows' DAD state other than Preferred) is not in R13's rule and should be: a tentative
  address cannot be used yet.
- Windows inputs came from `Get-NetIPAddress`/`Get-NetRoute` (the same unicast address table
  `GetAdaptersAddresses` reads: prefix origin, suffix origin, DAD state, lifetimes).

## P6 — one screen session, two taps at different sizes (task T010, 2026-12-11)

No 1440p monitor on the Windows PC (four at 1080p or less), so the session was a 1080p monitor
and a non-16:9 window instead. `d3d12screencapturesrc` (WGC, 60 fps, `num-buffers` 3600) →
`d3d12convert` → D3D12 NV12 at the session's size → `tee`: tap 1 `d3d12download ! nvh264enc !
mp4mux` at the session's size ("the recording"); tap 2 `d3d12convert add-borders=true` to
1280×720 → `d3d12download ! x264enc tune=zerolatency ! mp4mux` ("the live"). Meanwhile CapturaX
(release, `--stats`) showed the ezcap preview at 1080p60.

| Session | Wall time | Tap 1 | Tap 2 |
|---|---|---|---|
| Monitor DISPLAY3, 1920×1080 | 61.04 s | 3600 frames, 59.99 s, 60.01 fps | 1280×720, 3600 frames, 59.99 s |
| Clock window, 1264×752 (client area) | 60.97 s | 3600 frames, 59.99 s, 60.01 fps | 1280×720, 3600 frames, 59.99 s |

- Both taps keep real time (no frame lost to the leaky queues; ~1 s of the wall time is start-up).
- Borders: the window's frame in tap 2 is scaled uniformly (the clock bar measures 1137 px in
  tap 1 and 1087 px in tap 2: 0.956, as 720/752) and centered with ~35 px black side borders.
  Checked before with color bars from a 1280×960 session: 160 px each side.
- The preview's `[loop]` did not change: 60/60 fps received and presented in every second, no
  replaced frame, median gap 17.2–17.7 ms (17.6 before), median capture-to-present latency
  2.2–2.3 ms (2.2 before), the largest gap 18.7 ms during the probes against 31.7 ms in the
  start-up seconds before them.
- R12 holds: one session, the second consumer scaled in its own branch.
