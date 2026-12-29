# Research: Compatibility

**Spec**: [spec.md](spec.md) | **Date**: 2026-12-27

The findings come from the code structure spec's [diagnosis](../20261221-204822-code-structure/diagnosis/).
Its sources marked `[?]` were opened on 2026-12-27; R12 lists the claims that were wrong. **Measured** was
run on the maintainer's PCs that day. **Not proven** is for the implementation to check.

Source prefixes: GST = GStreamer branch 1.28, `subprojects/gst-plugins-bad`; OBS = obs-studio `master`;
SUN = Sunshine `master`; PW = PipeWire `master`.

## R1. The black first frame (FR-009): cause found

**Measured**, with test pictures in Direct3D 11 memory pushed into `appsrc ! d3d12upload ! d3d12convert`, the
app's own chain, 4 processes at once and 30 pictures each:

| Setup | Runs with no black frame |
|---|---|
| as the app does it: the pictures' device is not the pipeline's | 0 of 20 (2 to 6 of the first pictures black, a few later) |
| the pictures' `GstD3D11Device` given to the pipeline as its context | 20 of 20 |

**Cause**: `d3d12upload` makes its own Direct3D 11 device and prepares its copy with it. When a picture comes
from another device it logs "d3d11 device is updated" but prepares again only if the graphics card differs
(GST `sys/d3d12/gstd3d12memorycopy.cpp`, `before_transform`). The copy then runs on one device while the
picture is still being written by the other, with nothing to order them. The copy reads what the texture held
before: black in a new one, **an older picture** in a reused one. Waiting 100 ms before the push did not help.

The app's capture pushes from its own device in the same way (`gpu_capture.rs`, `Wrapper`), so a real recording
or live can start black. **Not proven** on a real screen: the first step of the plan counts it, as it captures
the screen.

**Decision**: the fed session sets the context `gst.d3d11.device.handle` with the capture's own device
(`gst_d3d11_context_new`) on its pipeline before it plays.

**Alternatives**: `Flush` after each copy (orders nothing between two devices); a keyed mutex (more waiting per
picture, the same result); dropping the first pictures (hides it, and leaves older pictures later).

The roadmap's test fails for a second reason: 11 of 48 runs here, but its pictures are in system memory although
their caps say Direct3D 11 (its `d3d11upload` passes them through), so it takes the slow path. The test must feed
real Direct3D 11 pictures. The slow path gives no black
frame (T005, 100 of 100): the test's own race did, see [measurements.md](measurements.md).

A window minimized at Start keeps its black start (recording FR-013): it has no picture to show.

## R2. Sizes (FR-001, FR-002)

| Encoder | H.264 | HEVC | AV1 | Source |
|---|---|---|---|---|
| NVIDIA | 4096 × 4096 | 8192 × 8192 | 8192 × 8192 | measured on the template; NVENC application note 13.0 (HEVC, AV1) |
| AMD | 4096 × 4096 | 8192 × 4352 here; 4K on VCN 2 | 8K from VCN 4 | measured; AMF wiki, hardware features |
| Intel | 4096 × 4096 | 8K, later 16K × 12K | 8K | intel/media-driver `media_features.md` |
| x264 | 16384 | | | x264 `encoder.c` |
| OpenH264 | 3840 × 2160 | | | OpenH264 README |

**Measured**: 5120 × 1440 is refused by `nvh264enc` when linking, works in `nvh265enc` and `amfh265enc`;
7680 × 2160 works in `nvh265enc`.

**Decision**: the limit is the sink template's largest width and height, held under a table of ceilings per
codec, because the template is not always true: Media Foundation says 8192 for all, VA gives no limit when the
driver reports none, and QSV uses its longest side for both. The picture is reduced by one factor for both sides,
rounded down to even: 5120 × 1440 and 7680 × 2160 become 4096 × 1152.

**AV1 in MP4**: `av1parse` says `tier=main` before it reads the stream; NVENC writes `high` from 3840 × 2160 up, and
`mp4mux` 1.28.8 refuses the change, so nothing was recorded. GStreamer's development branch takes it (`gstqtmux.c`,
`check_field`); until then the guessed tier is dropped after the parser.

**A live** (FR-002): viewers' decoders limit the height too. Microsoft's H.264 decoder takes 4096 × 2304;
Firefox on Windows checks the area of 4096 × 2304; a Pixel 3 has 4096 × 2304. **Decided** (maintainer, 2026-12-27): at
most 4096 on the longest side **and** the area of 4096 × 2304. It only changes screens taller than 9:16 of 4096
(4096 × 2560 or 3840 × 2560, for example); 3840 × 2160 stays, also upright.

## R3. Which encoders, on which card (FR-003, FR-004, FR-006)

