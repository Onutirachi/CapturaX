# CapturaX media path: technique review (2026-12-21, read only)

This review assumes the earlier comparisons are already known: specs/20261210-141616-direct-link/reference-comparison.md
and specs/20261215-012231-hardening/research.md. For each point it asks (a) whether the code does
what the research decided and (b) what risks remain on other PCs.
Priority: **must** means needed for reliability on other PCs, then **should**, then **nice**.

## Does the code match the research? (a)

| Research decision | Code | Matches? |
|---|---|---|
| Device pipeline `src ! capsfilter [! jpegparse ! decoder by sampling] [! videoconvert] ! tee ! appsink sync=false max-buffers=1 drop=true` (device R4) | crates/capture/src/session.rs:472-562, 565-618, 759-768 | yes |
| Shader YUV→RGB with the declared matrix, else chosen by height; range as a shader value (R4/R5) | session.rs:974-988, frame.rs:76, still.rs:12-27 (coefficients checked: limited Y 255/219 offset 16/219, chroma 255/224, correct) | yes |
| Auto range: switches to Full when ≥0.1% of samples fall below 16 (device R5) | session.rs:845-910 | yes; never goes back to Limited (already noted in the reference comparison) |
| Watchdog: a stall after 3 s means NoSignal (hardening R1) | session.rs:633-675 | yes |
| WGC full rate: D3D11 device on the default adapter, BGRA8 pool of 2 buffers, MinUpdateInterval = half the frame period, client crop, Recreate on resize, SystemRelativeTime, NT-shared texture wrapped as D3D11Memory, then d3d12upload (direct-link R21) | crates/platform/src/windows/gpu_capture.rs:100-110, 299-390, 454-552, 557-580; crates/capture/src/screen.rs:538-545, 680 | yes |
| Device-lost watcher, cursor follows the foreground window, borderless request (hardening R4/R6/R7) | gpu_capture.rs:63, 85-97, 414 | yes |
| DXGI fallback before 24H2; DXGI after a WGC start failure (R21, hardening R5) | screen.rs:557-571 (`tonemap=reinhard` only on the GStreamer element) | yes |
| Portal: `pipewiresrc always-copy provide-clock=false`, square pixels, videoconvert, videoscale add-borders (recording R9) | screen.rs:525-535, 736-749 | yes |
| Portal types and cursor mode chosen from what the portal offers (version 1 has no cursor modes) | crates/platform/src/linux/screencast.rs:28-41, 174-180, 360-377 | yes (sway's and Hyprland's portals stay safe) |
| Encoder table: validated, order is the presenting GPU's vendor, then NVIDIA, AMD, Intel; Software is H.264 only (recording R4) | crates/record/src/encoders.rs:54-157, 268-340 | yes |
| VBR target with 1.5× maximum, GOP 1 s, no B-frames, p5 / quality, NVENC AQ (R4, hardening R14) | encoders.rs:342-431 | yes |
| Live: GOP 2 s, zerolatency/ULL/low-latency, VBV of 1/8 s on NVENC and x264 (live R3, T087) | encoders.rs:337-385 | yes; AMF, QSV and VA have no VBV (documented) |
| Range: videobalance full→limited, input matrix declared, n-threads when the matrix changes (recording R6) | crates/record/src/pipeline.rs:695-718, 924-977 | yes |
| D3D12 input goes to the encoder without a copy when it takes D3D12 memory, else d3d12download (R7 P2) | pipeline.rs:979-1027 | yes |
| AAC priming dropped, fragmented mp4mux, copy into a plain MP4 (R3/R4) | pipeline.rs:49-52, 743-800, 1051-1070 | yes |
| Feeder on grid deadlines (T086) | crates/record/src/feeder.rs (Pacer::frame/tick, timer thread at 273-312) | yes |
| Ignoring Windows timer throttling while timers are precise | crates/platform/src/windows/mod.rs:169-199 (PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION plus timeBeginPeriod) | yes. Without it, Windows 11 ignores timeBeginPeriod for an occluded or minimized process |

Conclusion of (a): the code follows the research everywhere checked. Gaps 1–3 below are new;
the rest add detail to items the reference comparison only touched.

## Gaps and risks for other PCs (b)

### 1. H.264 above 4096 pixels wide, and one Start failure removing an encoder for the whole run (must)
- **What we do.** A screen records at its native size rounded to even (app/src/recording.rs:173-184).
  The live is H.264 only. Encoders are validated only at 1280×720p30 (encoders.rs:268-283). Any
  failure at Start calls `mark_failed`, which removes that element until the app restarts
  (encoders.rs:155-157; app/src/app/recorder.rs:473-477; app/src/app/streamer.rs:714).
