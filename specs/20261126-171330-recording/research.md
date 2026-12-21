# Research: Recording

Decisions behind [plan.md](plan.md). Each item gives the decision, the rationale and the
alternatives. Facts marked **probe** were checked on 2026-12-01 (results below each item). Facts
marked **to probe** are checked by the first tasks, before the code that depends on them; each
names what changes if the probe fails.

Probed on 2026-12-01:

- Windows (maintainer's PC: RTX 5070 Ti, AMD Radeon iGPU), GStreamer 1.28.8 MSVC. Registered:
  `nvh264enc`, `nvh265enc`, `nvav1enc`, `nvd3d11h264enc`, `amfh264enc`, `amfh265enc`,
  `mfh264enc`, `d3d12h264enc`, `x264enc`, `openh264enc`, `svtav1enc`, `x265enc`, `mp4mux`,
  `isofmp4mux`, `d3d12screencapturesrc`, `d3d11screencapturesrc`, `audiomixer`, `avenc_aac`,
  `mfaacenc`, `voaacenc`, `d3d12convert`. Not registered: `amfav1enc`, the `qsv*` encoders,
  `d3d12h265enc`, `d3d12av1enc`, `fdkaacenc`.
- CachyOS (RTX 3050, i3-10105), GStreamer 1.28.8, PipeWire 1.6.10. Registered: `nvh264enc`,
  `nvh265enc`, `x264enc`, `openh264enc`, `svtav1enc`, `mp4mux`, `pipewiresrc`, `ximagesrc`,
  `avenc_aac`, `fdkaacenc`, `audiomixer`. Not registered: `nvav1enc` (Ampere has no AV1
  encoder), every `va*enc` (the VA plugin is not installed there), `voaacenc`. Portal
  `ScreenCast` version 6, cursor modes 7 (hidden, embedded, metadata), source types 7 (monitor,
  window, virtual). Only a Wayland session is installed (Plasma 6.8 has no X11 session).

## R1. Sharing a device between the preview and the recording

**Decision**: a device stays one capture `Session` (constitution III). The session's pipeline
gains a `tee` after the decoder and its conversion, right before the preview's appsink
(`source ! caps [! jpegparse ! decoder] [! videoconvert] ! tee`), so a tap gets the format the
session reports as `Playing` (the plan's `input_format`; `videoconvert` is there only for MJPG,
in passthrough, and for formats the preview does not upload). Its first branch is today's
appsink, unchanged and with no queue (same thread as before). A consumer that is not the preview
adds a **tap**: `queue leaky=downstream max-size-buffers=2 ! appsink sync=false drop=true
async=false` whose samples (the same `gst::Buffer`, no copy) go to the consumer's callback; the
queue counts buffers only (no byte or time limit: a 4K frame is over the default 10 MB), and its
`overrun` signals count the drops. Taps are added and removed while the pipeline plays (an idle
probe on the tee's request pad removes one; a tap's `reconfigure` events are dropped, so adding
it does not renegotiate the device). A session may have no preview branch at
all (the recorded device is not the preview's, or the preview is hidden): the preview's appsink
is then not linked to anything that presents.

The app gains a **source hub** (`app/src/sources.rs`): one open session per device, with a set
of consumers (preview, recording, and the live in spec #10). The preview state machine's `Open`
and `Close` commands go through the hub. The hub closes a session only when its last consumer
leaves (spec #6's plan: "Close becomes stop presenting while a recording holds the session").
Mode and color range cannot differ between consumers (FR-024 locks them), so one session always
fits all.

**Rationale**:

- The stack spike's T013 measured exactly this shape (a `tee` with an NVENC branch at 1080p60):
  no added latency and no dropped frames in the preview (findings.md T013).
- A leaky queue with 2 buffers means the preview branch never waits for the recording. A slow
  encoder drops the recording's frames, never the preview's, and the drop is counted (SC-002).
- Passing raw buffers to a separate recording pipeline (R3), instead of encoding inside the
  capture pipeline, means that a device's reconnect (a new pipeline after an unplug, FR-013a)
  does not touch the encoder or the file.

**Alternatives**:

- **Encoder branch inside the capture pipeline**: one pipeline less, but the file dies with the
  capture pipeline on every unplug, and the live (spec #10) would need its own branch per output
  anyway.
- **Opening the device twice**: not allowed (constitution III), and most UVC cards refuse it.
- **`intervideosink`/`intervideosrc`**: they copy timestamps across clocks and repeat or drop
  by their own rule. The appsink-to-appsrc pair is explicit and zero-copy.

## R2. One clock for audio and video

**Decision**: every timestamp is a time on the monotonic clock (`Instant`, QPC on Windows,
`CLOCK_MONOTONIC` on Linux), the same one the preview already uses for `captured`. The recording
pipeline runs on GStreamer's system clock in monotonic mode, so its running time and the
`Instant`s are one clock. Each buffer pushed into the recording gets
`pts = captured − recording_start`.

- **Video**: `captured` as today (the buffer's capture time from the source pipeline's clock,
  `frame::captured_at`).
- **Audio**: each audio source reports, with each packet, the capture time of its first sample
  (Windows: the QPC position from `IAudioCaptureClient::GetBuffer`; Linux: `pw_stream_get_time`
  `now` minus its delay). A per-source **rate follower** (`crates/audio/src/follower.rs`, new,
  pure) fits the device's real rate against those times (a slow PI loop over the error between
  samples counted and time elapsed) and drives the existing resampler (`resample.rs`, the one the
  bridge uses, ±1000 ppm). Its output is 48 kHz stereo `f32` on the monotonic clock, stamped
  continuously from the first packet; a gap (a disconnected input) restarts the stamping.

**Rationale**:

- AAC in MP4 counts samples, not timestamps. A card at 48 000 Hz that really runs 20 ppm fast
  is 72 ms ahead after an hour; SC-003 allows ±20 ms. Following the rate keeps every track on
  the video's clock with no clicks.
- The resampler and the PI shape already exist and are tested (preview audio research R16); the
  follower is a small piece of pure code with synthetic-drift tests.

**Alternatives**:

- **`audiomixer`'s own resync** (drops or inserts samples past 40 ms of drift): a click every
  few minutes, and the separate tracks (not mixed) would still drift.
- **`audiorate`**: same, sample by sample.
- **Trusting the nominal rate**: fails SC-003 on any real device.

## R3. The recording pipeline and the file

**Decision**: one GStreamer pipeline per recording (`crates/record`, new crate), built from the
recording's settings:

```text
appsrc(video, raw or D3D12) ! [convert/scale/borders, R6/R7] ! encoder (R4) ! parser ─┐
appsrc(source 1, F32LE 48k stereo) ! volume ! tee ─┬─ audioconvert ! AAC ! ──────────────┤
                                                   └─ audiomixer(mix) ! AAC ! ───────────┤
… one appsrc ! volume ! tee per source …                                                 │
                                     mp4mux fragment-duration=1000 ! filesink ◄──────────┘
```

- Track order is the order the mux's pads are requested: video, the mix ("Mix"), then System,
  then the others in list order (FR-021). Each audio branch carries a `title` tag (the source's
  name), written by `mp4mux` per track.
- **Volume** (FR-022): one `volume` element per source before its `tee`, so the source's track
  and its share of the mix follow it. A property change applies to the next buffer (10 ms).
- **AAC**: `avenc_aac` (FFmpeg's native encoder, LGPL, present on both systems), 48 kHz stereo,
  160 kbps per track. `fdkaacenc` is not on Windows and `voaacenc` not on Linux.
- **Stop** (FR-028): EOS into every `appsrc`; the mux writes its last fragment and the `mfra`
  index, and the pipeline posts EOS. Then the **copy**: a second pipeline, `filesrc ! qtdemux`
  with each pad through its parser (`h264parse`/`h265parse`/`av1parse`, `aacparse`) into a plain
  `mp4mux` (no fragments) and a `filesink` on `.<name>.part` in the same folder; at its EOS the
  part file replaces the recording (rename). No re-encoding; the track titles survive (probed).
  It runs after the recording's state is back to idle, so a new recording can start; when free
  space is below the file's size, on an error, or at quit, the part file is deleted and the
  fragmented file stays.
- **Crash** (F22, FR-029): the file is a fragmented MP4 while recording (`mp4mux`'s default
  fragment mode: an empty `moov` with `mvex`, then one `moof`/`mdat` a second), so a killed
  process leaves every fragment written so far, and players read them.
- Encoder GOP: one key frame per second, so every fragment starts with one.

**Probe** (2026-12-01, Windows; P6 with the maintainer, [measurements/probes.md](measurements/probes.md)):

- Three tracks with `taginject title=Mix` / `title=System`: `gst-discoverer` reads the titles
  back per track (each `trak/udta/meta`); the `hdlr` names stay `SoundHandler`. Premiere and
  HandBrake show no track names either way (HandBrake's "Unknown" is the language); a file with
  the titles also written into each `hdlr` showed none in them either, so no `hdlr` rewrite:
  SC-006 asks that each track carries its name, which the titles do.
- `fragment-mode=first-moov-then-finalise` (the first choice): the stopped file is a plain MP4
  that plays and seeks everywhere, but a killed one plays only in Chrome and Premiere; VLC and
  the Windows player show one still frame. Its first `moov` comes after the first `mdat` and
  declares the first fragment's length (0.98 s) as the movie's; zeroing those durations did not
  help.
- The default fragment mode: a killed file plays in VLC, the Windows player and Chrome (seeking
  in it is poor, accepted); a stopped one (with `mfra`, 20 s duration) plays and seeks in the
  Windows player, Chrome and Premiere, but VLC loses the sound after repeated seeks. Copied into
  a plain MP4 (`qtdemux ! mp4mux`): 20 s of 720p60 in 165 ms, mostly start-up; titles kept. A
  long recording costs one read and one write of the file (about 9 GB an hour at 20 Mb/s:
  seconds on an SSD, about a minute on a hard disk).
- `isofmp4mux` (CMAF): a killed file plays in the Windows player; a stopped one has no `mfra`
  and reports 1 s. Not used.
- **Decision** (maintainer, 2026-12-01): the default fragment mode while recording, and the copy
  into a plain MP4 after Stop.

**Alternatives**:

- **`isofmp4mux` (Rust plugins)**: a clean CMAF file, but it is never turned into a plain MP4 at
  the end, so some players and editors seek badly in it.
- **`first-moov-then-finalise`**: no copy at the end, but killed files fail in VLC and the
  Windows player (probe above).
- **`mp4mux` with `moov-recovery-file`**: experimental, and the file is unplayable until a
  recovery tool runs.
- **Matroska while recording, remux at the end**: the constitution names fragmented MP4.

## R4. Encoders and their order

**Decision**: at start the app builds an **encoder table** in the background (`crates/record`,
`encoders.rs`), from the registered elements, best first:

| Format | Windows | Linux |
|---|---|---|
| H.264 | `nvh264enc`, `amfh264enc`, `qsvh264enc`, `d3d12h264enc`, then `x264enc`, `openh264enc` (Software) | `nvh264enc`, `vah264enc`, `qsvh264enc`, then `x264enc`, `openh264enc` (Software) |
| HEVC | `nvh265enc`, `amfh265enc`, `qsvh265enc` | `nvh265enc`, `vah265enc`, `qsvh265enc` |
| AV1 | `nvav1enc`, `amfav1enc`, `qsvav1enc` | `nvav1enc`, `vaav1enc`, `qsvav1enc` |

- Each candidate is **validated**: a tiny pipeline encodes 10 frames of 1280×720 test video;
  only one that produces a key frame within 1 s joins the table. A registered element is not a
  working one (`nvh264enc` registers on a PC whose driver refuses NVENC, and AMF registers per
  adapter). The probe runs once per start, on a worker thread, a few hundred ms in all; the Codec
  list is ready long before the panel is opened.
- **Media Foundation first** (Windows, found 2026-12-02 on driver 621.40): loading GStreamer's
  `mediafoundation` plugin enumerates the encoder MFTs and activates NVIDIA's
  (`nvEncMFTH264x.dll`, `nvEncMFThevcx.dll`); if NVENC was used earlier in the process, every
  later NVENC session is refused (`NvEncOpenEncodeSessionEx`: `NV_ENC_ERR_INVALID_VERSION`), in
  CUDA and D3D11 modes, for the rest of the run. Any `mf*` element triggers it (`mfvideosrc` for
  the preview, the device monitor). With the plugin loaded before the first NVENC use, NVENC works
  before, during and after a capture. So the probe, the process's first NVENC user (the table is
  H.264 Software until it ends), loads the plugin before any candidate (about 1 s, on its worker
  thread; the preview loads it anyway).
- **Several GPUs** (FR-025): for each format, the first validated hardware encoder in the order
  **the GPU that presents the preview** (the wgpu adapter's vendor), then NVIDIA, AMD, Intel.
  Encoding on the presenting GPU keeps frames on one GPU, and NVIDIA first is the best quality
  where it exists. On the maintainer's PC: H.264 NVIDIA, HEVC NVIDIA, AV1 NVIDIA (RTX 5070 Ti);
  on CachyOS: H.264 NVIDIA, HEVC NVIDIA, no AV1.
- The tag (FR-025) is the vendor of the element (`nv*` NVIDIA, `amf*` AMD, `qsv*` Intel, `va*`
  and `d3d12*` the vendor of the adapter they open), Software for `x264enc` and `openh264enc`.
- **Software** (constitution III, SC-010): only H.264 is offered in software (`x264enc`
  `speed-preset=veryfast tune=zerolatency` off; `openh264enc` if x264 is missing). `x264enc`
  uses `sliced-threads=true` (T014): its default frame threads hold about one frame per thread
  (47 frames at 1080p60 on the maintainer's 32 threads, 1.6 s at 30 FPS), which the mux waits
  for, so a killed recording lost about 2 s (FR-029); with slices the latency is the
  lookahead's 10 frames on any CPU, and 1080p60 still encodes far above real time (about
  600 fps on the maintainer's PC). HEVC and AV1
  appear only with a hardware encoder (FR-025).
- Common settings: variable bitrate with the target from R5 and a 1.5× maximum, GOP = frame rate
  (1 s, R3), **no B-frames** (below), 8-bit 4:2:0, the
  quality-over-speed preset each encoder offers that still keeps 1080p120 real time on the
  maintainer's GPUs (`p5` for NVENC, `quality` for AMF; **tune** at T-time with SC-002).
- **Every track starts at the recording's zero** (task T032a, found in T033: a flash and a beep
  pushed with identical times read back with the beep +21.4 ms late, and with `x264enc` the
  picture +33.3 ms late too):
  - **AAC priming**: `avenc_aac` puts 1024 samples before the first input sample and stamps that
    packet with the first input's time; `mp4mux` writes no edit list in a fragmented file and
    starts the plain file's audio at `media_time = 0`, so the priming was played. A probe on each
    `avenc_aac`'s output drops the first packet and moves the later ones back by 1024 samples.
    The decoder then starts without that packet's overlap: the first 21 ms of a recording's sound
    fade in. (`mp4mux` cannot trim with an edit list; it only writes empty edits for gaps.)
  - **B-frames off** on every encoder (`bframes=0` or `b-frames=0` set explicitly: x264's
    `veryfast` preset turns on 3 though the property's default is 0; NVENC, AMF and the others
    default to 0). With B-frames the first frame comes with a negative DTS; `mp4mux` moves the
    track forward by it, and the fragmented file has no edit list to cancel the composition
    offset. Costs x264 (the Software fallback) some efficiency. B-frames for quality (T059) would
    need a muxer that writes an edit list in the fragmented file's `moov` (`isofmp4mux` of
    gst-plugins-rs, not probed).
  - **The video starts at zero too** (found on Linux, 2026-12-09: the sound read back 97–136 ms
    late, a different amount each run). The source's first frame comes some time after the
    recording's zero (75 ms for the ezcap on Linux), and `mp4mux` starts the video at
    `media_time = 0` all the same, so the whole picture moved earlier by that time. The feeder
    (R8) pushes the first frame also in every slot before its own, from zero.
  - Test: crates/record/tests/pipeline.rs `a_flash_and_a_beep_pushed_together_stay_together`
    (x264, and ignored NVENC): 0.0 ms picture, +0.04 ms sound, in the fragmented file and its
    plain copy.
- A hardware encoder that fails at **Start** (FR-025 edge case): the recording does not start; a
  notice says so; the table marks it failed for this run and the next one in the table takes its
  place in the Codec list.

**Rationale**: the rule needs no GPU choice from the user (maintainer, 2026-12-01), and the
validation makes the Codec list show only what works (FR-025).

**Alternatives**:

- **Asking `mfh264enc`** (Media Foundation picks the vendor): no control over which GPU on a
  two-GPU PC, and weaker rate control. Left out of the table.
- **Per-GPU items**: rejected by the maintainer (2026-12-01).
- **`svtav1enc` as software AV1**: too slow for 1080p60 on the i3-10105; the spec allows only
  H.264 in software.

## R5. Automatic bitrate and the size estimate

**Decision**: H.264 target in Mbps by output height and frame rate:

| Height | ≤ 30 fps | ≤ 60 fps | > 60 fps |
|---|---|---|---|
| ≤ 480 | 2.5 | 4 | 5 |
| ≤ 720 | 5 | 8 | 10 |
| ≤ 1080 | 8 | 12 | 16 |
| ≤ 1440 | 14 | 20 | 26 |
| > 1440 | 25 | 35 | 45 |

HEVC × 0.7, AV1 × 0.6, rounded to 0.5 Mbps. Manual: 1 to 150 Mbps. The estimate (FR-026) is
`(video + 0.16 × audio tracks) Mbps × 3600 / 8 / 1000` GB per hour, one decimal. 1080p60 H.264
automatic with two audio sources (Mix, System, card): 12.48 Mbps ≈ 5.6 GB per hour; 8 Mbps
manual ≈ 3.8 GB per hour (the spec's story 4).

**Rationale**: about 12 Mbps at 1080p60 H.264 is the spec's anchor (FR-026); the rest scales
roughly by pixels per second, flatter at the top as encoders get more efficient. SC-005 checks
the estimate against real files (variable bitrate stays near the target over 10 minutes).

**Alternatives**: constant quality (CQP or CRF): no size estimate is possible. Rejected.

## R6. Colors and range (FR-027, F23)

**Decision**: the recording is always **limited range**, BT.709 for heights ≥ 720 and BT.601
below, with the matrix, range and transfer written in the stream (`colorimetry` caps through to
the encoder's VUI). A full-range source (as the preview reads it: the session's range in use,
inferred when Auto) is converted to limited before the encoder. Device frames arrive in system
memory: a `videobalance` before the `videoconvert` does it (contrast 219/255, brightness
16·219/255/256, saturation 224/255: Y 0–255 → 16–235, chroma 0–255 → 16–240, measured exact),
and the input caps always declare limited range for YUV formats. `videoconvert` does **not**
convert the range between YUV formats of the same matrix (GStreamer 1.28: NV12 full → NV12 or
I420 limited copies the planes, Y 255 stays 255; found in T026, 2026-12-02, after the first
recordings of the ezcap came out dark). The range follows the session's range in use while
recording (`Recorder::set_input_range`, the balance changed in place): Auto's inferred range
comes about 0.5 s after the session plays, and a reopened session infers it again. RGB inputs
need no balance (`videoconvert` makes limited YUV from RGB).

The **input's matrix** is the one the device declares, as the preview reads it (`Plan::input_matrix`);
without one, the height's (found 2026-12-16 on the direct link's branch: the input was always taken by its
height, so the C920, which declares BT.601 at 1080p, recorded with shifted hues). `videoconvert` then
converts it to the output's matrix, with one thread per core: 1.5 ms per 1080p frame and 4.2 ms per
2160p one on the CachyOS PC (4.2 ms at 1080p with one thread). Nothing changes for a source already in the
output's matrix.

**Rationale**: players and editors widely ignore the full-range flag in H.264 and HEVC, which is
exactly how full-range cards record with crushed or washed-out levels. Limited range everywhere
shows the same levels as the preview everywhere (SC-009).

**Alternatives**: keeping full range and flagging it: correct per standard, wrong in practice.

## R7. Screens and windows on Windows

**Decision**:

- **Listing** (`crates/platform/src/windows/capture.rs`):
  - Screens: `QueryDisplayConfig` gives each active target's monitor name
    (`DISPLAYCONFIG_TARGET_DEVICE_NAME.monitorFriendlyDeviceName`, "27G2G4") and its
    `monitorDevicePath` (the identity remembered, FR-014). The shown name is the model; "Screen
    N", N by desktop position (the source mode's position, left to right, then top to bottom),
    only for a screen without a model or sharing it (FR-008). **Probe** P1
    ([measurements/probes.md](measurements/probes.md)): Settings' numbers match neither the GDI
    numbers (`\\.\DISPLAY11` to `14` and `5` there) nor `QueryDisplayConfig`'s path order nor the
    target ids, and no public API gives them, so the app shows no number that may be wrong
    (maintainer, 2026-12-01). Resolution and refresh rate from the same query; the aspect tag
    from the resolution (the device menu's tag rule).
  - Windows: `EnumWindows`, kept when visible, titled, not cloaked (`DWMWA_CLOAKED`), not
    `WS_EX_TOOLWINDOW`, without an owner or with `WS_EX_APPWINDOW`, and not CapturaX's process.
    Icon: the executable's (`SHDefExtractIconW` at 64 px, cached per path; not for
    `ApplicationFrameHost`, whose icon is not the UWP app's), else `WM_GETICON`, else the class
    icon, drawn to 64 × 64 RGBA; the app shrinks it by averaging to the exact pixels it shows at
    (a 32 px icon looked pixelated at 18 px and blurred at 40 px, maintainer, 2026-12-03). Minimized: `IsIconic`. The list is read every 2 s while the tab shows, every 3 s
    for screens (FR-009).
- **Capture** (`crates/capture/src/screen.rs`): `d3d12screencapturesrc capture-api=wgc
  show-border=false show-cursor=true`, with `monitor-handle` (the screen's current `HMONITOR`)
  or `window-handle` and `window-capture-mode=client` (the window without its title bar and
  frame, as most recorders capture a game), or `default` (the whole window) when the **Title
  bar** switch is on (FR-011a). `tonemap=reinhard` for an HDR screen (edge case: SDR
  with normal-looking colors; checked by hand). Then `d3d12convert` scales into the recording's
  fixed size with `add-borders=true` (FR-012, black bars, aspect kept) and converts to NV12
  limited range, staying in D3D12 memory to the encoder where it accepts it. The recording's
  `appsrc` takes these frames from the session's tap (another pipeline): the D3D12 elements of
  both pipelines open the same device, and nothing is copied (T036). The encoder's sink template
  decides the download (D3D12 memory in it or not), and the input caps say
  `interlace-mode=progressive` (`d3d12h264enc` refuses caps without it).
- **Pacing** (T036): the element waits on the clock for each frame, so with Windows' default
  15.6 ms timer a 144 Hz screen came in pairs every 15.6 ms (the feeder repeated 609 and dropped
  887 of 1514 frames in 10 s); with the app's `platform::precise_timers()` (1 ms) 1288 pushed, 3
  repeated, 4 dropped, captured to delivered 1–2 ms. Whatever records a screen holds that guard.
- **Static windows** (T036): the element hands a frame only when WGC delivers one, and a window
  that does not repaint delivers almost none: Character Map with `default` mode gave 30 frames in
  10 s, its first 3.9 s after opening (16 s in another run, when the window was closed). The feeder
  repeats the last frame, so the file is right; but Start must not wait long for a window's first
  frame (T040).
- **Minimized** (FR-013): the element kept sending the last frame at a steady rate in probe P3
  (a Notepad, whose caret blinks; see Static windows), and the feeder (R8) repeats it anyway. The platform's window watcher reports
  `IsIconic` for **View in preview**'s state.
- **Closed** (FR-013): the element logs `Item closed` and ends its stream with **EOS**, not an
  error (probe P3, and T036's Character Map: `Lost` 7.7 s after opening, 9 s into the script);
  the session reports it as `Lost`, and the watcher's `IsWindow` false is the
  second signal; the recording stops with the reason "Window closed".
- **Screen gone** (FR-013a): the element errors when its monitor leaves the topology (not tried
  yet: the session reports an error of a screen that gave frames as `Lost`, any other as `Error`;
  T040 checks the screen list); the feeder holds the last frame; when the screen list shows the same `monitorDevicePath` again,
  the source pipeline is built again with the new `HMONITOR`.

**Probe** (2026-12-01, [measurements/probes.md](measurements/probes.md)):

- **P1** passed: no yellow border with `show-border=false` from an unpackaged exe, without
  `GraphicsCaptureAccess`. `window-capture-mode=client` removes the title bar of windows with a
  standard one; apps that draw their own (Windows 11's Notepad, browsers) keep what they draw.
  Screen numbers: see Listing above.
- **P2**: `nvh264enc`, `nvh265enc`, `nvav1enc` and `d3d12h264enc` take D3D12 memory straight
  from `d3d12convert`; `amfh264enc` and `amfh265enc` take only D3D11 and get a `d3d12download`
  before them. Every chain runs at least 4× real time at 1080p60, and the real screen recorded
  without drops through both kinds.
- **P3**: minimized, the element keeps sending the last frame; restored, live frames again;
  closed, EOS.

**Rationale**: GStreamer's WGC source already does borderless, cursor, window-only and HDR
tonemapping (constitution III: video capture in GStreamer). The listing and the names need Win32
and live in the platform layer (constitution IV).

**Alternatives**: DXGI Desktop Duplication: screens only, no windows, and it fails on some
hybrid-GPU setups. `window-capture-mode=default` (with the title bar): the spec shows windows as
apps; the client area is what users record, and OBS's window capture records it by default (its
"Client area" option). Kept by the maintainer (2026-12-01).

## R8. The video feeder: a steady stream into the encoder

**Decision**: the recording's video `appsrc` is fed by the app's **feeder** (in `crates/record`):
it pushes each new frame from the source with its `pts` (R2); when the source has given nothing
for 1.5 frame intervals (a minimized window, a disconnected device, a screen that left), it
pushes the last frame again with the next `pts`, at the recording's frame rate, until frames
return. The first frame is also pushed in every slot before its own, from the recording's zero
(R4 "Every track starts at the recording's zero"). Frames that arrive faster than the
recording's rate (a 120 Hz screen recorded at 60 FPS) are dropped by `pts` slot. The feeder counts frames pushed, repeated and dropped (SC-002 log).

**Rationale**: the encoder and the mux always see a steady stream; FR-013 and FR-013a ("keeps the
last frame") fall out of one rule, and so does the FPS choice for screens (FR-023).

**Alternatives**: `videorate` cannot repeat frames when none arrive; leaving a gap in a VFR file
works in some players only.

## R9. Screens and windows on Linux (the portal)

**Decision**: `org.freedesktop.portal.ScreenCast` through `zbus` (already a dependency), in
`crates/platform/src/linux/screencast.rs`:

- `CreateSession`, `SelectSources` with `types = MONITOR | WINDOW`, `multiple = false`,
  `cursor_mode = EMBEDDED` (FR-011), `persist_mode = 2` (until revoked) and the saved
  `restore_token`; `Start` opens the system's picker (FR-010) or, with a valid token, skips it;
  the returned token replaces the saved one (it changes at every use). `OpenPipeWireRemote`
  gives the fd; `pipewiresrc fd=<fd> path=<node id> always-copy=true` captures, then
  `videoconvert ! videoscale add-borders=true` to the fixed size (FR-012).
- **Choose** opens the picker at once (FR-010). The card's image is the first frame of the
  stream, which stays open while the panel shows the card (one stream, reused by Start; closed
  when the panel closes and not recording).
- The system's stop (KDE's indicator) closes the session (`Closed` signal): the recording ends
  with "Sharing stopped" (spec edge case).
- **X11**: KDE's portal implements ScreenCast through KWin's Wayland protocol only, and Plasma
  6.8 no longer ships an X11 session (CachyOS has none installed). GNOME's portal implements
  ScreenCast on X11. Degraded behavior (constitution IV, FR-010): where the portal has no
  ScreenCast, **Screen or window** shows the state "Screen capture is not available on this
  desktop" with no action, and Devices still records. Decided by the maintainer (2026-12-01): no
  own X11 list for now (Discord and OBS have one); added later if a need shows. X11 leaves the
  acceptance (SC-011).

- **Checked on CachyOS (KDE Plasma 6.8, portal 1.22.1, ScreenCast version 6, T037)**: the picker
  names the app "CapturaX" (the app id registered on the cast's own connection) and lists the
  screen, KDE's region and virtual screen, and the open windows. A screen gives `source_type` 1
  and `size`; a window `source_type` 2 and **no size**. A valid token skips the picker (`Started`
  in 12 ms) and comes back unchanged; a malformed one is refused by `SelectSources`
  (`InvalidArgument`), so the app asks again without it; a well-formed unknown one shows the
  picker. Closing the shared window closes the session (`Closed`). Plasma 6.8 shows a red
  sharing dot in the tray while a stream runs (not while the session only exists, as in T037's
  probe), with **Finalizar** (stop): it ended T040's recording with "Sharing stopped",
  `pipewiresrc`'s "target not found" error coming just before the portal's `Closed`. A static
  screen sends frames only when it changes (60 frames of `pipewiresrc` from the fd took 13 s with
  the mouse moving): the recording's feeder repeats the last frame, as for Windows' static windows
  (R7). Cancelling the picker ends the session on the portal's side.
- **The screen session (T038, same PC, GStreamer 1.28.8, PipeWire 1.6.10, KWin 6.8.2)**:
  `pipewiresrc fd path always-copy=true provide-clock=false ! capsfilter pixel-aspect-ratio=1/1
  ! videoconvert ! videoscale add-borders=true ! NV12 limited` in system memory. The stream
  comes as BGRA `framerate=0/1` (`max-framerate` gives the rate). Found and handled:
  - **Pixel aspect**: `pipewiresrc` offers any pixel aspect and settles on the lowest
    (1:2147483647), so `videoscale` stretched a window into the frame instead of adding bars;
    the capsfilter pins square pixels.
  - **A resized window stalls the stream**: after KWin renegotiates the size, `pipewiresrc`
    dequeues frames seconds late (KWin queues them on time: their timestamps are 16.7 ms apart),
    about one every 3–4 s; the same with plain `gst-launch`, with `vkcube` as with mpv, and with
    `always-copy=false`, `use-bufferpool=false` or `keepalive-time` (`min-buffers=8` fails to
    negotiate). A new connection negotiates the new size from the start and streams normally, so
    the session restarts the source element when its size changes (12–16 ms, the fd duplicated
    again from the cast's; `provide-clock=false` keeps the pipeline's clock out of the restarted
    element). Two resizes in a 60 fps recording: 2 frames repeated, capture age still 2 ms.
  - A window's size is its caps' (KWin gives a window with its title bar: mpv's 800 × 450 came
    as 800 × 478). Closing the window gives the portal's `Closed` with no error from the
    session; the app ends the recording on `Closed` (T040).
  - Runs (`crates/record/examples/screen_record.rs … portal [<token>]`): the screen by token
    (`Started` in 11 ms, first frame 44 ms after open, 60 fps with no repeat, Y 15–236 with
    NVENC and 16–235 with x264, cursor embedded), a window by the picker (bars right).

- **The Screen or window tab (T042)**: Choose and Change open a portal session without a token
  (the picker); `Started` saves the token and makes the choice the source. The tab keeps that
  portal session (its stream) while it shows; the card's image is the first frame of a short
  screen session on it, scaled with borders into the image box's own pixels (220 logical px wide,
  16:9, at the window's scale) and closed after that frame (no sharing indicator meanwhile). Start
  takes the tab's portal session (no second session, no picker); a recording that ends with the
  session alive hands it back while the tab shows. The tab closing closes it (and an open picker).
  A saved token is restored once per run when the tab first shows (Clarifications 2026-12-04).
  Start on Linux with the portal's source and no token shows the panel on the tab (FR-035).

**Rationale**: the spec chose the picker on every Linux (Clarifications). The portal gives
cursor and persistence, and works for every Wayland compositor.

**Alternatives**: `ximagesrc` with the app's own list on X11: a second UI path the spec rejected.

## R10. Per-app sound on Windows, and System leaving out several apps

**Decision**: **System is the sum of one process-loopback stream per app**, each in include mode
(`ActivateAudioInterfaceAsync` on `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK` with
`PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`), for every app with an audio session except
the excluded apps, the apps with a source of their own, and CapturaX (FR-019).

- **Apps**: the audio sessions of every active render endpoint (`IAudioSessionManager2`, with
  `OnSessionCreated` for new ones) give process ids. Each process id is mapped to its **app**:
  the top-most ancestor with the same executable (a browser's audio process is a child of its
  main process), so one include stream per app captures its whole tree once.
- A new session during a recording adds a stream for its app within one audio period of the
  notification; a stream whose process exits ends by itself.
- The streams are summed in the recording pipeline: each is an `appsrc` into a System
  `audiomixer`, whose output is the System source (its own volume and tee, R3). The parts'
  packets are not aligned with each other, so each part has its own rate follower; they run in
  one tap thread per capture and converge to the same rate (every process loopback stream runs
  on the audio engine's clock). An app with its own source is summed from parts the same way
  (one per captured tree, and a new one when the app restarts).
- An app with its own source (FR-018) is one include stream, never in System.
- Linked to the spec's assumption: Windows can leave out only one process tree per stream (the
  exclude mode); include mode per app has no such limit.

**Known limit**: Windows' own system sounds (process id 0, the "System Sounds" session) cannot
be targeted by process loopback, so they are in no track. The old app
(`old/capturax-react/src-tauri/src/audio/apps.rs`) used the same per-app approach and skipped
them too. The maintainer accepted leaving them out (2026-12-01): not worth more effort.

**From the old app**: a captured tree must not contain an excluded process (a launcher that
started Discord): such an app is captured through its children's trees instead, so nothing
excluded gets in and nothing is captured twice. Its `plan_captures` rule is reused.

**To probe** (P4, first Windows audio task): an include stream captures its app on every output
device, not only the default; 30 streams at once cost under 2% CPU; a session created mid-stream
starts in its track within 100 ms; Chrome's audio (utility process) is captured by including the
main process's tree. If the probe fails (too costly, or trees not captured whole), the only
other way Windows offers is one exclude stream leaving out CapturaX alone, which breaks FR-019
for Discord; the work stops there and the question goes back to the maintainer before the audio
tasks.

**Alternatives**:

- **One exclude stream** (everything but one tree): leaves out CapturaX or Discord, not both.
- **Endpoint loopback minus the excluded apps' include streams** (subtracting signals): the two
  captures are not sample-aligned, so the subtraction leaves an echo.
- **A virtual audio driver**: an install step and a signed driver; against constitution VI.

## R11. Per-app sound on Linux (PipeWire)

**Decision** (`crates/platform/src/linux/pipewire.rs`, the existing thread):

- **Apps** are the `Stream/Output/Audio` nodes, grouped by `application.process.binary` (else
  `application.name`); name from `application.name`, icon from `application.icon-name` (theme
  lookup, R13). Each key is read from the node, else from its client (the node's `client.id`):
  libpipewire puts the process keys only on the client (**probe** P5: mpv's node has
  `application.name` and `application.icon-name`, its client `application.process.binary` and
  `application.process.id`). **Playing**: a node in state `running`; **Open**: a node that
  exists otherwise.
- **System**: the app creates its own sink node (`support.null-audio-sink`,
  `node.name=capturax.system.<n>`, `media.class=Audio/Sink`, `node.passive=true`,
  `node.virtual=true`, not a default target; `node.virtual` drops the PulseAudio `HARDWARE` flag,
  so desktop sound settings that hide virtual devices, as KDE's by default, do not offer it) and links (`link-factory`) the output ports of every app node that is in System to it,
  re-linking as nodes come and go. The recording captures that sink's monitor as one stream. The
  apps keep playing to their real output too (a link adds a consumer).
- **An app with its own source**: the same as System with one app's nodes: its own sink, the app's
  output ports linked to it, one stream on its monitor (the sink sums the app's nodes), reported as
  one part (T050, 2026-12-05: simpler than one stream per node with `target.object`, and nodes that
  come later join by a link as System's do).
- CapturaX's own nodes are never linked.

**Rationale**: PipeWire lets any client link any ports; one virtual sink makes "everything but
these apps" a link rule, with no subtraction and one stream to follow.

**Probe** (P5, CachyOS, 2026-12-01, [measurements/probes.md](measurements/probes.md)): passed.
The links survive an app's pause (node `idle`) and resume, with no gap beyond the pause itself; a
new app node is linked 11 ms after the registry reports it and its sound reaches the sink's
monitor within one quantum; WirePlumber never routes a stream to the sink (not as the default,
not as the fallback when a stream's output disappears, not for a new stream) and the default
output does not change when the sink is created. Two changes from the probe: `node.virtual=true`
(without it the sink is listed as a hardware output) and the process keys read from the client.

**Alternatives**: capturing the default sink's monitor: includes Discord. One stream per app node
for System: works, more streams than needed.

**Built** (T047, T050, 2026-12-05, CachyOS): the watcher listed a `gst-launch-1.0` tone Playing and
a paused mpv Open with its theme icon at 64 px; System recorded the tone (−10.5 dBFS, its level),
excluding `gst-launch-1.0` gave silence, `App` gave the tone as part 1; `Opened` 17–33 ms after the
open; the links showed in `pw-link -l` while recording and none was left after the close; the
default output did not change. Scratch in `~/capx/t050/` there.

## R12. Audio inputs and sharing with the preview

**Decision**:

- An **input** source (a microphone, the card's audio) shares the preview's open input when it
  is the same endpoint (constitution III, and needed: the preview may hold it in exclusive mode).
  The platform's `Samples::on_input` gains the packet's capture time (R2), and the app's audio
  module forwards the samples to the recording's tap as well as to the bridge (a lock-free ring
  per tap; the audio thread only copies).
- Any other input (not the preview's, or the preview's audio closed because the preview is
  hidden or switched) opens a **capture-only** platform stream (`platform::audio::Capture`, new):
  input only, shared mode, same events. The app's audio module keeps the endpoint open while any
  consumer remains, as the hub does for video (R1).
- No device audio of its own (FR-018, maintainer 2026-12-02): the card's audio is an input the
  user adds; the list does not follow the video source.
- Disconnect (edge case): the stream reports its error, the track gets silence by the feeder's
  gap rule (R2), and the module reopens the input when the endpoint is listed again.

**Alternatives**: a second open of the same input: refused in exclusive mode and against the
constitution.

## R13. Known apps and icons

**Decision**: a **known app** is keyed by its executable name, lowercase, without `.exe`
(`discord`, `spotify`, `chrome`; on Linux `application.process.binary`). Seen apps are saved in
`[recording] apps` with their display name (FR-020 "Closed", remembered). **Open** on Windows
also covers apps with a visible window and no audio session (from the R7 window list). Names:
Windows the executable's description (its version resource's `FileDescription`, "Google
Chrome"), else the key with a capital. Icons:
Windows from the executable at 64 px, the window cards' icons (R7, `SHDefExtractIconW`, cached per
path: 32 px icons looked pixelated at T041's check); a Closed app's from a path seen in this run,
else the system's `App Paths` entry; Linux the
`application.icon-name` looked up in the icon theme by the platform (`freedesktop` icon theme
spec, the paths in `XDG_DATA_DIRS`, PNG and SVG through `resvg`, already a build dependency,
here at run time only in `crates/platform`), else a generic app icon. No app is excluded by
default (maintainer, 2026-12-04: the user chooses and the choice is remembered; a default list
would also differ per system, Vesktop and Discord's Flatpak on Linux). A key that is excluded or
has its own source but was never seen running is listed **Closed** with its key with a capital
as its name.

**Alternatives**: process ids (change at every run); full paths (differ per install).

## R14. Several hotkeys on one key

**Decision**: the hotkey table keeps one registration per distinct key; a press runs every
action bound to it, in table order (FR-036). The "Taken" refusal (screenshot spec rule 3) is
removed for actions in different groups. Within one recorder session nothing else changes. New
actions: `record` (default `Ctrl+Shift+F10`) and `recording_screenshot` (no key).

**Rationale**: the platform layer registers keys, not actions, so a shared key needs no OS
change.

## R15. Tray, taskbar and window status (F48, F51)

**Decision**:

- Tray icon: a second icon variant (the app icon with a red dot), set while recording; menu item
  **Record** / **Stop recording** (FR-037). Windows `tray-icon`, Linux `ksni`, as today.
- Taskbar badge (FR-038): Windows `ITaskbarList3::SetOverlayIcon` with a red dot icon and the
  description "Recording". Linux: KDE and GNOME have no overlay badge; the Unity
  `LauncherEntry` count would show a meaningless number. Linux shows the tray state only, which
  the spec allows ("where the desktop supports a badge").

## R16. Folders and free space

**Decision**: the Recordings folder default is the system's Videos folder (`FOLDERID_Videos`;
`XDG_VIDEOS_DIR` through `dirs`) plus `CapturaX`, the same rules as the Screenshots row
(screenshot spec). Free space (Start refused below 1 GB, edge case): `GetDiskFreeSpaceExW` and
`statvfs` in the platform layer (`libc`, already compiled through several crates, added to
`crates/platform` for Linux). During a recording a write error from `filesink` (no space,
folder gone) stops the recording; the mux's last complete fragment keeps the file valid; the
notice says "Disk full" or "Folder not writable".

## R17. View in preview

**Decision**: the preview's video thread takes frames from a **viewed source** instead of its
device while **View in preview** is on (FR-015). The recording's source pipeline gets a second
tap (R1's tap, `max-size-buffers=1`) that downloads to system memory (`d3d12download` on Windows
for screens and windows) and converts to NV12, producing `capture::Frame`s with the recording's
session number. The preview's device session is untouched (its frames are just not presented);
**Back to preview** removes the tap. The toolbar names the source with its selects disabled.
A screen, window or cast gives a frame only when it changes, so its session keeps the last one and
the view's tap begins with it (2026-12-16: a still screen took seconds to show). So does every
consumer's feed tap, and the recorder begins with the last frame that came before it was built: a
still screen's only frame comes some 40 ms before the pipeline exists, and without it the start
failed after 5 s (2026-12-16).

**Rationale**: it reuses the whole present path; a viewed screen is not a latency path (the
constitution's budget is for the device preview), so the download cost is acceptable.

## R18. The recording screenshot

**Decision**: `recording_screenshot` asks the feeder for its **next encoded-side frame** (the
frame after scaling and range conversion, at the recording's resolution) through a one-shot tap
before the encoder; it is downloaded if in GPU memory and handed to spec #5's still path (PNG,
folder, clipboard, flash, sound). The file name follows spec #5's pattern.

## R19. Measuring SC-001

**Decision**: the existing stats (`[loop]` frame ready → presented, dropped) gain a `[record]`
line every 5 s: frames pushed, repeated, dropped by the tap, encoder queue level, file size,
per-source audio follower ratio (contracts/stats.md). SC-001 runs are 10 minutes with and without
recording, compared by `tools/latency/analyze.py` as in earlier specs.

## R20. Dependencies

**Decision**: no new third-party crate except `gstreamer-audio` (`gst-audio`, the same 0.25
bindings family, MIT/Apache-2.0, for audio caps and `AudioInfo`) in `crates/record`, and `libc`
(MIT/Apache-2.0, maintained by the Rust project, already in the lock file) for `statvfs` in
`crates/platform` on Linux. New `windows` features: `Graphics_Capture`,
`Graphics_DirectX_Direct3D11`, `Win32_Graphics_Direct3D11`, `Win32_Graphics_Dxgi`,
`Win32_System_WinRT_Graphics_Capture` (thumbnails, R21), `Win32_Devices_Display`
(`QueryDisplayConfig`), `Win32_System_ProcessStatus` and `Win32_System_Diagnostics_ToolHelp`
(process tree, R10), `Win32_UI_Shell` (taskbar overlay, already on). GStreamer plugins used:
`d3d12` (bad), `nvcodec` (bad), `amfcodec` (bad), `qsv` (bad), `va` (bad), `x264` (ugly, GPL-2+,
compatible with GPL-3.0), `openh264` (bad, BSD), `libav` (`avenc_aac`, LGPL), `isomp4` (good),
`audiomixer` (base), `pipewire`. The bundling spec (#16) must ship them. Added while building
(2026-12-05): `png` and `resvg` (both already in the workspace) in `crates/platform` on Linux for
the apps' theme icons (R13), and the `windows` feature `Win32_UI_WindowsAndMessaging` for the
taskbar overlay's `HICON`.

## R21. Preview images of screens and windows (Windows)

**Decision**: one Windows Graphics Capture frame per item, taken by the platform layer on a
worker thread while the tab shows, every 2 s (FR-009): `GraphicsCaptureItem` for the window or
monitor, a one-frame `Direct3D11CaptureFramePool`, `IsBorderRequired = false`,
`IsCursorCaptureEnabled = false`, the frame copied to a staging texture and scaled on the CPU to
at most 320 px wide RGBA. Items are captured in parallel, at most 4 at a time; the first image of
a card within 1 s (SC-008).

**Rationale**: covered windows, DirectX games and HDR screens show as they will record; the same
API as the recording, no border.

**Alternatives**: `PrintWindow(PW_RENDERFULLCONTENT)`: black for many games. DWM thumbnails: drawn
by the compositor over the app's window, above Slint's popups and tooltips.