- VA registers `va…enc` and `va…lpenc` by what the driver offers; Meteor Lake with only the second is confirmed
  ([GStreamer forum](https://discourse.gstreamer.org/t/not-able-to-detect-gstva-encoders-using-gst-inspect/1776)).
  All VA encoders have rank NONE.
- A second card's names: `varenderD129h264enc`, `nvh264device1enc`, `amfh264device1enc`, `qsvh264device1enc`,
  counted within one maker. The card is told by `device-path` (VA, QSV on Linux), `adapter-luid` (AMF, QSV,
  D3D12); `nvh264enc` has only `cuda-device-id`.
- gst-plugins-rs `webrtcsink` goes by type and rank, which skips VA.

**Decision**: candidates come from the registry (type encoder, rank NONE and up), by a name pattern of the
families used today plus `lp` and device numbers. Each keeps today's check. The maker of a VA encoder is read
from its card (`/sys/class/drm/<node>/device/vendor`). Order: today's, then normal before low-power, then the
lower device number. The list keeps one encoder per format, so there is no new choice. `CAPTURAX_ENCODER` also
takes `nvidia`, `amd` and `intel`, for tests.

**Memory** (GST `sys/amfcodec`, `sys/qsv`, `sys/nvcodec`): AMF takes Direct3D 11, not 12; QSV takes 12 since
1.28; NVENC takes 12. A picture from the other card is copied through the processor, silently. `d3d12download`
gives Direct3D 11 memory on the graphics card. **Measured**: `d3d12download ! memory:D3D11Memory ! amfh264enc`
works, with no processor copy when picture and encoder are on the AMD card, and with one when they are not.

**Decision**: the capture works on **the encoder's card**. Windows Graphics Capture takes a screen of either card
from any device; desktop duplication (before 24H2) needs the screen's own card, so there the copy stays. A
session shared by a recording and a live keeps the card of the first. An encoder that takes no Direct3D 12 but
takes 11 gets `d3d12download` to 11. To be measured against the screen's card before it is kept (SC-002); on the
maintainer's PC the default does not change, since NVIDIA is also the default adapter. The preview keeps its card
and logs all of them.

**As built (T016)**: only the capture's Direct3D 11 device is chosen; GStreamer's `d3d12upload` and `d3d12convert`
change to the card of the first picture they get (1.28.8, `gstd3d12memorycopy.cpp:1408`, `gstd3d12basefilter.cpp:299`).
**Measured** with pictures of the AMD card, NVIDIA being the default: 10 of 10 copied on the card ("Copy 11-to-12"),
the first one whole. NVENC does not say its card: it gets the first of NVIDIA's. A card that is not there (its
identifier changes when its driver restarts) gives the default one.

**As built (T017)**: `d3d12_input` asks for Direct3D 11 memory after `d3d12download` when the encoder takes 11 and not
12; the rest is as before. **Measured** (1.28.8): 60 of 60 pictures of the AMD card copied on the card ("Copy
12-to-11"); AMD's encoder makes the same picture, byte for byte, as from system memory. With pictures of the NVIDIA
card it works too, with the copy through the processor. A screenshot of the recording needs `d3d11download`:
`d3d12download` links with Direct3D 11 memory and then refuses it (`not-negotiated`).

**Measured (T021)**: the choice of card loses no frame either way with NVENC, so **the encoder's card is kept**: with it
the other card does nothing. AMD's encoder lost frames in some runs and none in others, on either card: not the capture's
card (measurements.md). OBS (`texture-amf.cpp`, `check_preset_compatibility`) lowers AMF's preset a step at a time
(quality, balanced, speed) when the card's reported throughput is not enough; it checks once, at the start. **Ours (T021a)**: `balanced` always, which
costs nothing that shows (measurements.md); a check at the start would not see a card that slows down later.

**What others do**: Sunshine captures and encodes on the card whose screen passes a test
(SUN `display_base.cpp`); OBS uses one configured card and changes to WGC on a laptop with two.

## R4. Starting a capture (FR-005)

Sunshine tries duplication, then WGC (SUN `display_base.cpp:1036`). Ours goes only from WGC to duplication.
**Decision**: one try of the other way, whichever came first. Windows' error for the first goes to the log.

**As built (T018)**: from 24H2 on, the full-rate capture and then duplication; before, duplication and then
GStreamer's Windows Graphics Capture (about 60 a second). Only for a screen that never gave a frame; a window has one
way. If both fail the screen is missing, and the later tries, one a second, stay on the second way. The choice and the
hub are tested with simulated sessions; a real start failure, and the way before 24H2, were not seen on a PC.

**Corrected by the review (T052)**: a capture that starts and gives no picture for 4 s counts as a failed start too; the hub's `SILENT`,
under the 5 s after which the screen is told as failed, which start again for the second way. The 4 s are ours, from no source.

## R5. Rate and overload (FR-007, FR-008)

| Encoder | Peak | Buffer |
|---|---|---|
| NVENC | `max-bitrate` | `vbv-buffer-size`, as today |
| AMF | `lcvbr` with `max-bitrate` | none |
| QSV | `vbr` with `max-bitrate`, `low-latency`, `max-frame-size-i` and `-p` | none |
| VA | `target-percentage` | `cpb-size`; under 0.5 s it is ignored and becomes 2 s (`gstvah264enc.c`) |
| D3D12 | `max-bitrate` | none |
| x264 | as today | as today |

**Decision, corrected by the test (T010)**: 1 s can hold the peak **and** a full buffer, so 1.5 times as the peak
gave 1.65 on NVENC. Peak and buffer together are now 1.5 times: 4/3 of the bitrate and an eighth of a second for NVENC
and x264, the bitrate itself and 0.5 s for VA (its least). D3D12 has no buffer to set and passes 2 times in VBR, so it
uses `cbr`; NVIDIA's passes 3 times even so and is left out. In VA, `bitrate` is the target and the peak is
`bitrate` × 100 ÷ `target-percentage` (`gstvah264enc.c`); the code took it for the peak, so its files were 1.5 times
too big. A recording keeps 1.5 times as the peak. QSV and VA are not measured: no such hardware here. The test encodes
noise after a still picture and measures every 1 s window ([measurements.md](measurements.md)). A VA encoder that offers neither VBR nor CBR (some low-power ones offer only constant quality) is left
out: its bitrate cannot be kept.

**Corrected by the review (T052)**. With no buffer set, Intel's runtime takes one of 2 s (reported by a reviewer from
`mfx_h264_enc_common_hw.cpp`), so 1 s could pass the limit. A live now sets the most bytes a frame may have: a quarter of a second of the bitrate for a
key frame, 1.25 times its even share for the others. **Source**: `mfxstructures.h`, `MaxFrameSizeI` and `MaxFrameSizeP`: in bytes, for VBR, with small
overshoots possible; it recommends 2 to 4 times the share for the others, so ours is tighter. **Assumed**: that Intel's
encoders keep to it and the picture does not suffer. If false, a live there passes the limit or looks worse in motion. Proof: the peak
test on an Intel GPU.

**OpenH264 does not hold the limit** (measured, T052: [measurements.md](measurements.md)): up to 2.12 times. Its frame skip loses about 20 % of the
frames for no gain, and its buffer mode is far worse. It is used only where nothing else is, so it
stays, as an exception in FR-003 and FR-007 (maintainer, 2026-12-28).

**Overload**: OBS asks for more than 10 lost frames in a second and 0.1 % in total, and paints its statistics red
above 5 %. FR-008's 5 % over 10 s matches the red. The count is `appsrc`'s own `in` and `dropped`.

## R6. HDR (FR-010)

No monitor of the maintainer does HDR. The ARZOPA's EDID has an HDR10 block, but Windows reports HDR as not supported
on all five screens (`DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2`). T021 used a virtual screen instead.

| Project | HDR screen to standard range |
|---|---|
| OBS (`winrt-capture.cpp`, `color.effect`) | FP16, scaled by the white level, `x/(1+x)`: white falls to about 191 of 255 |
| Sunshine (`display_wgc.cpp`) | asks Windows for 8 bits: bright content is cut |
| GStreamer (`d3d12screencapturesrc`) | `reinhard` only for duplication, and cuts just above white; WGC is 8 bits |

None keeps both normal content and highlights. **Decision**: on an HDR screen only, the capture asks for FP16 and
a small shader of ours, on the same device, gives today's 8-bit picture: divide by the screen's SDR white level
(`DISPLAYCONFIG_SDR_WHITE_LEVEL`), leave everything under 75 % of white as it is, compress the rest with
`k + (1−k)·t/(1+t)`, `t = (x−k)/(1−k)`, on the brightest channel so that hues stay. White lands at 240 of 255,
grays up to 224 are exact. The pool is made again when HDR is switched. This is custom media code
(constitution III): no element does it. Before 24H2 screens keep duplication with GStreamer's `reinhard`, noted
as less good.

**As built (T019)**: HDR is read as OBS does (`IDXGIOutput6`, color space G2084; looked up again when the DXGI factory
is stale), and the white level every 250 ms by the capture's watcher, for a window on the screen it is on. OBS ends the
capture when HDR changes; ours makes the pool again, for a new white level too, so that a still screen should not keep a
picture drawn for the old one. The shader runs with GStreamer's device lock and `ID3D11Multithread` held, because
elements and encoders share the device's context. If it cannot be made, the capture stays in 8 bits, bright content cut.
The tests run the shader itself on Windows' software renderer. **Not seen on a real HDR screen**: that Windows' half-float
pictures can be bound to the shader, that a pool made again gives a picture of a still screen, and that the factory goes
stale when HDR is switched. Before 24H2 nothing changed: `reinhard` was already set, for duplication only.

**Seen (T021)**, on a virtual HDR screen: the three open points above hold (the shader takes Windows' pictures, a still
screen follows every change, the factory goes stale). **Fault found**: a window that leaves an HDR screen is dark for up
to about 0.4 s, because the white level is read only every 250 ms and the old one is used until then.
**Fixed (T021b)**: with each picture of a window its monitor is compared with the known one (a cheap call), and a change is
followed before that picture is drawn; half-float pictures left over on a standard screen are drawn with white at 1,
and 8-bit ones left over on an HDR screen, which Windows has cut, are dropped: the last picture stays meanwhile.

**Preview**: the surface picks `Bgra8Unorm` or `Rgba8Unorm` by name instead of "the first that is not sRGB".
Without either (T020), the first that is not sRGB is still taken.

## R7. Capture cards (FR-011, FR-012, FR-015)

**FR-011 mostly works already.** GStreamer's `mediafoundation` provider makes a second pass over DirectShow
filters, and its source opens them (GST `sys/mediafoundation/gstmfdevice.cpp`, `gstmfcapturedshow.cpp`).
**Measured**: `capturax --list-devices` lists "Camera (NVIDIA Broadcast)", which exists only there, with its
modes. What that path lacks: MJPEG and P010, color information, cards registered as Plug and Play but missing
from Media Foundation (no example known), and arrival of a filter while the app runs.

GStreamer's `dshowvideosrc`, the diagnosis's suggestion, is "unstable and unmaintained for many many years" by
its own authors. **Decided** (maintainer, 2026-12-27): keep GStreamer's path, prove it end to end (picture, recording,
live, sound), list the four limits, and write no DirectShow source of our own. If the path fails a check, the
decision is taken again.