- **The problem.** Hardware H.264 tops out at 4096 wide: NVENC at 4096×4096 (NVIDIA Video Codec SDK
  support matrix), AMD VCN at about 4096×2176, Intel QSV at 4096. Super-ultrawide screens (5120×1440
  and 7680×2160) are common.
  - A Native H.264 recording or live of such a screen fails at Start.
  - The failure removes NVENC (or AMF/QSV) for every later recording in the run. The next H.264
    candidate is often x264, at 5120×1440 and up to 240 fps.
  - The same "removed for the run" happens on a transient failure: NVENC's concurrent-session limit
    when OBS, Discord or ShadowPlay already holds sessions, or a laptop dGPU that is waking up.
- **What references do.** OBS checks NVENC caps (`NV_ENC_CAPS_WIDTH_MAX`/`HEIGHT_MAX`) when it
  creates the encoder and reports the reason (plugins/obs-nvenc/nvenc.c, `nvenc_check_caps`/init).
  Sunshine queries the encoder's capabilities per display mode (src/nvenc/nvenc_base.cpp: init
  checks `NV_ENC_CAPS_WIDTH_MAX`).
- **Recommendation.**
  - Read the encoder's sink pad template width/height range (GStreamer nvcodec, amf, qsv and va
    advertise it) before Start, and offer only codecs whose range fits. For the live, scale down to
    ≤4096 wide automatically, or make Native unavailable for H.264 above that.
  - Keep `mark_failed` only for errors that will repeat (open or validation errors), not for
    resource or size errors, or retry once on the next Start.

### 2. Linux VA on Intel and multi-GPU element names (must)
- **What we do.** The candidates are only `vah264enc`, `vah265enc` and `vaav1enc` (encoders.rs:54-69).
- **The problem.**
  - Recent Intel GPUs expose only the low-power entry point (VAEntrypointEncSliceLP), so GStreamer
    registers only `vah264lpenc`, `vah265lpenc` and `vaav1lpenc`. This is reported for Meteor Lake
    (Intel forum, "Not able to detect GstVA encoders", community.intel.com/.../m-p/1610646; element
    docs gstreamer.freedesktop.org/documentation/va/vah264lpenc.html). It is generally the case for
    HEVC/AV1 on Gen11+ and Arc.
  - Result: Intel Linux users get no hardware encoder at all and fall back to x264.
  - A second GPU's elements carry the device in the name (`varenderD129h264enc`,
    `nvh264device1enc`, `qsvh264device1enc`, `amfh264device1enc`), so they are never candidates.
    This matters on a hybrid laptop where the encoder GPU is not device 0.
