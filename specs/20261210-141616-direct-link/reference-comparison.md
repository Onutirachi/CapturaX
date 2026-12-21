# CapturaX compared with OBS Studio and Sunshine (2026-12-15)

Read-only comparison of the source code of OBS Studio (`obsproject/obs-studio`, commit 95befa2,
2026-12-14) and Sunshine (`LizardByte/Sunshine`, commit 1017780, 2026-12-14) with ours, in five
areas. Nothing was run from either project. OBS paths start at the repository root; Sunshine
paths at `src/`. "Confirmed" means checked by running code or by hand; the rest is reading only.
No decision is taken here: each item becomes a task or a spec change only when the maintainer
says so.

## 1. Video pacing and timestamps (the feeder)

Both projects **pull** at the output's deadlines; ours **pushes**.

- OBS: the graphics thread sleeps to absolute deadlines (`libobs/obs-video.c:808-832`,
  `video_sleep`); a late wake that missed N ticks outputs the frame N times (`count`, counted as
  lagged; `libobs/media-io/video-io.c:167-181, 509-535`); the encoder's pts is a frame counter
  (`libobs/obs-encoder.c:1630-1637`). Screen and window sources just hand over their newest
  texture; async sources (capture cards) give the newest frame not after the tick, 2 ms slack
  (`libobs/obs-source.c:4174-4189`).
- Sunshine: sleeps to `group_start + n/fps` and takes the newest picture
  (`platform/windows/display_base.cpp:276-301`); pts is the frame number (`video.cpp:2086`).
- Ours: each frame picks its slot from its capture time, a timer repeats after 1.5 intervals
  (`crates/record/src/feeder.rs`). Every finding so far came from the two paths racing for a slot
  (T085's lost frames, T051's empty slots, T086).