A device is listed once: a DirectShow entry is left out when a Media Foundation device has the same name and
vendor and product numbers (Chromium's rule). Its sound pairs by name when it is a program's filter (`@device:sw:`), which has no hardware
path. A driver's (`@device:pnp:`) has one, after that prefix, and pairs by it like the others (T052). **Assumed**: that
Windows takes that path as it takes Media Foundation's; if not, it pairs by name as before. Proof: such a card, which is not here.

**Ranges**: OBS shows a fixed list with no filter. Ours: 640×480, 720×480, 720×576, 800×600, 1024×768, 1280×720,
1280×960, 1280×1024, 1600×1200, 1920×1080, 1920×1200, 2560×1080, 2560×1440, 3440×1440, 3840×2160, 4096×2160,
those within the range and on its step, plus the largest. V4L2 gives frame rates measured at the smallest size,
so a listed rate may fail: the failed state, as the spec says. Test: `vivid` with HDMI inputs, which reports a
stepped range while it streams (`v4l2loopback` stops doing so).

**As built (T024)**: beside the range V4L2's caps name the input's own size, `{ 1280, [ 16, 16384 ] }`, so that size is offered
too, common or not. A range's step counts from 0 in GStreamer (multiples), not from its smallest size.

**Threads**: `videoconvert` and `videoscale` have `n-threads` (default 1); `videobalance`, which maps full range
for the recording, has none. **Decision**: up to 4 threads for the preview's conversion and 0 (all) for the
portal's. The balance is measured at 2160p60; over 4 ms a frame, a table applied on several threads takes its place.

**As built (T025)**: the balance took 5 to 10 ms, so the table is in, in `rayon` tasks of 64 rows on up to 8 threads, all planes in one wait. GStreamer
splits its own conversions by rows too (`GstParallelizedTaskRunner`), but its Rust bindings do not offer that runner;
`rayon` was already compiled for Slint. The recording's and live's `videoconvert` takes all threads for every input, not
only for a change of matrix: YUY2 and BGRx took 7 and 10 ms on one.

## R8. Color (FR-013, FR-014)

- With nothing declared, UVC 1.5 (3.9.2.6) says BT.601. OBS on Windows offers Default, 601 and 709 per device.
- **Decision**: one stored choice per device, shown wherever Color range is (preview and Record), as it describes
  the card and not its use. It replaces the declared matrix in `matrix_for`, before any consumer reads it. A
  change during a recording or live sets new caps on its `appsrc`; `videoconvert` follows and the encoder sees no
  change. **Proven** (T026, GStreamer 1.28.8): with x264, OpenH264, NVENC and AMF, at the input's size and scaled,
  in both directions and both ranges, the picture changes at the very next frame into what a recording made in that
  matrix holds, no frame is lost, and the encoder gets no new caps. x264 alone starts the new color with a key frame,
  its scene detection by all signs, as its caps do not change.
- **As built (T028)**: the choice reaches the session as `ColorChoice { range, standard }`; `SessionEvent::Matrix` tells a
  change after `Playing`. A card that sends RGB has no standard: our own conversion to NV12 writes the matrix, so the
  choice is ignored there. The same holds for a JPEG decoded in 4:4:4, which `videoconvert` turns into BGRx; no such
  device is known here. Bars at 75 % stay within 3 of 255 with the right standard, in both ranges.
- **As built (T029)**: matrix and range go together to the recorder on a change of either, and once more when its pipeline
  is built: a change between Start and then found no pipeline and was lost (the range's too, before). Bars at 75 % are
  within 6 of 255 in a file and in a live's stream after the change.
- **As built (T053a)**: those 6 passed SC-006's limit. In 8 bits `videoconvert` cuts the rest of each product off (**source**:
  GStreamer 1.28.8, `video-orc.orc`, `video_orc_matrix8`: `mulhsw`; `video-converter.c:1167`: `>> SCALE`), up to 4 of 255
  (**measured**). A YUV input in another matrix than the output's now goes through `AYUV64`, where the same cut is of 1 in 65536: 1 of
  255. `Y444_16LE` in between gives the same values and is slower on NV12 and YUY2.
- **Auto range**: no project found with repeated evidence; the rule is our own (FFmpeg's `colordetect` has a 0.1 % that
  means something else: how far a value may pass the limits, R13 CAP-4). Ours:
  0.1 % under 16 in **3 samplings in a row** (1.5 s) makes it Full; a new mode, or a signal that comes back,
  starts again.
- **As built (T031)**: the first sampling is at the first frame, so Full comes 1 s after it at the earliest. A signal
  that comes back needed no code: **No signal** ends the session, and the new one has a detector of its own. A choice by
  hand in between also starts the count again.

## R9. Sound (FR-023 to FR-027)

**Resampler, computed** from today's cubic: 15 kHz falls by up to 1.2 dB, its image is only 18 dB down, and
192 → 48 kHz lets ultrasound in at full level. FR-024's limits are missed, so it is replaced.

**Decision**: a windowed sinc of ours (Kaiser), 24 taps × max(1, input rate ÷ output rate), 256 phases with linear
interpolation. Computed: 15 kHz within 0.01 dB, images and aliases under −66 dB, 0.27 ms of delay at most. The
length must grow with the ratio: Chromium's fixed 64 taps give −38 dB at 192 → 48. **Alternative**: `rubato`
(MIT, maintained) meets it with a hand-set length, but works in blocks and is one more dependency for 60 lines.
**As built (T032)**: Kaiser 6.2 and a transition of 0.17 of the slower rate, ending at its half: 15 kHz within 0.04 dB,
the rest under −64 dB, at most 0.29 ms of delay (0.21 ms more than the cubic at 48 kHz). The price of so few taps:
18 kHz falls by about 5 dB between 44.1 and 48 kHz (about 1 dB from 96 to 48). At the same rate, the usual case, the cut is at half
the rate: a whole position gives the sample itself, and the treble stays. The bridge's `wait_ms` leaves out the
frames kept only for the filter. **Corrected by the review (T052)**: a rounding made it read one frame past the received ones after about 83
minutes of 3 ms packets, and that source's track stopped. The fault is older than this spec.

**Channels**: a matrix from the real positions (WASAPI `dwChannelMask`, PipeWire's list; the standard layout when
there is none): center and surrounds at −3 dB (ITU-R BS.775), low frequency left out of stereo, then divided by
its largest row so nothing can distort. 5.1 content is then 7.7 dB quieter in stereo, 7.1 with everything 9.9 dB.
FFmpeg does so for whole-number output; PipeWire does not and mixes the low channel in, so neither is copied whole.
**As built (T033)**: `Layout` in `crates/audio/src/layout.rs`, the speaker of each of the first 16 channels, travels in both
`Format`s. A single channel is always `Mono` (Windows calls it front center). A mask of 0, and PipeWire's numbered `AUX`
channels (Pro Audio profile), count as no positions. PipeWire's places without a Windows name go to the nearest one on
their side. The standard layout of 3 and 5 channels has no low-frequency one: a wrong guess would silence a channel in stereo.
**As built (T034)**: `Matrix` in the same file. A channel the output has goes there unchanged; the others go to the
speakers that stand in for them, at −3 dB. As in FFmpeg (`libswresample/rematrix.c`) and Chromium
(`media/base/channel_mixing_matrix.cc`), a 5.1's back and side pairs are each other's at full level, and at −3 dB only when
the input has both. Front of center and top channels follow Chromium's −3 dB (FFmpeg: 0 dB for some). A channel with
no known place is left out, as FFmpeg does with an unused one: nobody knows its side. An output whose
names leave out the front pair is taken as the standard one, so that no sound is lost. Stereo in mono is half of each side, as before.
Mono in a surround output now plays in the front pair only, not in every speaker.

**A Linux app's surround (T052)**: a link has no gain, so 5.1 linked into a stereo sink could distort. The capture's sink now has the seven surround
places, mixed by the same `Matrix`, and a pair of its own (`FLW`, `FRW`) that a stereo or mono app is linked to, unchanged.
Measured on the Linux PC: a 5.1 app with every channel at full level comes at -2.3 dBFS, a stereo one at -0.1, as before. With
`AUX0` and `AUX1` as the pair the stereo app was silent.

**Old Windows** (FR-025): Microsoft documents build 20348; OBS uses 19041 because it works there. **Decision**:
19041, read with `RtlGetVersion`, and an activation refused as not supported counts the same.
**As built (T035)**: "not supported" is `E_NOTIMPL` or `ERROR_NOT_SUPPORTED`; any other error is a failure, tried again as before.
A build under 19041 opens no capture; after a refusal the next capture still tries, and one that opens makes it available
again. A saved System or app keeps its track, silent, so the track numbers stay those the panel shows. In the list the
reason takes the room of the volume and of **Choose apps**; a saved app can still be moved and removed.

**PipeWire without sound** (FR-026): Ubuntu 22.04 uses it only for screen sharing (its own test plan). The sign is
no output and no input listed after the first full list. `org.pulseaudio.Server` tells nothing: PipeWire claims
the name too. A PC with no sound card has PipeWire's dummy output.
**Checked** on the Linux PC (WirePlumber 0.5.21, 2026-12-28): with every card's profile off, WirePlumber lists `auto_null`
at once, so such a PC does not show the notice. A restart of the sound services leaves the list empty for about 30 ms: the
notice may show for that moment, and no delay was added for it.
**As built (T036)**: `NoSound` is said after each connection's full list and at every change. In the preview it is a state of
its own; what was chosen waits as any missing input and opens when it is listed. In the panels the reason takes the place
FR-025's has, on System, the apps, **Add app** and **Add device**; a saved System or app keeps its track, silent.

**Quantum** (FR-027), **measured** on the Linux PC, silence for 14 s with 8 processors:

| Buffer | Busy processes | Gaps |
|---|---|---|
| 128 | 0 | 0 |
| 128 | 16 | 0 |
| 128 | 64 | 2 |
| 256 | 64 | 0 |

One short run each. PipeWire's real-time priority protects it at any normal load. **Decided** (maintainer, 2026-12-27):
drop FR-027, by its own rule. If a tester reports gaps, `pw_stream_update_properties` changes it with no reopening.

## R10. Linux desktops (FR-028, FR-029)

- **Sharing only through graphics memory** (FR-028): no such desktop was found. Hyprland, wlr, KWin, GNOME and
  gamescope all offer shared memory in their current sources. **Decided** (maintainer, 2026-12-27): dropped.
- **Tray**: `ksni` with `assume_sni_available(true)` stays alive with no panel and registers when one comes. The
  version used (0.3.7) can miss one that comes in between; 0.4.0 watches first. **Decision**: update to 0.4.
- **Screens on**: Firefox goes ScreenSaver, PowerManagement, portal, GNOME, X11, Wayland, moving on after a
  failure. The GTK portal may say yes and do nothing without a screen saver service, so Chromium always asks X11
  too. **Decision**: ScreenSaver, else GNOME SessionManager, else PowerManagement (added in T048), else the portal; and always
  `XScreenSaverSuspend` on X11 (it also stops the display's power timer) and today's Wayland inhibitor.
- **Folder**: the portal exports `FileChooser` only with a backend, so reading its `version` tells. Then `zenity
  --file-selection --directory`, then `kdialog --getexistingdirectory`, else today's text. A cancel is a cancel.
- **Shortcuts**: `GlobalShortcuts` is told the same way. KDE, Hyprland and GNOME 48 have it; wlr, COSMIC and GTK
  do not.

**As built (T046)**.

- `ksni` 0.4.0 follows the watcher's name before it registers (source: `src/service.rs`, `run`, "Subscribe before
  registering/querying so changes during initialization are not lost"). 0.3.9 still registers first and follows after
  (source: its `src/service.rs`, `run`), so staying on 0.3 would not do.
- The icon is made with Keep in tray on, panel or not. A thread of ours (`tray::watch`) follows the owner of
  `org.kde.StatusNotifierWatcher` and tells the app. `ksni` tells the same, but only while there is an icon: with Keep in
  tray off, the setting would stay hidden until a restart. While there is no panel, closing the window quits.
- An icon that could not be made is tried again when a panel comes.
- 0.4 needs `zbus` 6; ours and Slint's stay on 5, so both are compiled on Linux: 6 new packages in `Cargo.lock`.
  Licenses and bans pass. `zbus` 6 is held at 6.9.0 or later in `Cargo.lock`: before it, RUSTSEC-2026-0724 (a message can cut the
  program off from D-Bus).
- Measured: `crates/platform/tests/tray.rs`, on a bus of its own with a stand-in panel: a later panel, a restarted one, and
  40 panels started at different moments of the icon's start, none missed. On the Linux PC (`scratch/t046-app.sh`,
  `scratch/t046-click.sh`), the app: in Plasma's tray, a click with a token raises the window and the menu's Quit quits, both
  sent over D-Bus and not with the mouse; on a bus of its own, the icon registers with a panel started 6 s later and again
  after it restarts.

**As built (T047)**.

- The other programs wait too (source, read 2026-12-28). KeePassXC (`src/gui/MainWindow.cpp`, `updateTrayIcon`, at `e3497815`): "Try to
  show tray icon after 5 seconds, try 5 times. This can happen if KeePassXC starts before the system tray is available".
  Nextcloud (`src/gui/main.cpp`, at `39c8fea7`): 1 s, or up to 31 s on Xfce, then its window (not when started in the background), and the icon tried again 10 s
  later. Ours is told by the bus instead of asking again, so the icon comes at any time and the wait ends at once.
- The 10 s are ours (**assumed**): no source gives a time that suits every desktop. Too short, the window opens at sign-in and the
  icon still comes; too long, only a desktop with no panel waits more. Proof: a sign-in timed on each desktop.
- Only a start with the system waits, with Keep in tray on and its icon made. A window asked for meanwhile (a second start) ends
  the wait. A panel that comes and goes again within the 10 s also ended it.
- After the wait the window opens as in a start by hand, Start in fullscreen included, and only then the device opens.
- Measured on the Linux PC, the app on buses of its own (`scratch/t047-app.sh`, `scratch/t047-shot.sh`): panel at about 4 s, no
  window; never, the window 10.0 s after the wait began, seen drawn on Plasma; at about 19 s, the window and then the icon; by
  hand, the window at once. No capture device was on that PC, so the device opening after the wait was not seen in the app.

**As built (T048)**. Sources read on 2026-12-28; each commit is the file's last.

- Firefox (`widget/gtk/WakeLockListener.cpp`, `0f01d6e9`): one way at a time, "Non-recoverable DBus error. Switch to another wake
  lock type"; a reply of the wrong type counts as a failure. Chromium (`power_save_blocker_linux.cc`, `7cdbe99a`): GNOME, else
  ScreenSaver, and X11 beside them always. SDL (`SDL_dbus.c`, `ca52bfc0`): ScreenSaver, else the portal.
- **PowerManagement is in the chain**, which the plan left out. Xfce's own programs offer no ScreenSaver: its screen saver is
  `org.xfce.ScreenSaver` (`gs-listener-dbus.c`, `f47ff3dd`). Its power manager takes PowerManagement (`xfpm-inhibit.c`,
  `c9adad1e`), and with it stops the display timer, the screen saver and the sleep for inactivity (`xfpm-power.c`,
  `inhibited_by_some_means_changed`; `xfpm-manager.c`, "power manager is currently inhibited, action ignored"). X11 alone
  would not stop that sleep.
- **The portal is last**, unlike Firefox's: it returns its handle also when the backend failed (`desktop-portal/inhibit.c`,
  `a1eec24d`), and the GTK backend says yes before it asks anyone (`src/inhibit.c`, `db73db8e`). A way after it would never be
  tried. Its later `Response` is not read: there is nothing left to move on to.