- **Recommendation.**
  - Add the `*lpenc` variants after the non-LP ones.
  - Better: build the candidates from the registry (factories of klass `Encoder/Video/Hardware`
    with the codec's caps), as gst-plugins-rs' `webrtcsink` does with its encoder discovery.
    Validate each one and take the vendor from the `vendor-id`/`device-path` properties that va,
    qsv and nvcodec expose.

### 3. Setting properties from text can panic (should)
- `encoders::set` checks that the property exists, then calls `set_property_from_str`
  (encoders.rs:335-340).
- In gstreamer-rs 0.25 that function calls `.unwrap()` on the parse
  (~/.cargo/registry/.../gstreamer-0.25.4/src/gobject.rs:100-106).
- An enum nick a given GStreamer build does not know panics on the encoder-table worker or at
  Start, for example `preset=p5`, `usage=ultra-low-latency`, `rate-control=vbr`, or
  `leaky-type=downstream`.
- GStreamer 1.28 is required (README), but Linux users get their distro's build.
- **Fix:** parse with `glib::Value::deserialize_with_pspec` (or `value_from_property_str`) and log
  instead of panicking.

### 4. Hybrid-GPU laptops: three different adapter choices (should; test on one laptop)
- **What we do.**
  - The preview: wgpu with `PowerPreference::HighPerformance` (app/src/render/gpu.rs:280), the dGPU.
  - The WGC capture: a D3D11 device on the default adapter (gpu_capture.rs:557-569), usually the
    iGPU that drives the internal panel.
  - The d3d12 elements: GStreamer's default adapter.
  - The encoder: preferred by the presenting GPU's vendor (encoders.rs:109-151), so NVENC.
- **The problem.** On a laptop, frames are captured on the iGPU and handed as D3D12 memory to
  NVENC on the dGPU. GStreamer then copies across adapters (or through system memory). The screen
  preview already goes D3D12 → system memory → wgpu (screen.rs:331-332).
- **What references do.**
  - OBS creates its graphics device on the adapter of the monitor it shows on and warns about the
    hybrid mismatch (libobs-d3d11/d3d11-subsystem.cpp, `InitFactory`/`InitAdapter`, and the "hybrid
    laptop" display-capture notice; duplicator-monitor-capture.c:250-278 moves to WGC there).
  - Chromium and Firefox composite on the default adapter, not the high-performance one.
- **Recommendation.**
  - Choose one adapter: the one with the window's monitor (`IDXGIOutput` → adapter LUID).
  - Pass it to wgpu (match by LUID) and to `D3D11CreateDevice`, and set the d3d12 elements'
    `adapter-luid`.
  - Prefer the encoder on that adapter.
  - At minimum, drop HighPerformance for the preview (it only uploads and draws one quad), and log
    the adapters at start.

### 5. Device capture (Windows): Media Foundation only (should)
- device.rs:40-41 and 80 keep only the `mediafoundation` provider.
- **Missing:** cards that expose only a DirectShow filter: Blackmagic DeckLink/Intensity (DShow
  filter only; OBS has a separate DeckLink plugin), some older Elgato and AVerMedia drivers, and
  virtual cameras.
- **Reference:** Chromium enumerates MF and then adds the "DirectShow-only" devices
  (media/capture/video/win/video_capture_device_factory_win.cc,
  `AugmentDevicesListWithDirectShowOnlyDevices`, checked 2026-12-21). OBS uses DirectShow for all
  devices (plugins/win-dshow, libdshowcapture).
- **Recommendation:** list GStreamer's `dshowvideosrc` provider (gst-plugins-bad `directshow`) for
  devices with no MF twin (match by name), with the same mode logic.

### 6. Device modes with size ranges are dropped (should)
- `modes_from_caps` requires fixed int width and height (crates/capture/src/mode.rs:186-191).
- Devices that report stepwise or continuous sizes produce an empty mode list: Magewell Pro Capture
  and other PCIe cards on V4L2, v4l2loopback, some MF virtual devices.
- **Reference:** OBS linux-v4l2 lists stepwise sizes as a fixed set of common resolutions
  (plugins/linux-v4l2/v4l2-input.c, `v4l2_resolution_list` with `v4l2_framesizes`, STEPWISE and
  CONTINUOUS branches).
- **Recommendation:** expand an IntRange into the standard sizes within it, the same way frame-rate
  ranges are already expanded.

### 7. Colour of capture cards: matrix trust, P010/HDR, auto range one-way (should)
- **Matrix.** session.rs:974-980 trusts the declared matrix (correct per R6's C920 fix). The catch:
  a UVC device without a Color Matching descriptor defaults to SMPTE 170M (BT.601) at any size
  (UVC 1.5 spec, Color Matching Descriptor defaults). Many HDMI capture chips send BT.709 data at
  1080p while declaring nothing or BT.601.
  - OBS lets the user pick Color Space and Range per device (win-dshow "Color Space"/"Color Range";
    linux-v4l2 likewise).
  - Recommendation: a per-device matrix override (Auto / 601 / 709), as already exists for range.
- **P010.** HDR cards (Elgato 4K60 Pro/S+) offering P010 or BT.2020 PQ: converted to NV12 on the
  CPU (session.rs:524-528) with no tone map. The colorimetry falls back to BT.709 (matrix_of
  returns None for 2020). Picture washed out. Nice to have: detect PQ and warn, or tone map.
- **CPU conversions run on one thread.** The session's `videoconvert` (session.rs:522, 527), the
  portal's `videoconvert`/`videoscale` (screen.rs:746-748) and the recording's `videobalance` and
  `videoconvert` when the matrix is equal (pipeline.rs:927-931) all run without `n-threads`.
  At 4K60 YUY2/P010 or a 4K/1440p144 portal on a laptop CPU this is several ms per frame on one
  core. Set `n-threads=0` everywhere: cheap, should.
- **Auto range** never returns to Limited, and 0.1% below 16 can come from edge undershoot from
  sharpening chips. Require evidence in several samplings, and reset on a mode or signal change.
  Should.

### 8. Linux portal stream on the CPU (should; mostly already listed)
- Already listed in reference-comparison §4.
- Extra risk: our caps accept only system memory. A compositor or portal that offers only DMA-BUF
  fails negotiation. gamescope and some xdg-desktop-portal-hyprland versions are the candidates.
  GNOME, KDE and wlroots offer SHM.
- **Reference:** OBS linux-pipewire negotiates DMA-BUF with modifiers and falls back to SHM
  (plugins/linux-pipewire/pipewire.c:343-362, 583-597).
- **Recommendation:** test on GNOME, sway and Hyprland. Later, accept `memory:DMABuf` and import it
  through `glupload`/`vapostproc`, or through GStreamer ≥1.24's `pipewiresrc` DMA_DRM caps.

### 9. Windows screen capture on other setups (should/nice)
- **HDR monitors.** The pool asks for BGRA8 (gpu_capture.rs:339, 479). Windows maps SDR content
  correctly and clips HDR content.
  - OBS and Sunshine use an R16G16B16A16Float pool and the SDR white level
    (libobs-winrt/winrt-capture.cpp:96-109, 576-590; Sunshine platform/windows/display_wgc.cpp).
  - Untested here: should test on one HDR screen, nice to do FP16 + tone map in d3d12convert.
- **Windows 10 / Windows 11 before 24H2.** Screens use DXGI (full rate), windows use WGC at about
  60 fps. DXGI fails across adapters on hybrid laptops; the hardening fallback is only WGC→DXGI,
  not the reverse.
  - OBS "auto" picks WGC on hybrid laptops (duplicator-monitor-capture.c:250-278).
  - Add DXGI→WGC on a DXGI start failure. Should.
- **DPI-unaware windows.** The client crop uses GetClientRect + ClientToScreen against
  EXTENDED_FRAME_BOUNDS (crates/platform/src/windows/capture.rs:494-518), the same as OBS
  (winrt-capture.cpp `get_client_box`). Test once with a DPI-unaware app on a 150% monitor. Nice.
- **GPU sync.** The probe showed no torn frames (hardening R3). It is the same immediate context,
  and GStreamer's 11→12 copy fences it. Correct.

### 10. Preview rendering (nice)
- **Present modes.** DX12 Mailbox→Immediate→Fifo, Vulkan Mailbox→Fifo, GL Fifo, with
  `desired_maximum_frame_latency=1` (gpu.rs:33-48, 299-304). Correct and low latency.
- **Surface format.** Chosen as "first non-sRGB" (gpu.rs:299). If a driver lists `Rgba16Float`
  or `Rgb10a2Unorm` first (Vulkan HDR surfaces), video would be read as linear or extended, and
  look wrong. Pick `Bgra8Unorm`/`Rgba8Unorm` explicitly. Should, trivial.
- **Chroma siting.** 4:2:0 chroma is sampled centre-sited; MPEG and H.264 sources are left-sited.
  A half-pixel chroma shift; nice.

### 11. Encoders and rate control (should/nice)
- **AMF/QSV and D3D12 memory.** AMF and QSV take no D3D12 memory, so every screen frame is
  downloaded to the CPU (pipeline.rs:1017-1025). On AMD/Intel-only PCs at 1440p144 or 4K this costs
  bandwidth and CPU.
  - Probe `d3d12download ! video/x-raw(memory:D3D11Memory)`, or a D3D11 path for amf/qsv
    (GStreamer amf/qsv take D3D11Memory). Should for AMD/Intel users.
- **Live rate control.** VBR 1.5× with VBV of 1/8 s on NVENC and x264, nothing on AMF/QSV/VA.
  - Sunshine uses CBR with a one-frame VBV (nvenc_base.cpp:258-280). OBS recommends CBR for
    streaming.
  - AMF: `rate-control=lcvbr` (latency-constrained VBR) is the element's low-latency mode. QSV and
    VA: set `max-bitrate` with CBR.
  - NVENC: add `tune=ultra-low-latency` (what Sunshine sets). p5 on low-end NVENC (Pascal/MX) at
    1440p120 may not keep up; consider p4 for the live. Should.
- **Real-time capacity.** Validation at 720p30 does not prove 4K144 or 1440p240 in real time
  (x264 on a laptop, older NVENC). The appsrc then drops leaky (pipeline.rs:677-692) with no
  user-visible cause.
  - Log or notify when the feeder's counts or appsrc drops pass a threshold, as OBS's
    "Encoding overloaded" does. Should.
- **Colour signalling.** VUI colour signalling (colr/nclx) is not checked per encoder (AMF and VA
  are unknown). Probe each with ffprobe for color_range/primaries/matrix. Nice.
- **AAC.** `avenc_aac` at 48 kHz with the priming fix is correct. mp4mux writes no edit list (known).

### 12. Live media (correct)
- isofmp4mux asks for a key unit at each fragment start; every encoder honours it (P2b). GOP 2 s
  is the fallback. No B-frames and no lookahead.
- The shape matches Sunshine's. Only the rate-control points in 11 remain.

## Sources
- Chromium: media/capture/video/win/video_capture_device_factory_win.cc
  (`AugmentDevicesListWithDirectShowOnlyDevices`), fetched 2026-12-21.
- Intel / GStreamer VA LP-only:
  https://community.intel.com/t5/Media-Intel-Video-Processing/Not-able-to-detect-GstVA-encoders-using-gst-inspect/m-p/1610646,
  https://gstreamer.freedesktop.org/documentation/va/vah264lpenc.html
- OBS / Sunshine paths: from reference-comparison.md (commits 95befa2 / 1017780) plus those named
  above.
- NVENC limits: NVIDIA Video Codec SDK support matrix (H.264 max 4096×4096, HEVC/AV1 8192). From
  memory, not fetched; confirm before writing it into a spec.
- gstreamer-rs 0.25.4 `set_property_from_str` unwrap: local cargo registry.