- **Confirmed regression (R21's "next slot" rule)**: when the source is faster than the output
  (144→60, 120→60, 60→30), the second frame of slot k takes slot k+1, the frame that belonged
  there is dropped, and the shift stays: the video is stamped about one output frame late
  (simulated mean `stamp − capture`: +21.8 ms at 144→60, +23.2 at 120→60, +39.9 at 60→30; the
  old drop rule: +5.3, +6.7). Audio is stamped at capture time, so A/V is off by more than
  SC-003's ±20 ms whenever a recording or live runs below its session's rate. The unit tests
  check slot continuity, not `stamp − capture`.
- Also: the repeat timer keys on arrival time while slots key on capture time (≈3.5 ms of margin
  at 144); rates are integers only (a 59.94 card at 60 gains a duplicate every ~16.7 s; the plain
  copy writes `framerate=0/1`); the buffer duration is the truncated interval.
- **Recommendation**: replace the `Pacer` with a ticker on absolute grid deadlines that emits the
  newest frame whose pts is not after the slot (else the last one), one frame per slot by
  construction: OBS's and Sunshine's model. Cost: up to one interval of extra live delay (T/2 on
  average), to measure against SC-004. This supersedes T086. Carry the rate as a fraction.

## 2. Windows screen and window capture

Same as OBS: `MinUpdateInterval` at half the period with `IsPropertyPresent`
(`libobs-winrt/winrt-capture.cpp:35-44, 412-422`), client-area crop, `Recreate` on resize,
`SystemRelativeTime` (as Sunshine, `platform/windows/display_wgc.cpp:232`).

Missing or worse:
- **GPU sync of our D3D11 copy into GStreamer's D3D12 import** (unconfirmed): no fence or keyed
  mutex; Sunshine uses keyed-mutex shared textures (`platform/windows/display_vram.cpp:1886-1898,
  1977`). A reused spare texture may be overwritten while D3D12 reads it: torn frames under load.
  Read `d3d12upload`'s 11-to-12 path or run a stress probe.
- **Device lost** (driver reset or update): OBS rebuilds every WGC session
  (`winrt-capture.cpp:217-247, 301-373`); ours stops silently (`gpu_capture.rs` logs errors at
  debug only).
- **Display sleep**: Sunshine holds `ES_DISPLAY_REQUIRED` (`display_base.cpp:254-261`); we never
  do, so an idle monitor can sleep during a live or recording.
- **Cursor in a window capture**: OBS hides it while the window's process is not in the
  foreground (`plugins/win-capture/window-capture.c:641-667`); ours always shows it.
- **Border**: OBS asks `GraphicsCaptureAccess::RequestAccessAsync(Borderless)` first
  (`winrt-capture.cpp:424-429`); ours ignores a failure.
- **Minimized at start**: OBS does not start WGC on a minimized window
  (`window-capture.c:637-639`); ours does (untested).
- **HDR**: OBS and Sunshine use an FP16 pool and the SDR white level
  (`winrt-capture.cpp:96-109, 576-590`); ours is BGRA8 and untested on HDR.
- **Before 24H2**: DXGI for screens with no fallback; OBS moves to WGC on hybrid laptops
  (`duplicator-monitor-capture.c:250-278`). If our WGC start fails, no fallback to duplication.
- Not ours to fix: Chrome stops painting a covered window (its occlusion tracking); neither
  project works around it.

## 3. Audio

Ours is better on drift (a PI rate follower; OBS snaps timestamps within 70 ms and jumps beyond,
`libobs/obs-source.c:1501, 1621-1690`), latency (IAudioClient3 minimum period, exclusive mode),
and per-app capture (session-driven, process trees, several exclusions; OBS captures one app's
tree, `plugins/win-wasapi/win-wasapi.cpp:717-741`, Sunshine none; Linux: PipeWire null sink and
links, neither has it).

Missing or worse:
- `AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR` / `DATA_DISCONTINUITY` never checked; a zero or bad QPC
  restarts the follower and can cut real audio (OBS checks it, `win-wasapi.cpp:1059`).
- A per-app stream that failed to activate is never retried (OBS retries every 3 s).
- No per-device A/V sync offset (OBS `sync_offset`, `obs-source.c:1687`); the preview's audio is
  not lined up with its video either (OBS monitoring holds or drops beyond 75 ms,
  `libobs/audio-monitoring/win32/wasapi-output.c:52-128`). Measure first.
- The resampler is 4-point cubic: fine for drift, weak for 44.1↔48 kHz.
- The fixed 200 ms silence horizon cuts a late source's audio; OBS grows its buffering instead
  (unmeasured).
- R16's 5-minute resync has no counterpart in either project; prove whether the growth is
  Voicemeeter's (outside CapturaX) and remove the resync if so.

## 4. Capture devices and Linux screen capture

Same as or better than OBS: mode choice, MJPEG decode on the GPU, newest-frame-only buffering,
presentation of each new frame, replug and wake handling.

Missing or worse:
- **No mid-stream watchdog**: OBS V4L2 restarts the stream after 5 periods without a frame
  (`plugins/linux-v4l2/v4l2-input.c:174-230`); ours checks NoSignal only before the first frame,
  so an HDMI signal loss freezes silently (and recording or live repeat the last frame).
- **Linux portal path on the CPU**: `pipewiresrc always-copy=true`, CPU `videoconvert` and
  `videoscale`; OBS and Sunshine use a native PipeWire stream with DMA-BUF modifiers, latest
  buffer, empty-chunk skipping (`plugins/linux-pipewire/pipewire.c:343-362, 583-597, 730-744`;
  Sunshine `platform/linux/pipewire.cpp:1198-1241`).
- A saved portal token that yields no streams fails; Sunshine clears it and asks again
  (`platform/linux/portalgrab.cpp:482-484`).
- Auto range never switches back once it chose Full.
- Media Foundation only on Windows: DirectShow-only cards are invisible (inferred).
- No deinterlacing; P010 flattened to NV12 (no HDR).

## 5. Encoding, recording, live delivery

The live's encoder shape is close to Sunshine's (no B-frames, no lookahead, low-latency tune);
the key-chunk skip for slow viewers is sound for one shared encode.

Missing or worse:
- **No VBV limit on NVENC, AMF and QSV for the live**: Sunshine uses a one-frame VBV
  (`nvenc/nvenc_base.cpp:258-280`); with VBR at 1.5× and a key frame every second, frame bursts
  can make chunks late on real uplinks.
- Slow-viewer detection counts only our queue, not the kernel socket buffer; untested under a
  throttled link.
- Recording: no spatial or temporal AQ (a free quality gain); no B-frames because `mp4mux` writes
  no edit list (OBS's muxer does, `plugins/obs-outputs/mp4-mux.c:1851-1906`).
- Finishing a recording copies the whole file; OBS rewrites the fragmented file in place (writes
  `moov` and turns the placeholder into one `mdat`, `mp4-mux.c:2967-3030`).
- AMF downloads every frame to the CPU; Linux scales the second consumer on the CPU.