- MATE and Cinnamon also own `org.gnome.SessionManager` (`mate-session/main.c`, `csm-manager.c`).
- X11: the extension's 1.1 is asked for, as both browsers do. The server ends the suspension with the connection ("if the client
  disconnects without reenabling it first", `Xext/saver.c`). GNOME and Xfce drop a hold whose program goes, too. Under Wayland
  the X server is not asked.
- As in the browsers, a service that restarts during a hold is not asked again.
- Measured on the Linux PC (`crates/platform/tests/display_hold.rs`): each service missing or refusing, on a bus of its own with
  stand-ins whose signatures come from the sources above (25 runs, none failed); on an Xvfb 21.1.26 with a 1 s screen saver, an
  ignored test: it starts before the hold and after it, not during it. Four faults put in the code were caught.
- **Assumed**: that a real Xfce, GNOME, MATE or Cinnamon keeps its screens on; only their sources were read. If false, the screens
  turn off there during a preview, a recording or a live. Proof: each desktop with a 1 minute timer.

**Corrected by the review (T052)**: Wayland's inhibitor is held during a recording or a live too, not only while a device plays in sight: on
Sway nothing else holds the screens. It works only while the window is in sight, so there the screens may turn off with the app in the tray.

**As built (T049)**. Sources read on 2026-12-28; each commit is the file's last.

