# Viewer delay: continuous fMP4 (A) against HLS (B)

Spike on the branch `spike/live-delay` (`spike/live-delay/`), 2026-12-10, to set SC-004's target.

## Setup

- Source: a 1280 × 760 Edge window showing the PC clock (UTC, milliseconds), captured alone
  through WGC (`d3d12screencapturesrc`; the window delivered about 30 fps). Scaled to 1920 × 1080.
- One encoding, the recording's settings: `nvh264enc`, VBR 6000 kbit/s (9000 maximum), a key
  frame every 1 s, no B-frames, preset p5, zero latency. Muxed once by `isofmp4mux` into 1 s
  fragments of 100 ms chunks.
- **A**: one HTTP response per viewer carrying the init segment, the chunks since the last key
  chunk, then each new chunk as it comes. The page plays it with ManagedMediaSource (MediaSource
  elsewhere) and holds 0.3 s ahead of the playhead (a 1.08× rate above 0.45 s, a jump above 1 s).
- **B**: HLS with 1 s segments cut by the server from the same chunks (key chunk to key chunk),
  a 5-segment playlist, played by Safari's native HLS.
- Viewer: an iPhone 12 on iOS 27.2 (Safari 27.2), on another network, reaching the PC through the
  router's forwarded port 8787. The page showed the PC's time, synced with the server through the
  sample with the shortest round trip (17–19 ms on Wi-Fi, 64–72 ms on 5G). Each screenshot shows
  the PC's time now and the clock inside the video: the difference is the delay, from the PC's
  screen to the phone's screen.

## Results

| Network | Path | Delay (each screenshot) | Player buffer |
|---|---|---|---|
| Wi-Fi | A | 0.505 s, 0.521 s, 0.513 s | 0.33–0.34 s |
| 5G | A | 0.514 s, 0.516 s | 0.35–0.39 s |
| Wi-Fi | B | 4.196 s, 4.187 s | 2.1–2.5 s |
| 5G | B | 3.932 s, 3.927 s | 2.0–2.2 s |

No frame was dropped in any run. A's delay is about 0.5 s on both networks: the network adds a
few tens of milliseconds. B's is about 4 s even with 1 s segments: Safari keeps about 2 s
buffered on its own, plus the segment that must close before it is listed.

## Findings for the plan

- `hlscmafsink` (gst-plugins-rs, GStreamer 1.28.8, Windows) left some segment files truncated
  for good (sizes stuck at multiples of 8 KiB, such as 24576 and 114688 bytes) and lists a segment
  before its file is complete; Safari then plays nothing. Cutting the segments in the server from
  the muxer's chunks avoided both, and keeps every path on the same muxed data (FR-024a).
- A starts at the last key chunk, so a new viewer starts at most one key frame interval (1 s)
  behind and catches up through the jump to the live edge.