- SDL (`SDL_unixdialog.c`, `5f086e76`; `SDL_zenitydialog.c`, `5693b1c6`): portal, else zenity. rfd (`xdg_desktop_portal.rs`,
  `8cf47a07`): the same. Chromium (`select_file_dialog_linux_portal.cc`, `06def975`): portal, else its own dialog, on KDE
  `kdialog` (`select_file_dialog_linux_kde.cc`, read at 130.0.6723.58).
- **The portal needs version 3**: `directory` "was added in version 3" (`org.freedesktop.portal.FileChooser.xml`, `9c77482c`); an
  older one would pick a file. Chromium asks for 3 too (`kXdgPortalRequiredVersion`).
- **Response 2 is a failure, not a cancel**: the portal answers it when its backend failed (`file-chooser.c`, `68809391`, "Backend
  call failed"), and Chromium then opens its other dialog. Cancel and the window's close button are 1 in the GTK backend
  (`filechooser.c`, `7fe3fd17`); KDE's cancel is 1 too (`src/dbushelpers.h`, "Cancelled = 1").
- **`pick_folder` returns nothing** and answers later, "no picker" included (the plan had it return false): reading `version`
  can make the bus start the portal, up to 5 s that would hold the window still.
- zenity: a folder to start in ends with `/`, and "/" goes as "/./" (SDL; rfd's `zenity.rs`, `88b78d1a`); the user's environment
  can change its exit codes (`util.c`), so they are set. A cancel is exit 1 in both programs (`util.c`; `kdialog.cpp`, `39f43824`).
  On X11 both get the window's id; zenity 4 ignores it ("DEPRECATED; does nothing").
- The programs start in the nearest folder that exists; the portal gets the folder as before.
- Measured on the Linux PC: stand-ins on a bus of its own (`linux/files.rs`, 40 runs, none failed; four faults put in the code
  were caught); the real zenity 4.2.2 and kdialog on a private X server (`scratch/t049/real.sh`): start folder with a space and
  accents, choice and cancel, as read above. With no display kdialog aborts and zenity gives 1, a cancel; the app has one.
- Not tried: the whole path in the app, from **Change** to the row's text (quickstart 10).
- **Assumed**: zenity 3 (older distributions) behaves as 4 here; only 4 was run. If false, its dialog could start in another
  folder or not be owned by the window. Proof: a run on a distribution that has it.

**As built (T050)**. Sources read on 2026-12-28; each commit is the file's last.

- The portal has `GlobalShortcuts` only with a backend for it (source: `desktop-portal/global-shortcuts.c`, `7e77ea95`,
  `init_global_shortcuts`: "if (impl_config == NULL) return"). wlr, GTK and COSMIC list none and Hyprland does (source: their
  `.portal` files, `1c62820c`, `a3de6baa`, `74a0f0ee`, `220c58cb`).
- Chromium asks for `version` and takes any failure as "not available" (source: `components/dbus/xdg/portal.cc`, `436f4a77`,
  "0 means the interface is unavailable"). Ours looks at the error, since the text gives a reason: no such interface, or no portal,
  is the desktop; a time limit, a portal that does not start or a refused session keeps today's text.
- The error for a missing interface is `InvalidArgs` (source: GLib `gdbusconnection.c`, `9909858a`, "Fail with DBUS_ERROR_INVALID_ARGS
  if there is no such interface registered"; measured: xdg-desktop-portal 1.22.1). For a missing portal it is `ServiceUnknown`
  (measured: dbus-broker 37, `scratch/t050/real.sh`). `UnknownMethod` is GLib's for a path with nothing on it (source: the same file).
- Asked while the portal starts, it does not answer too early: it waits for its parts first (source: `xdp-context.c`,
  `58e715e4`, `await_pending_inits`). Measured on 1.22.1 with a backend that needs 1 s to start: the first answer, at 1.15 s, was
  right in 3 of 3 (`scratch/t050/slow.sh`); with KDE's, 3 of 3 (`race.sh`).
- Measured on the Linux PC: a stand-in portal giving each error (25 runs, none failed; three faults put in the code were caught);
  the app started with the real portal and only the GTK backend logs "no global shortcuts on this desktop"
  (`scratch/t050/linux.sh`). The text itself was not looked at in the window.
- **Assumed**: a real Sway, COSMIC or older GNOME answers as the real portal did with only the GTK backend. If false, the text there
  has no reason, as today. Proof: a run on one of them.

## R11. The live (FR-016 to FR-022)

**Page**. hls.js grows its delay by stall and never shrinks it; dash.js holds the normal speed after a stall until
half its delay is buffered; WebRTC sizes it by how late data comes. **Decision** (rules in
[contracts/viewer-delay.md](contracts/viewer-delay.md)): grow by 1.5 times or by the stall's length, shrink by the
same factor each 30 s, thresholds move with the target. On a full memory: free what was played, append again, and
only then load again (hls.js).

**As built (T037)**. Simulated, the rules as first written did not stop the stops (up to 55 in 3 minutes): the target
rose, but nothing made the page fall that far behind, and lowering it each 30 s whatever the network brought the stops
back. The others do both: below its delay, dash.js (`CatchupController.js`), Shaka (`minPlaybackRate` 0.95) and ExoPlayer
(0.97) play slower than 1x; ExoPlayer's `DefaultLivePlaybackSpeedControl` lowers its delay only to what the buffer seen
allows. Ours: 0.92, the mirror of 1.08, so that a rate with no effect is told the same way, and only after a stall, so a
steady network keeps today's actions (120,000 looks compared with the earlier code). iOS ignores the rate: one jump back.

3 minutes, pieces of 0.1 s, 200 random runs each; runs with more than 3 stops or one after the first minute:

| Delays up to 0.5 s | Rate works | Rate has no effect |
|---|---|---|
| any, evenly spread | 1 | 1 |
| mostly short | 17 | 6 |
| rising and falling slowly | 0 | 2 |
| 3 % of the pieces 0.5 s late | 4 | 0 |
| 0.5 % of the pieces 0.5 s late | 155 | 39 |

The last row cannot be met: a first long delay after a quiet minute always stops a page 0.3 s behind. From 1.5 s, a
steady network is back at 0.3 s within 4 minutes.

**As built (T038)**. The browser's `waiting` is a stall only when the playhead has moved 0.05 s from where the load or a seek
put it, with the page in sight, not paused and not seeking; `playing` ends it. Tried with the page's own player in Chrome
and Firefox, no window, against a server that delays or leaves out pieces (`scratch/t038n/run.sh`):

- **A slow viewer's skip froze the page for good**, in both, since the direct link: the playhead stops 0.02 to 0.05 s before
  the hole and neither browser crosses it, while our jump waited for a playhead outside the buffer. Now contract rule 9 (hls.js
  also jumps holes by itself). The page plays again at its first look after the later piece comes.
- Firefox may stop up to 0.004 s past the buffer's end: that was taken for outside it, and replayed the last 0.3 s.
- 0.7 s without data: target 0.3 to 0.8 s, and no stop at the same delay 8 s later. 4 s without data: loaded again, target
  kept. Steady: 0.3 s throughout.

Safari was not tried.

**As built (T053b)**. In the real app Chrome stopped after the first minute, for longer each time, with data ahead. Three causes:

- Chrome stops with about 0.1 s still ahead (**measured**: 0.10, 0.09 and 0.10 s): the sound it already took is not all heard.
- After each stop it asks for twice as much before going on, from 0.2 s up to 3 s, until a seek (**source**: Chromium 159.0.8154.112,
  `media/filters/audio_renderer_algorithm.cc:478`: `playback_threshold_ = capacity_ = std::min(2 * capacity_, max_capacity_)`, called at an
  underflow by `media/renderers/audio_renderer_impl.cc:1560`; line 404, at a flush: "so growth triggered by underflows doesn't
  penalize seek time"). `latencyHint` would fix it, but it is an experimental feature (`html_media_element.idl:78`).
- Ours: a step down could leave 0.15 s ahead, almost nothing there, and a raised target with little ahead waited for the next stop.

Now a margin that must stay ahead, `min(0.25, target − 0.15)`, for a step down and, when a raised target has less, for a step up before the
stop (contract rules 4 and 11); and a stop that goes on with 0.35 s ahead for 3 looks gets a seek in place (rule 12). Shaka does as much
by default: after 1 s stalled it seeks 0.1 s on (**source**: v5.4.0, `lib/media/gap_jumping_controller.js:411`, `stallThreshold: 1`,
`stallSkip: 0.1`); hls.js 1.7.5 also seeks 0.1 s on, only near a hole (`gap-controller.ts:697`). Ours skips nothing, as what Chrome
needs is the flush, and comes sooner, as 0.35 s ahead is already more than a fresh start needs. This also covers LIV-35.

Simulated as Chrome behaves, looks out of phase with the pieces, 60 runs of 3 minutes: with more than 3 stops or one after the first minute, 12
before and 0 now for delays up to 0.5 s; 31 and 3 with 0.2 s more on 1 piece in 100; 39 and 24 for a rare single delay, which cannot be
met. The delay is 0.07 s more in Chrome and 0.25 s more in Firefox on such a network. The looks out of phase showed a fault of the first
version: with a fixed margin of 0.25 s, 40 of 60 never came back to 0.3 s on a network steady again; now all do, within 138 s.

**After an independent reading of the sources (T058)**, three corrections. (1) A stall that outlived its one seek had no way out while
data came (`main` jumped from 1 s ahead): now a jump each 2 s, as long as hls.js waits before it acts on a stall with data
(**source**: v1.6.13, `src/config.ts:383`, `highBufferWatchdogPeriod: 2`; it nudges up to 3 times, `nudgeMaxRetry: 3`, then gives an error).
Repeating the jump with no end is ours. No browser was seen staying stopped after the seek (**assumed**: that the jump helps one that
does). (2) A pause counted as quiet time and lost the raised target. (3) The little ahead just after a stall held the first step down for 60 s; now 30.
Simulated, 150 runs of 6 minutes each: delays up to 0.5 s, no stop after the first minute, before and after; with 0.2 s more on 1 piece in 100
(invented), Chrome's runs with a late stop go from 16 to 25, and from 38 to 35 where the rate has no effect: the price of (3).
A fourth, two changes of the matrix in a row during a negotiation (SC-006), is no fault: GStreamer chooses the format again, no
frame lost (**measured**: `a_matrix_change_during_a_negotiation_ends_nothing`).

Where the rate has no effect (iOS) only rule 12 is new; its simulated stops are as before (9 of 60 bad with looks out of phase). Not tried on Safari.

**Appending**. Queued pieces are joined up to 1 MB; no player was found doing it, and the
standard allows any split. Chrome holds 150 MB of video, 15 to 80 on small phones; what is kept behind goes from
10 s to 3 s.

**As built (T039)**. `takeJoined` and `freeBefore` in `viewer/src/append.ts`. A removal goes on to the next key frame, by the
standard; the live has one each second, so what is removed up to 1 s behind ends at the playhead at most. With nothing that
old, the live is loaded again at once: the same data would be refused again. Tried in Chrome and Firefox, no window, with a
refusal made by the test page, not a memory really full (`scratch/k39n/run.sh`): one refusal, the same data goes in next and
playback does not stop (the earlier code loaded again, stopped for 0.5 to 0.8 s at least); two in a row or another error, one new load. 0.7 s
of late data went in one append of 27 KB. Safari was not tried.

**Router** ([contracts/router.md](contracts/router.md)):

- Several: Tailscale prefers the default gateway without discarding others; miniupnpc then asks for connected
  with a public address. Both, in that order.
- 718: the standard says a repeated request must succeed and 718 means another client, but miniupnpd also gives it
  for other refusals. The router is asked who has the port.
- Again every 60 s: Transmission does so. libtorrent does not retry refusals.
- Address change: Tailscale releases and asks again; ours does at the 30 s gathering.
- CGNAT: no project compares the two addresses; RFC 6598 (5.1) describes the case. A VPN gives the same sign, as
  FR-021 says.
- IPv6: a router whose firewall is off (`GetFirewallStatus`) lets everything in: no opening is needed and **no
  tag** shows. miniupnpd refuses an opening asked from another address than the one to open; our requests go by
  IPv4, so it refuses them (known, direct link R14). FR-022 makes that visible.

**As built (T041)**. `discover` in `crates/live/src/upnp.rs`. The gateway is known by the address in its description's URL.
Each description is read on its own thread, so a device that hangs does not hide the router. The others are asked, side by
side, only when two or more answer without the gateway; one that does not tell its state counts as not connected, as in
miniupnpc. `Up` counts as connected, also from there. `GetFirewallStatus` and `GetStatusInfo` are written from miniupnpd's source.

**Lease refused with 402 (T041a)**. Tailscale asks again with no lease on 725 and on 402 (`net/portmapper/upnp.go`, opened
2026-12-28; its issues 7377 and 15223, a TP-Link ER605 and an ARRIS NVG578LX). Ours did it only on 725 and showed
**Port closed**, with those two answers already in its test data. On renewals: Tailscale at half the lease, libtorrent at
three quarters (`src/upnp.cpp`), ours at a third.

**As built (T042)**. `Keeping` in `app/src/features/live/router.rs`: one step at a time, each thing with its next time, the
clock given by the caller, so the tests run hours of a live at once. A 718 for this PC's own mapping counts as made and is asked
again every 60 s, not 20 minutes: the router did not renew it, and it could end between two renewals. The port and the
internet address are told together: a router told without its address would start the lookup outside. A failure that repeats is logged once.

**As built (T043)**. Each gathering of Access during a live, the 30 s one and the others (T052), tells the PC's IPv4, IPv6 and gateway (`Note::PcAddresses`), and `Keeping::follow` compares
them. Each opening keeps the router that made it. **Source**, opened 2026-12-28:

- Tailscale (`net/portmapper/portmapper.go:341`, main at b3c6c817): `if gw != c.lastGW || myIP != c.lastMyIP || !ok` it releases the
  mapping and forgets the router. Ours too searches again on a new IPv4, not only on a new gateway: another network may give its
  gateway the same address. Different: with no address for a moment (`!ok`) Tailscale lets the mapping go; ours does nothing (contract).
- libtorrent (`src/session_impl.cpp:2194` and 2359, RC_2_0 at 719fd83b) closes the mapper of an address that went and starts one for
  the new, on the system's notice. Sunshine (`src/upnp.cpp`, master at a8168c25) searches and maps again at each refresh, with no
  removal of the old address's.
- miniupnpd (master at 070420de): a port mapped to another address is refused (`upnpredirect.c:447`), so the old one goes first. In its
  secure mode `DeletePortMapping` refuses a request from another address than the mapping's (`upnpsoap.c:1107`): 606, or 714 when
  built for IGD 1. There the port stays the old address's until its lease ends, an hour at most, and IPv4 shows **Port closed**
  meanwhile, asked again every 60 s. A 714 there is not taken as closed: it stays recorded (T052). Nothing the PC sends from its new address changes that; another external port would (LIV-8), which has no place in the roadmap.

**As built (T044)**. `look_up`, `network_changed` and `router_said` in `app/src/features/access/logic.rs`. The router's link never waits
for the lookup. An address looked up counts only for the network, and the router's internet address, it was made with: compared
with a newer one of the router's, T045 would show a false **VPN/CGNAT**. After a change of network the router's state is told again even
when equal, since Access forgot it.

**As built (T045)**. `links` in `crates/live/src/links.rs`; `State::ipv6_unconfirmed` in `app/src/features/live/router.rs`. IPv4's link
keeps the router's address when the two differ: with a VPN on the PC, it is the one that works. No IPv6 tag shows before the
router's first answer about IPv6. **Source**, opened 2026-12-28: miniupnpd (`upnpsoap.c`, master at 070420de) answers `AddPinhole`
with 702 when its firewall is off (`CheckStatus`, line 1806: `if (GETFLAG(IPV6FCFWDISABLEDMASK))`), and `GetFirewallStatus`
gives `FirewallEnabled` from the same flag (line 1793). So the state is asked for after an opening that failed, not before.

**Assumed (T045)**: that other routers' `FirewallEnabled` 0 also means that everything comes in. False: an IPv6 link that does not open
shows no tag. Proof: a router of another maker with IPv6, its firewall off, and a try from outside.

**Assumed**: that a second try at each port request is enough for an old opening whose removal got no answer. False: it stays open until
its lease ends, or, with no lease, until the next start's cleanup. Simulated routers only: no router answers UPnP on the maintainer's network.

## R12. The diagnosis's claims that were wrong

| Claim | Fact |
|---|---|
| Only Media Foundation devices are listed | its provider lists DirectShow filters too (R7) |
| Use `dshowvideosrc` | unmaintained |
| QSV takes no Direct3D 12 | it does since 1.28 |
| AMD's H.264 stops near 4096 × 2176 | 4096 × 4096 here |
| `va`, `qsv`, `nvcodec` tell `vendor-id` | only D3D12 encoders do |
| OBS picks the monitor's card; Sunshine tone maps FP16 | a configured card; 8 bits |
| Process loopback needs 19041 by Microsoft | 20348; 19041 is OBS's finding |
| 16 to 32 taps are enough for every rate | only near 1:1; the length grows with the ratio |
| FFmpeg normalizes by default | only for whole-number output |
| Reopen PipeWire's stream for another quantum | it changes live |
| Hyprland and gamescope share only graphics memory | they also offer shared memory |
| AutoNAT and Syncthing compare addresses | they do not |
| Android's Chrome has far less video memory | the same, except small phones |
| libtorrent retries refused openings | only 725, 718 and 501 |

Not opened: the H.264 standard, iPhone's limits, how DeckLink and older Elgato or AVerMedia drivers register.

## R13. Our code against the sources (T051a)

201 techniques in six areas, each with its source and place in [source-comparison.md](source-comparison.md): 12 faults, 64
differences with no proven reason, 7 not verified, 25 of our own, 40 different for a reason, 53 the same. The faults and most of
the differences were read a second time on both sides; so were 15 of the "same" and "different-ok", drawn at random, and none
changed. The maintainer decided (2026-12-28): the ones below marked **fixed** in this spec (T051b), the rest in roadmap #10f.

**Fixed** (T051b): REC-1 and REC-2 (High asked of every encoder that has it), AUD-1, AUD-2, CAP-1, SCR-1 (`videocrop` follows the
mark), SCR-2, LIV-1, LIV-2, LIV-4 (the services of one router, by "Choice" rule 2) and LIV-5 (3 s for each request, as Tailscale's for
the description; one asked for within the search's 2 s is waited for). Of ours, **assumed**: the cleanup's 5 tries, 60 s apart; the
1 s a portal's first picture is waited for before its size is taken from the caps. Left out of LIV-2's table on purpose: the
ranges for documentation and other services, which no router gets and our tests use. Not tried on the real thing: GNOME,
AMD's profile, a Windows before 24H2, a router with two services, an app with 5.1 sound on Linux.

| Fault | What is wrong | Proof |
|---|---|---|
| REC-1 | NVIDIA's H.264 is Constrained Baseline: no profile is asked for, and `nvh264enc` takes the first by name | **reproduced** (GStreamer 1.28.8, our settings) and **measured**, below |
| AUD-1 | The preview's sound: input packets of 40 ms or more panic in `Bridge::pull` (`level - start` under zero); of 8192 frames, never start | **reproduced** with our crate, debug and release |
| LIV-1 | An opening with no lease is forgotten after a crash when its router does not answer yet: the port stays open | read |
| SCR-1 | GNOME: a shared window's `VideoCrop` is ignored, so it is stretched to the monitor's shape | read; no GNOME here |
| CAP-1 | Windows: a declared full range is lost when the device declares no matrix | read |
| AUD-2 | Linux: an app's 5.1 sound has its center only on the left | read |
| LIV-2 | 192.0.0.0/24 (DS-Lite), 198.18.0.0/15 and 240.0.0.0/4 count as public | read |
| SCR-2 | Before Windows 11 24H2: GStreamer's own change to WGC is not seen, so no ~60 FPS notice | read |
| CAP-2 | After No signal, a reopen that fails with another error is not tried again | read |
| LIV-3 | The page stays loading after a 503 that comes without `restarting` | read |
| PLA-1 | Windows: `ERROR_NO_DATA` ends the single instance listener, so a second app can open | read; the Windows error alone reproduced |
| PLA-2 | A settings file only locked is taken as damaged; defaults may be saved over it with no copy | read |

**REC-1 measured**: two game clips reduced to 720p60, about 10 s each, our recording settings, one frame in three compared.
High is better at every rate, and at 5 Mb/s it equals Constrained Baseline at about 15 % more or higher bitrate (interpolated).

| Clip, target | Constrained Baseline, PSNR / SSIM | High, PSNR / SSIM |
|---|---|---|
| gta, 3 Mb/s | 39.68 / 0.9586 | 40.56 / 0.9626 |
| gta, 5 Mb/s | 42.19 / 0.9750 | 43.05 / 0.9783 |
| gta, 8 Mb/s | 44.61 / 0.9849 | 45.40 / 0.9870 |
| ref, 3 Mb/s | 39.50 / 0.9644 | 40.64 / 0.9713 |
| ref, 5 Mb/s | 42.31 / 0.9795 | 43.35 / 0.9831 |
| ref, 8 Mb/s | 45.01 / 0.9879 | 45.88 / 0.9896 |

**Our notes that were wrong**: `colordetect`'s 0.1 % (R8, corrected); OBS's NVENC defaults in hardening R14 (it has lookahead, two
passes and B-frames on, REC-3). The weak profile was already seen on 2026-12-03 and left for a later task that never took it.

**With no outside proof**: the page's delay steps (tuned only in our simulation), the HDR curve, the Auto range rule, the preview
bridge's and the feeder's constants, the latency estimate's (one card).

**Not covered**: Intel encoders, GNOME, Windows 10 and hybrid laptops on real hardware; WirePlumber's and Firefox's capture code.
