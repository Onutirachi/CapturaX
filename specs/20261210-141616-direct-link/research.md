# Research: Direct Link Live

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md) | **Date**: 2026-12-10

Each item: the decision, why, and what else was considered. Items marked **to probe** are
checked by the first tasks, before the code that depends on them (probes P1–P6, written to
`measurements/probes.md`).

## R1. One encoding, one muxed stream, chunks in the server

**Decision**: the live is one GStreamer pipeline in `crates/record` (the recording's, with a
stream output, R3). Its muxer gives a fragmented MP4 cut in **chunks** of about 100 ms, each a
`moof` + `mdat` holding both tracks (H.264 and AAC). The app hands every chunk to the live
server (`crates/live`), which keeps:

- the **init segment** (`ftyp` + `moov`) of the current run;
- the chunks since the last **key chunk** (a chunk whose first video sample is a sync sample);
- for the fallback (R5), HLS segments cut from the same chunks, key chunk to key chunk.

Every viewer, on every path, reads these same bytes (FR-024a): nothing is encoded per path or
per viewer, and nothing adapts the bitrate.

**Rationale**: the spike ([measurements/live-delay.md](measurements/live-delay.md)) measured
about 0.5 s from the PC's screen to an iPhone over Wi-Fi and 5G with exactly this shape, and the
fallback cut from the same chunks avoided `hlscmafsink`'s truncated files on Windows. One muxed
stream keeps audio and video on one clock to the viewer (FR-022, constitution III).

**Alternatives**: WebRTC from the PC (needs signaling, ICE and DTLS in the app; its bandwidth
adaptation lowers quality by design, the very thing FR-024a forbids, spec Clarifications); HLS or
LL-HLS only (about 4 s, SC-004's 1 s fails); MPEG-TS over HTTP played by mpegts.js (a JS
remuxer the page would carry; MSE plays fMP4 directly); separate audio and video streams
(two SourceBuffers to keep aligned, no gain).

## R2. The muxer: `isofmp4mux` (gst-plugins-rs `isobmff`) — probed (P1a, P1b)

**Decision**: `isofmp4mux fragment-duration=1000000000 chunk-duration=100000000` into an
`appsink`, the element the spike measured. Its output is R4's shape: `ftyp` + `moov`, then at
each 1 s fragment a `styp`, and every 100 ms one `moof` holding **both** tracks' `traf`s with one
`mdat`. It asks the encoder for a key frame at each fragment start (a `force-key-unit` event
upstream), so every fragment opens on a key chunk whatever the encoder's own GOP does.

It is in the Windows GStreamer installer and in Arch's `extra` repository as
`gst-plugin-isobmff` (a split package of gst-plugins-rs, MPL-2.0, GPL-3.0 compatible); the plan's
earlier "not packaged for CachyOS" came from looking for an `fmp4` package. The CachyOS test PC
installs it (maintainer, 2026-12-10); the bundling spec ships it with GStreamer (constitution VI),
and the app's Linux requirements list it.

P1a (measurements/probes.md) found that `mp4mux streamable=true fragment-duration=100`, the
recording's muxer and the first choice here, writes **one `moof` per track** (video every 100 ms,
audio every 85 ms, interleaved), never both tracks in one chunk; it also holds each chunk about
80 ms after its last frame against about 30 ms for `isofmp4mux` (P2), and it sends no key frame
requests, which AMF needs (R3). P1b (measurements/probes.md) confirmed playback of the muxed stream through MSE in Chrome, Edge
and Firefox and ManagedMediaSource on the iPhone (audio and video in one SourceBuffer, no frame
dropped), the HLS fallback cut from it on the iPhone (and natively in Chrome and Edge 158), and the
spike's ~0.5 s on the PC; the iPhone's ~0.8 s comes from the page's edge control (R7).

**Rationale**: the shape R4 and R5 need, the lower delay, and key frames on time on every
encoder. B-frames stay off (R3), so no composition offsets; the recording keeps `mp4mux`
(recording R4) and is unchanged.

**Alternatives**: `mp4mux streamable` (P1a: per-track fragments, ~50 ms more delay, the app
would have to regroup fragments and request key frames itself); a muxer of our own (custom media
code, constitution III: not justified while a GStreamer element does it).

## R3. The live pipeline in `crates/record`

**Decision**: `record::pipeline::Plan` gains an **output** and a **track layout**:

```text
appsrc(video) ! [scale/rate to the plan, R10] ! [range to limited] ! encoder(live) ! h264parse ─┐
appsrc(source) ! volume ─┐                                                                     │
… one per source …       ├ audiomixer ! avenc_aac(128k) ! aacparse ────────────────────────────┤
                         ┘    isofmp4mux fragment-duration=1 s chunk-duration=100 ms ! appsink
```

- `Output::File(path)` is today's recording; `Output::Stream(on_chunk)` ends in an `appsink`
  whose samples (byte buffers in muxer order) go to `on_chunk` on the streaming thread.
- `Tracks::Separate` is today's (mix + one per source); `Tracks::MixOnly` (the live, FR-009)
  makes only the mix: each source's `volume` goes straight into the `audiomixer`, no per-source
  encoder.
- Audio bitrate is part of the plan: 160 kb/s per recording track, 128 kb/s for the live (spec
  Assumptions).
- The **feeder** (recording R8) is unchanged: it repeats the last frame of a minimized window or
  a lost device (FR-007), and drops frames above the plan's rate.
- Video **only H.264** (FR-011): the live asks `encoders::order` for H.264 only; the table, its
  validation, `mark_failed` and the Software fallback are the recording's (recording R4).
- **Encoder settings for a live** (`encoders::configure_live`): the recording's VBR, 1.5× max,
  no B-frames, a **GOP of 2 s**, plus each encoder's low-delay switch: NVENC `zerolatency=true
  rc-lookahead=0`, AMF `usage=ultra-low-latency`, QSV `low-latency=true`, VA `target-usage`
  unchanged with `b-frames=0`, x264 `tune=zerolatency` (no lookahead; x264's
  `sliced-threads=true` stays). The spike ran NVENC with these settings at 0.5 s. P2 checked
  them (measurements/probes.md): every property exists; NVENC and x264 honor the GOP with no
  B-frames; **AMF in `ultra-low-latency` ignores `gop-size`** and gets its key frames from the
  muxer's requests (R2), and without `ultra-low-latency` it does not keep 1080p60 in real time on
  the iGPU (3.5 s and growing), so the switch is required, not a preference. QSV and VA were not
  available to test and keep the settings above.
- **A bounded frame size for the live** (T087, reference-comparison.md §5): with no VBV set,
  NVENC let a single frame of real screen content reach 263 KB at 8 Mb/s (a 100 ms chunk 349 KB,
  3.5 times its share; `target/t087`'s probe on T051's window recording), which an upload at
  the live's rate sends in a third of a second. The live sets a VBV of an eighth of a second of
  the maximum rate (NVENC `vbv-buffer-size`, x264 `vbv-bufsize`): the largest frame 143 KB, the
  largest chunk 240 KB. Not one frame as Sunshine (its stream has no periodic key frame; ours has
  one a second, which a one-frame buffer would starve). AMF's element has no buffer size here
  (GStreamer 1.28.8); QSV and VA not available to test. The recording keeps no VBV of its own.
- **The key frame every second comes from the muxer**: `isofmp4mux` asks for one at each
  fragment start (R2), and every encoder tried honors it (P2b: NVENC, AMF, x264, D3D12,
  OpenH264). The encoder's own GOP is only a fallback, at 2 s so it never meets a request: with
  1 s, x264 on CachyOS gave its own key frame one frame before the muxer's in every 20 s run (two
  key frames 17 ms apart, one wasted); with 2 s, never (P2b). A lost request then gives a 2 s
  key window, within R4's limit.
- The **still** for the live screenshot is the recording's (`Recorder::still`, FR-036).

The type is still `Recorder`; the app holds two (one recording, one live). The name stays: the
crate is "encoders, the encoding pipeline and its outputs".

**Rationale**: FR-011 and the spec's Context ask the live to reuse the recording's capture,
per-app sound and encoders. One pipeline builder keeps one place for the clock, priming and range
rules that took the recording several fixes (recording R4, R6).

**Alternatives**: a second crate with its own pipeline (duplicates R4/R6's fixes); one encoder
shared by the recording and the live (different bitrates, resolutions and key frame needs; the
constitution makes them separate outputs).

## R4. The chunker and the stream route

**Decision**: `crates/live/src/chunks.rs`, pure and unit tested (the spike's parser in Rust):

- reads boxes (32- and 64-bit sizes) from the bytes the muxer gives, across buffer bounds;
- before the first `moof`: `ftyp` and `moov` are the init segment; reads from `moov` the video
  track's timescale and the `avcC` profile for the page's codec string (`avc1.PPCCLL`) and the
  audio's `mp4a.40.2`;
- each `moof` + following `mdat` (with any `styp` or `prft` before them) is one chunk; it is a
  key chunk when the video `traf`'s first sample is a sync sample (`trun` first-sample flags,
  else `tfhd` default flags, else `trex`'s);
- keeps the chunks since the last key chunk (at most 2 s: a source that gives no key frame is an
  encoder fault, logged) and hands each new chunk to the viewers (R6).

A viewer's continuous stream (`/live.mp4`) is: the init segment, the chunks since the last key
chunk, then each new chunk. A new viewer therefore starts at most 1 s behind and the page's live
edge control (R7) catches up.

## R5. The fallback: HLS segments cut from the same chunks

**Decision**: a browser without `MediaSource` or `ManagedMediaSource` that plays HLS natively
(iPhones before iOS 17.1) gets `/hls/live.m3u8`: segments cut in the server from key chunk to key
chunk (1 s: the muxer's key frame requests, R3), a 5-segment sliding playlist, `#EXT-X-MAP` to the init segment,
segment durations from the `tfdt` difference, `#EXT-X-INDEPENDENT-SEGMENTS`, the last 8
segments kept. Range requests are answered (Safari asks for them).

**Rationale**: the spike measured about 4 s on the iPhone 12 with exactly this; SC-004 allows 5.
LL-HLS (partial segments, blocking playlist reload) would bring it near 1–2 s, but the browsers
that need the fallback are few and old; not worth the server code now.

**Alternatives**: `hlscmafsink` (truncated files on Windows, the spike); no fallback (the spec
asks for one, FR-024b).

## R6. The server: std threads, `httparse`, one dual-stack socket

**Decision**: `crates/live/src/server.rs`, no async runtime:

- **One listening socket** on `[::]:port` with `IPV6_V6ONLY` off, so IPv4, IPv6 and the local
  network reach one server (FR-016); where the PC has IPv6 disabled, `0.0.0.0:port`. `socket2`
  sets the option before `bind` (std cannot); the bind's error is the **Port closed** state when
  another program holds the port (FR-013). On Windows the socket also gets `SO_EXCLUSIVEADDRUSE`
  before `bind` (P3): without it a dual-stack bind succeeds beside another program holding
  `0.0.0.0`, `127.0.0.1` or IPv6-only on the port, and the IPv4 connections go to that program.
  On Linux it gets `SO_REUSEADDR` (T084): without it the port is refused for about a minute after
  a live, while the connections the server closed wait in `TIME_WAIT` (T043 on CachyOS: Go live
  after Stop failed and Access read Port closed); on Linux the option frees only that, a bind
  beside a listening socket still fails (`SO_REUSEPORT`, which shares the port, is not set).
  `AddrInUse` is `BindError::InUse`; anything else, including `PermissionDenied` (a Hyper-V
  excluded port range), is `Refused`. `port_free` binds the same way. The bind is an OS call
  (socket2 has no `SO_EXCLUSIVEADDRUSE`, and constitution IV keeps platform conditions out of
  `crates/live`), so it lives in `crates/platform` (`net::listen`, `net::port_free`, socket2
  there); the app hands the bound listener to `Server::start`, and `BindError::from` reads the
  `io::Error` (decided in T018, 2026-12-11).
- An **acceptor thread**; a thread per connection (the limits keep it at most 128). Reads have a
  5 s timeout for the request head, heads over 8 KiB are refused, bodies over 256 bytes are
  refused, one request per connection for media (keep-alive only for small routes).
- Requests parsed by **`httparse`**; only the routes of [contracts/http.md](contracts/http.md);
  anything else `404`, other methods `405`, malformed `400`, then close.
- **Limits** (FR-021): 128 connections in total, 64 per address, 30 requests a second per
  address after a burst of 400 (token bucket), refused with `429`/`503` and closed. The viewer
  limit (FR-017) is separate: it counts viewers, not connections. Friends behind one router are one
  address, and a browser never asks again for a script that was refused, so the numbers hold ten
  pages opening at once: a page opens up to 6 connections and makes 26 requests (measured in Edge,
  2026-12-15). The first numbers (64, 12, 30 with no larger burst) left a second page on the spinner.
- **Headers** on every answer: `Content-Security-Policy: default-src 'none'; script-src 'self';
  style-src 'self'; img-src 'self' data:; font-src 'self'; media-src 'self' blob:; connect-src 'self';
  frame-ancestors 'none'; base-uri 'none'; form-action 'none'`, `X-Content-Type-Options:
  nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Resource-Policy: same-origin`,
  `Cache-Control: no-store`, no `Server` header.
- Static files are **embedded** in the binary (`include_bytes!`) and looked up in a fixed table
  by exact path: no path ever reaches the file system (FR-021).
- **Slow viewers** (FR-024): the chunker hands each chunk to every viewer's bounded queue (2 s
  of chunks); a viewer thread writes from its queue with a 10 s write timeout. When a queue is
  full, that viewer skips everything up to the next key chunk (its page then jumps to the live
  edge, R7); the encoder and the other viewers never wait. A write timeout closes the viewer.
- **The kernel's share of a slow viewer's lag** (T088, reference-comparison.md §5): the 2 s
  count only our queue; the system's send buffer grows by itself (Windows' auto-tuning, Linux's
  window: about a megabyte on loopback, half a minute of a test stream) and holds unmeasured lag
  before the queue fills. Each stream viewer's socket gets a fixed send buffer of half a second of
  the live's rate, measured on the key window's chunks when it connects (bytes over duration),
  at least 64 KiB and at most 4 MiB, so a slow viewer skips within about 2.5 s of lag (OBS sizes
  its socket buffer from the system's ideal backlog for the same reason, `rtmp-windows.c`).

**Rationale**: a few viewers and fixed routes need no async runtime; blocking threads are the
simplest readable design and match the app's style. The spec's limits keep the thread count
small.

**Alternatives**: `hyper`/`axum` on Tokio (a runtime and many crates for one small server;
spec #11's server may use them, it does not share this code); `tiny_http` (less maintained,
pulls more than `httparse`); a hand-written request parser (`httparse` is the parser hyper
uses, small, no dependencies, fuzzed).

## R7. The viewer page: TypeScript, MSE first, live edge control

**Decision**:

- Sources in `viewer/src/*.ts` (no framework), compiled by `tsc` to ES modules in
  `viewer/dist/`, which is **committed**, so building the app needs no Node.js; CI compiles
  again and fails when `viewer/dist` differs. The page's texts are in `viewer/lang/en.json` and
  `viewer/lang/pt-BR.json` (constitution: no hard-coded texts), picked from
  `navigator.languages` (Portuguese or English, else English, FR-026). The app embeds
  `viewer/index.html`, `viewer/dist/*`, `viewer/lang/*`, `viewer/style.css` and the logo and
  watermark SVGs from `brand/`. Spec #11's server serves the same folder.
- **Player choice** (FR-024b): `ManagedMediaSource` (Safari 17.1+), else `MediaSource`, with
  `isTypeSupported` of the stream's codecs; else native HLS (`canPlayType`
  `application/vnd.apple.mpegurl`) on `/hls/live.m3u8`; else the line "This browser cannot play
  the live."
- **Continuous path**: one `fetch` of `/live.mp4` read as a stream into one SourceBuffer
  (`mode = segments`); every 200 ms the page keeps 0.3 s ahead of the playhead: rate 1.08 above
  0.45 s, a jump to the edge above 1 s or when the playhead is outside the buffer; it removes
  what is more than 10 s behind (the spike's values, R1). P1b: on an iPhone 14 Pro Max (iOS
  27.2.1) with the muxed audio track the playhead stayed 0.6–0.8 s behind the buffered end at
  rate 1.08 without converging (delay ~0.8 s against ~0.5 s on the PC, sound on or off). An
  **improvement, not a blocker** (maintainer, 2026-12-11; within SC-004): the edge control checks
  that the rate change takes effect (playhead advance against the clock) and, where it does not,
  jumps to the edge from about 0.25 s above the target instead of 1 s. A stalled read (no byte for 3 s) or an
  ended one restarts the fetch (FR-029).
- **State** comes over `/api/events` (Server-Sent Events, R8): `live`, `minimized`,
  `restarting`, `password`, `ended`. The page's screens (FR-028) follow it.
- **One tab per browser** (FR-028a, `tabs.ts`): a tab whose stream opened tells the others over a
  `BroadcastChannel` when it did; the tab that started earlier lets go (the same instant is
  settled by a random name, so exactly one stays). Web Locks need HTTPS, which the direct link does
  not have. The tabs share one viewer key (R9) and the new stream opens before the old one
  closes, so the server's count never moves: no viewer sound, no "Live full" at the limit.
- **Volume on an iPhone** (FR-027): iOS 27 reads a volume set by the page back, then undoes it in a
  later task, so the page looks again 300 ms after setting it before it offers the slider.
- **Dock** (FR-027, as of 2026-12-14): the app's left dock (`controls.ts`) with Fullscreen
  (also a double click), Ambient light and Volume with the app's slider popovers (`popover.ts`:
  the hover, touch and keyboard rules of slider-button.slint, with an injected clock so they are
  tested), and Settings; hidden after 2.5 s without pointer movement unless a popover or the
  settings are open. The video starts muted. An iPhone's volume belongs to the phone (the page
  cannot set `volume`): there the button only mutes, without a popover.
- **Ambient light** (FR-027): the app's glow (`glow.ts`, the math of app/src/render/glow.rs and
  composite.wgsl): on each video frame (`requestVideoFrameCallback`, else animation frames) the
  picture is reduced in 2× canvas steps to the 32 × 18 field, eased with τ 150 ms (at most every
  15 ms, a fill after a 100 ms pause), blurred (σ 2), then drawn with a cubic B-spline onto a
  128 × 72 canvas saturated (1.5) and lifted (power 0.5), stretched 5 % past the stage at
  0.9 × the intensity. The earlier canvas drawn 10 times a second with a CSS blur looked like a
  stretched video (T043).
- **Look** (FR-026): `/api/status` gives the background (`theme` or `black`), the watermark
  (on/off) and the shadow (`always`, `ambient`, `off`) the app uses when the live (re)starts;
  the viewer's own choices (`prefs.ts`: theme, background, shadow, watermark; the light and its
  intensity) are kept in `localStorage` and win until Reset. The app's theme tones are copied
  into `style.css` (`data-theme` on the root overrides `prefers-color-scheme`), and Inter comes
  from the PC (`/inter.ttf`, the app's font; `font-src 'self'`).
- Pure parts (the live edge controller, the screen state machine, the language pick) are
  tested with Node's built-in test runner on the compiled modules.

**Rationale**: the constitution asks for HTML and TypeScript without a heavy framework, served
by the app and the server; committing the compiled JS keeps `cargo build` self-contained.

**Alternatives**: plain JavaScript with JSDoc types (not TypeScript as the constitution says);
compiling in `build.rs` (makes Node.js a build dependency of the app); a bundler (`esbuild`):
nothing to bundle in a handful of modules.

## R8. Status to the page: Server-Sent Events

**Decision**: `GET /api/events?k=<key>` is a `text/event-stream` that sends the live's state at
once and on every change, and a comment every 15 s (keeps mobile networks from closing it). On
**Stop** the server sends `ended`, closes every connection and the listener within 1 s, so the
page shows "Live ended" within 3 s (FR-020) and a reload gets no answer. On **Apply** it sends
`restarting`, closes the media connections, and `live` once the new run's first chunk is there;
the page shows the spinner over the last frame and fetches the stream again (FR-029, SC-005).
A minimized window source sends `minimized` and `live` when restored (FR-007).

**Rationale**: SSE is a plain GET (F33), reconnects by itself in every browser, and needs no
second protocol.

**Alternatives**: polling `/api/status` (up to a period late, more requests); in-band signals in
the media stream (not visible to the HLS fallback).

## R9. The password and the viewer key — the one exception to "GET only"

**Decision**:

- Every page asks `POST /api/key` once (body: the password as `text/plain`, at most 256 bytes;
  empty when the live has none). The answer is a **viewer key**: 128 random bits
  (`getrandom`), base64url. Every media and event route requires `?k=<key>`; without a valid
  key, `403` and no media byte (FR-018, SC-006). The key also identifies the viewer for the
  count and the limit (R11).
- The browser keeps its key (`localStorage`, `capturax.key`) and sends it with the request
  (`?k=`): while it lives, the answer is the same key, so a browser's tabs are one viewer (FR-028a).
  The password is checked first all the same.
- A wrong password answers `401`; the page clears and shakes the field. Repeated failures from
  one address wait before answering: none for the first 3, then 1 s, 2 s, 4 s, up to 30 s,
  reset after 10 minutes without failure (FR-018, edge case). The comparison takes constant
  time.
- **Apply** with a changed password revokes every key and sends `password` over the events;
  the page shows the password screen again (FR-018). A key also dies with the live.
- The password is kept in `capturax.toml` as written (it guards a live, not an account); the
  panel's field shows dots and saves at each edit, so **Go live** right after typing has all of it.
- The page keeps the accepted password as text in `localStorage` (`capturax.password`, so per
  address and port) and tries it before showing the password screen; `401` erases it. Nothing on
  the server, nothing to carry it to another address (maintainer, 2026-12-15).
- On `password` the page reads `/api/status` again: an Apply that took the password out goes on
  without asking. **Watch** with nobody answering shows "Live ended", which returns by itself with
  the next live (FR-020).

**Why POST** (FR-021 asks the plan to justify it): a GET would put the password in the URL, so
in the browser's history and in any log or proxy on the way. `POST /api/key` changes nothing in
the app: it only mints a key that reads the live. It is the server's only non-GET route; the
spec #11 server keeps the same route.

**Alternatives**: HTTP Basic authentication (the browser's own dialog, no page look, and the
password is sent again on every request); a cookie for the key (Safari's native HLS player does
not reliably send cookies on media requests; a key in the URL works for every path); a
challenge with a hash of the password (plain HTTP gives the stream to anyone who can see the
traffic anyway; it would protect only the password itself, at the cost of crypto code in the
page; HTTPS is out of scope).

## R10. Quality: modes, scaling and the automatic bitrate

**Decision**:

- **Device** (FR-010): the device runs in the mode the preview (or the recording) opened it in
  (FR-008); the live's **Resolution and FPS** list is **Native** (that mode) and, under
  "Lower", the device's own modes whose width, height and frame rate are all at most it, deduped
  by size and rate. A lower choice is made **in the live's pipeline** (`videoscale` with
  threads, then the feeder drops frames to the lower rate), never by changing the device's mode.
- **Screen or window**: Resolution (Native, 1440p, 1080p, 720p below native) and FPS (Native,
  120, 60, 30 below native), as the recording; when the screen session is the recording's at
  another size (R12), the live scales with borders in its pipeline (`d3d12convert` on Windows,
  `videoscale` on Linux).
- **Automatic bitrate** for the live, H.264, Mbps by output height and frame rate:

  | Height | ≤ 30 fps | ≤ 60 fps | > 60 fps |
  |---|---|---|---|
  | ≤ 480 | 1.5 | 2 | 2.5 |
  | ≤ 720 | 3 | 4 | 5 |
  | ≤ 1080 | 4.5 | 6 | 8 |
  | ≤ 1440 | 8 | 10 | 13 |
  | > 1440 | 12 | 16 | 20 |

  Manual: 1 to 50 Mbps. The line "≈ X Mbps/viewer" is video + 0.128, one decimal (1080p60
  automatic: "≈ 6.1 Mbps/viewer", the spec's FR-010 example).

**Rationale**: about 6 Mbps at 1080p60 is the spec's anchor (half the recording's: a home
upload is the limit, spec Assumptions); the spike's 6 Mbps NVENC stream looked sharp at 1080p.
Scaling in the live's own pipeline never touches the preview's device mode (constitution I).

**Alternatives**: reopening the device at the lower mode (changes the preview; FR-008 keeps the
preview's mode); the recording's table (12 Mbps at 1080p60: two viewers would fill many home
uploads).

## R11. Viewer count and limit

**Decision**: a viewer is a **key with media flowing**: a `/live.mp4` connection open, or a
`/hls/…` request in the last 4 s. The count changes when the first chunk is written to a new key
and when its media stops (connection closed, or 4 s without an HLS request); the app's footer
and bubble get it within 2 s (FR-025). The **limit** (FR-017) is checked when a key that is not
counted asks for media: at the limit, `403` with `full` and the page shows "Live full". A key
that reconnects after an Apply keeps its place for 10 s, so a full live stays full for the same
viewers. The PC's own addresses count like any other (FR-017). The page on "Live full" asks for the
media again every 5 s; there is no queue, the first to ask takes a freed place. The HLS fallback
asks for the playlist with `fetch` first, since a `<video>` does not say why it was refused.

**A page stopped in the background** (FR-024c, T092): once counted, a key also keeps its place and
its count while one of its `/api/events` connections is open. The page only closes its media and
keeps its events, so no new route and nothing for the client to declare. An event stream alone never
makes a viewer: the first chunk does. The event stream's thread must then notice a closed page within
FR-025's 2 s; today it finds out at the next keep-alive, up to 15 s later (it looks at the socket as
the media's does, `peer_open`). A short reconnection of the media stops moving the count too.
Considered: a request that says "paused" (a route that changes something in the app, against
FR-021), and not counting the page (the viewer sounds would play each time it comes back;
maintainer, 2026-12-15).

## R12. Sources shared between the preview, the recording and the live — probed (P6)

**Decision**:

- **Devices**: the source hub (`app/src/sources.rs`) gains `Consumer::Live`; a device used by
  the preview, the recording and the live is one session with three consumers and two taps
  (FR-008). Unchanged otherwise (a lost device reopens with its taps, recording FR-013a).
- **Screens and windows on Windows**: today the recording owns its `ScreenSession`. A
  **screen hub** (`app/src/screens.rs`, the same consumer model, generic over a backend and
  unit tested) shares one session per monitor path or window handle between the recording and
  the live. The session runs at the size and rate of the first consumer; the other consumer
  scales in its own pipeline (R10). For the second consumer, **Native** means the session's size
  and rate (the most it can get), and a lower choice scales down from it; nothing scales up
  (FR-010: "never above the source"). Its Quality select lists only what is at most the session's. The window poll, the missing-screen poll and the
  "minimized"/"closed" events move into the hub and reach both consumers.
- **Linux portal**: a portal cast cannot be identified as "the same screen" (the portal gives
  only a node, and restore tokens are single-use), so the recording's and the live's are
  separate casts, each from its own pick. Recorded in the spec's FR-008 (plan, 2026-12-10).
- **Audio inputs**: the input hub (`app/src/inputs.rs`) already shares an open input between
  the preview and the recording through taps; the live adds taps the same way. Per-app sound:
  Windows process loopback streams and the Linux virtual sink are per output (each output has
  its own app list and exclusions), as the recording's.

## R13. Addresses: the PC's own, in the platform layer

**Decision**: `crates/platform/src/net.rs` (FR-041):

- `local_ipv4()`: the IPv4 address of the interface with the default route. Windows:
  `GetBestRoute2` to `0.0.0.0/0` then that interface's unicast addresses
  (`GetAdaptersAddresses`); Linux: `/proc/net/route` (default route's interface) and
  `getifaddrs`.
- `global_ipv6()`: a global unicast address (`2000::/3`, not ULA, not link-local, not deprecated,
  not tentative, preferred lifetime > 0), stable before temporary (FR-015). Windows:
  `GetAdaptersAddresses` (`SuffixOrigin` `IpSuffixOriginRandom` = temporary, `DadState`
  Preferred only); Linux: `/proc/net/if_inet6` (flag `0x01` temporary, `0x20` deprecated, `0x40`
  tentative; it has no lifetime column, the deprecated flag stands for it) (probe P5).
- `local_ipv6_for(global)` is not needed: the server listens on all addresses.

No network traffic (spec Clarifications). Read when Access is shown, at Go live and every 30 s
during a live.

## R14. UPnP: our own small IGD client

**Decision**: `crates/live/src/upnp.rs`, over std sockets (no OS call: portable code):

- **Discovery**: SSDP `M-SEARCH` to `239.255.255.250:1900` from the local IPv4 interface for
  `urn:schemas-upnp-org:device:InternetGatewayDevice:1` and `:2`, 2 s timeout; the first
  answer's `LOCATION`. One HTTP GET of the description; a small tag scanner finds the
  `WANIPConnection:1/2` (or `WANPPPConnection:1`; `:2` too, which the standard
  does not have but the Livebox announces, T053) and `WANIPv6FirewallControl:1` services'
  `controlURL`. Tested against saved descriptions of miniupnpd, a Fritz!Box and a TP-Link.
- **SOAP** (HTTP POST to the router, `Connection: close`): `GetExternalIPAddress`,
  `GetSpecificPortMappingEntry`, `AddPortMapping` (TCP, the port to the same port on the local
  IPv4, description "CapturaX", **lease 3600 s**, renewed every 20 minutes during a live),
  `DeletePortMapping`; IPv6: `AddPinhole` (any remote, the PC's global IPv6, the port, TCP,
  lease 3600 s), `UpdatePinhole` every 20 minutes, `DeletePinhole`.
- Errors: `718 ConflictInMappingEntry` (the port is mapped to another host) and `606`/`501`
  refusals are **Port closed**; `725 OnlyPermanentLeasesSupported` retries with lease 0.
- **Crash safety** (FR-016): every mapping and pinhole made is written to `capturax.toml`'s
  `[live] openings` (contracts/settings-file.md) as soon as it is made (the openings run in
  parallel and never delay the live's start, FR-019); the end of the
  live deletes them (within 2 s, in parallel with the server's shutdown) and clears the list;
  the next start deletes any left (only a mapping whose internal client is still this PC's
  address, checked with `GetSpecificPortMappingEntry`).
  Each entry keeps the service's type with its control URL: every request names the type, and
  trying the types in turn would depend on how each router refuses a wrong one (T054).
  An opening the router did not close at the end stays in the list for the next start, which clears
  the list whatever the router answers. The next start closes them even with UPnP now off (T055).
- **Only the local network** (T054, constitution V): requests go only to a private, link-local or
  loopback IPv4 address, whatever an SSDP answer, a description or the settings file says.
- **Known gap** (T054): miniupnpd (OpenWrt, ASUS and others) accepts `AddPinhole` only from the
  IPv6 address the pinhole is for (`PinholeVerification` in its `upnpsoap.c`, else `606`). This
  client talks to the router over IPv4, so those routers refuse the pinhole and the IPv6 link shows
  without a tag. Opening it there needs the control URL over IPv6 (SSDP on `ff02::c`). Accepted for
  this spec; kept in docs/product.md "Future ideas" (maintainer, 2026-12-15).
- **States** (FR-013): the router's external address in `100.64.0.0/10` or a private range is
  **CGNAT**; a mapping refused or the local bind failed is **Port closed**; no answer in 2 s is
  **No UPnP**. Before a live, a router that answers and a port that is free (or already mapped
  to this PC) show the green **UPnP** tag: it is what Go live will do.
- **Tested without a real router** (maintainer, 2026-12-10: no network with a UPnP router is
  available): the descriptions and SOAP answers come from public sources (miniupnpd's own
  sources and published captures of common routers), the fake IGD answers as they do, errors
  included, and every UPnP exchange is written to the log (action, HTTP status, UPnP error code,
  never more), so a user's report can show what a real router answered.

**Rationale**: the needed part of UPnP IGD is four SOAP actions and one discovery; no crate in
reach does the IPv6 pinhole (`igd-next` covers IPv4 only and pulls an HTTP client and an XML
crate), and the code is small and testable with a fake router (a test IGD on 127.0.0.1).

**Alternatives**: `igd-next` plus our own pinhole code (two clients for one router); NAT-PMP /
PCP (fewer routers; may come later if a need shows).

## R15. The public IPv4: settings, router, STUN

**Decision** (FR-013, constitution V 1.3.0), in order:

1. the settings' **Public address** (an IPv4 or a host name, shown as written, no tag);
2. the router's `GetExternalIPAddress` (UPnP on and a router answers);
3. a **STUN** Binding request (RFC 8489, 20 bytes, no attribute) over UDP, reading
   `XOR-MAPPED-ADDRESS`: `stun.cloudflare.com:3478`, then `stun.l.google.com:19302` if the first
   gives nothing in 1 s. Only when Access is shown or a live starts, and only when 1 and 2 gave
   nothing. Nothing else is sent. `crates/live/src/stun.rs`, pure encode/decode unit tested,
   about 80 lines.

During a live, the router's address is read again every 60 s (UPnP only); a change updates the
link and the tag (edge case). STUN is not repeated during a live.

**Rationale**: two independent well-known servers, both answering without account; no
dependency for 20 bytes of protocol.

## R16. Live state machine and Apply

**Decision**: `app/src/live.rs`, pure and unit tested, as `recording.rs`: states `Idle`,
`Starting`, `Live`, `Applying`, `Ending` (data-model.md "Live"). Commands out: open sources,
start the pipeline, start the server, open the router, stop. Events in: first chunk served,
encoder failed, source lost or closed, bind failed, sleep, hotkey, Apply, Stop.

- **Go live** (FR-019): bind the port first (a refusal ends Starting with **Port closed**, no
  sound), then the sources, the pipeline and the router openings in parallel; the live begins
  when the server holds its first key chunk, without waiting for the router (the panel closes, FR-005; the start sound plays,
  FR-035). Over 5 s without a chunk: **Try again**.
- **Apply** (FR-006): the server keeps listening and the router openings stay; the old pipeline
  gets EOS and is dropped without waiting for its end; sources not used any more are released
  and new ones opened; a new pipeline starts; its first key chunk replaces the init segment and
  sends `live`. Volumes never need Apply.
- **Pending changes**: the panel edits the saved Live settings directly; the running live keeps
  a copy of what it applied; a category's dot shows when its fields differ (volumes excluded).
  Changed and changed back: no dot, no Apply (edge case). At the live's end the saved settings
  already hold the last choices (FR-006).
- **End** (FR-020): `ended` to viewers, the server closes, the openings are deleted, the
  pipeline and sources are released, the stop sound plays.
- **Sleep** (edge case): before each event, and so at least once a second, the streamer reads the
  time since the system started, sleep included (`platform::uptime`), and the chunks served. More
  than 5 s since the last look, beyond the 100 ms each new chunk lasts, hands in `Sleep` first, so
  that what the sleep broke (a device, the encoder) does not name the reason. The chunks tell a
  sleep from a busy main thread. Rejected: the wall clock with no chunk at all (the plan until
  T074: chunks come out in the same second before and after a sleep, and a clock adjustment looks
  the same), and the system's count of its time asleep (on Linux `CLOCK_BOOTTIME` less
  `CLOCK_MONOTONIC`: it does not move in suspend-to-idle, measured on CachyOS).

## R17. Keys, tray, taskbar and the bubble

**Decision**:

- Hotkeys `live` (`Ctrl+Shift+F9`) and `live_screenshot` (none) join the table and its shared
  keys (recording R14).
- Tray: four icon variants (idle, recording, streaming, both); the streaming dot is blue
  (`#2f8fff`; the accent orange is the X's own color), the recording dot red; with both, the
  streaming one behind it, half a dot to its left. Menu item **Live** / **Stop live**.
- Taskbar (Windows): the window's own icon changes to the tray's variant (`WM_SETICON`, small and
  big). `SetOverlayIcon` (recording R15) was dropped: Windows chooses where the badge goes and it
  cannot be cut out of the icon; its animation and its screen reader description go with it. Linux:
  the tray only, as the recording (no badge on KDE).
- Bubble kind `live` with `LiveDisplay` (`time`, `viewers`, `time+viewers`, `live`), default
  bottom right after the others, pinned (FR-038).
- Icons (Tabler, MIT): `broadcast` (dock, panel; the tray menu's items have no icons), `world` (Access), `link` (Copy
  link), `copy` (Access's Copy), `eye` (present).

## R18. Measuring SC-001 and the live's stats

**Decision**: the `[live]` stats line every 5 s (contracts/stats.md): frames pushed, repeated,
dropped by the tap, encoder queue, chunks, bytes per second out, viewers, slow-viewer skips.
SC-001's runs compare the preview's `[loop]` lines with and without a live, as the recording's
(recording R19), with two viewers (one local, one over the internet through the phone on mobile
data). SC-004's delay is measured as the spike did, with the PC clock page captured as the live's
source (a window) and the viewer page's debug overlay (`?debug`, shows the PC's time synced
through `/api/time`, available only with `CAPTURAX_LIVE_DEBUG=1`).

## R19. Windows firewall

**Decision**: nothing in this spec. The first listen makes Windows ask the user (the spec's edge
case); the setup action is spec #13. The README's troubleshooting gains a line on it. P3: the
prompt names the executable's file description (the file name when there is none) and, on Allow,
creates inbound TCP and UDP rules; until then only loopback connects. On Linux a firewall such as
ufw (enabled with incoming denied on CachyOS) blocks the port the same way: the README's line
covers both.

## R20. Dependencies

**Decision**: new crates, all MIT or Apache-2.0 (GPL-3.0 compatible), actively maintained:

| Crate | Where | Purpose | Notes |
|---|---|---|---|
| `httparse` 1 | `crates/live` | HTTP request head parsing (R6) | from the hyper project, no dependencies |
| `socket2` 0.6 | `crates/live` | the dual-stack listening socket (R6) | rust-lang project; already common in the ecosystem |
| `getrandom` 0.3 | `crates/live` | viewer keys (R9) | already in the lock file |

New `windows-sys` feature: `Win32_NetworkManagement_IpHelper`, `Win32_Networking_WinSock`
(addresses and routes, R13). One new GStreamer plugin: `isobmff` (`isofmp4mux`, gst-plugins-rs,
MPL-2.0, compatible; Arch `gst-plugin-isobmff`, in the Windows installer) for the live's muxer
(R2, P1a), to be shipped by the bundling spec; `videoscale`, `audiomixer`, `libav` are already
used. The viewer page's build uses `typescript` (Apache-2.0) as a development
dependency only (`viewer/package.json`), never shipped.

## R21. Full-rate Windows screen and window capture

**Context**: T048's finding 3 (handoff.md): a 144 fps screen live carried 48 new pictures a
second. `d3d12screencapturesrc capture-api=wgc` leaves Windows Graphics Capture at its default
pacing (at most about 60 a second, every third refresh of a 144 Hz screen) and has no property
for `GraphicsCaptureSession.MinUpdateInterval` (GStreamer 1.28.8); `capture-api=dxgi` gave 142.6.
Decided with the maintainer: our own WGC capture (spec Clarifications 2026-12-14, FR-043).

**Decision**:

- **Capture** (`crates/platform/src/windows/gpu_capture.rs`, public `platform::capture::GpuCapture`):
  a Direct3D 11 device of the default adapter (BGRA support, `ID3D11Multithread` protected), a
  free-threaded `Direct3D11CaptureFramePool` (B8G8R8A8, 2 buffers) and its session with the
  cursor, without the border, and `MinUpdateInterval` = half the output's frame period, at least
  1 ms (OBS PR #12759 and Apollo PR #785 do the same; Win32CaptureSample #82: below 1 ms falls
  back to the default pacing). `FrameArrived` copies the picture (`CopySubresourceRegion`) into a
  texture of our own (reused when GStreamer frees it), cropped to the client area for a window
  without **Title bar** (`GetClientRect` + `ClientToScreen` against `DWMWA_EXTENDED_FRAME_BOUNDS`,
  what GStreamer's `window-capture-mode=client` does); a new content size recreates the pool.
  Each picture is stamped with `SystemRelativeTime` (when Windows composed it). The item's
  `Closed` (a closed window, a screen that left) ends the stream.
- **Into GStreamer on the GPU**: the texture is created shareable by NT handle
  (`D3D11_RESOURCE_MISC_SHARED | SHARED_NTHANDLE`) and wrapped without a copy as `D3D11Memory`
  through GStreamer's Direct3D 11 library (`gst_d3d11_device_new_wrapped`,
  `gst_d3d11_allocator_alloc_wrapped`, linked from `crates/platform`: a Windows-only API, so
  constitution IV and the platform boundary test put it there; `crates/platform` gains `gst`).
  `crates/capture` pushes the buffers into an `appsrc` (`ScreenSource::Fed`,
  `ScreenSession::open_fed`, `Feed`) followed by `d3d12upload`, whose "11-to-12" copy stays on the
  GPU (checked: `GST_DEBUG=d3d12memorycopy:7` logs it for `D3D11Memory` from the same adapter),
  then the existing `d3d12convert` and tee. Two buffers at most wait in the `appsrc` (leaky
  downstream).
- **Rate**: the fed path has no `framerate` capsfilter; the pictures keep their own times and
  the feeders downstream (`record::Feeder`, for the recording and the live) drop them by output
  slot and repeat the last one when the screen is still, as for the portal's stream. A frame whose
  slot already went out (two frames across a slot's edge, or a frame a little late after a
  repeat) takes the next slot, at most one after its own, instead of being dropped: the screen's
  refresh is not exactly the output's rate, its frames drift across the slots' edges, and the
  live lost up to 20 new pictures a second in T085's checks. The feeders
  stamp every frame with its output slot's time, the nearest point of the output's grid, computed
  exactly (`slot × 10⁹ / fps`, so the live's 100 ms chunks fall on slots) (a 144 Hz picture's own
  time is off the output's grid: a frame late in its slot and the next slot's repeat got the same time in the
  MP4, and the plain copy failed with "Buffer has no PTS"; found in T085's window recording).
  **Superseded by the feeder on grid deadlines below (T086).**
- **The feeder on grid deadlines** (T086, after T051 and the comparison with OBS and Sunshine in
  [reference-comparison.md](reference-comparison.md) §1): the push rules above raced a timer for
  the same slots. T051 found slots left empty (a 144 fps screen recording at 129 frames a second)
  and the comparison found the "next slot" rule stamping the video one output frame late whenever
  the source is faster than the output (+22 ms at 144→60, +40 ms at 60→30: over SC-003). OBS and
  Sunshine both give one frame per output slot by construction, from the output's own deadlines.
  The feeder now does the same, without OBS's wait for a source at the output's rate:
  - Each output slot k has a **window** of one interval centred on `time_of(k) + phase` and a
    **deadline** at the window's end plus the source's arrival delay (the largest
    `arrival − pts` seen lately, decaying, plus 1 ms; at most 100 ms).
  - A frame goes to the slot whose window holds its pts. The first frame of a window goes out
    **at once** (no added delay for a source at the output's rate), after the last frame is sent
    again in every earlier slot still empty. A later frame in a window already sent is dropped
    (a source faster than the output: the earliest frame of each window wins, so the stamp is
    never more than one window from the capture).
  - At a slot's deadline with nothing sent, the last frame goes out again (a repeat). A frame
    that arrives after its slot was repeated is **held** for the next slot: that slot's own frame
    replaces it, else it goes out at that slot's deadline. No shift lasts.
  - **Phase**: when frames come one interval apart (within a quarter), the windows centre on
    them (a circular mean of `pts − time_of(nearest)`), so a source at the output's rate never
    sits on a window's edge where jitter would swap a frame and a repeat; when its rate differs a
    little (59.94 into 60, a 143.98 Hz screen into 144) the phase wraps once per beat and exactly
    one repeat or one drop happens then. Otherwise the phase stays where it was.
  - A timer sleeps to the next deadline (no fixed polling) and sends every slot whose deadline
    passed, so a late wake fills the slots it missed (OBS's `count`). Each frame's duration is
    `time_of(k + 1) − time_of(k)`.
  - Before the first frame nothing goes out; the first frame also fills every slot from zero
    (R4 of the recording).
- **Fallback**: without `MinUpdateInterval` (before Windows 11 24H2,
  `ApiInformation::IsPropertyPresent`), a screen opens `d3d12screencapturesrc capture-api=dxgi`
  (desktop duplication, the full rate) and a window keeps `capture-api=wgc` (about 60 a second).
- **HDR**: the pool asks for B8G8R8A8, so Windows converts an HDR screen to SDR itself;
  `tonemap=reinhard` stays only on the fallback. Not checked: no HDR screen here.

**Alternatives rejected**: DXGI for every screen (windows would stay at 48 on 144 Hz); a patched
GStreamer element (a fork to keep on both installers); copying the pictures through system
memory (a 1080p144 copy each way costs the latency the live avoids).

**Probes**: `cargo run -p capturax-platform --example full_rate` (the capture alone: pictures a
second); `cargo run -p capturax-capture --example new_pictures -- <file>` (new pictures a second
in a recording or a headless viewer's file; T048's file reads 47.8).

## R22. The live's sound drifting from its picture (T094)

**Context**: T076 on CachyOS (measurements/acceptance.md "The long run on CachyOS"): in the stream as
sent, beep minus flash went +25.9 → −21.4 ms and −31.2 → −77.0 ms in two 30-minute lives of the ezcap
(about −1.6 ms a minute; Windows −0.8), and the recording of the same capture seemed to drift the other
way.

**Where each output takes its clocks** (the live and the recording are the same `record::pipeline`):

- Picture: each frame's `captured` is its age on the capture pipeline's clock taken off `Instant::now`
  (`capture::frame::captured_at`); the feeder (`record/src/feeder.rs`) stamps it on the output's slot
  grid, whose phase follows the source, so a stamp is off its capture by at most 5/8 of a frame (a
  sawtooth of ±10.4 ms at 60 fps, one repeat or drop at each wrap).
- Sound: each packet's `captured` (Linux: `pw_time.now − delay`, `platform/src/linux/pipewire.rs`;
  Windows: the QPC position of `GetBuffer`); the follower (`audio/src/follower.rs`, recording R2)
  fits the device's rate to those times and stamps its 48 kHz output by sample count from the first
  packet; `app/src/sound/tap.rs` keeps the track continuous from the zero. Neither the live's
  chunker nor its server rewrites a time.

**Findings** (2026-12-21, CachyOS, the ezcap inside it fed by its own HDMI, mpv playing the sync video):

1. The saved streams start on a key frame of the live's grid, so a flash's or a beep's phase within
   the second is kept from the first window to the last. In both lives the flash moved −8 ms in
   29 min (inside the feeder's sawtooth) and the **beep −55 and −54 ms**: the picture's delay stays
   the same, the sound's delay shrinks. (Nothing comes before the game makes it: both are late, and a
   negative beep minus flash means only that the sound got through the card faster than the picture.
   The absolute figures mix fixed delays, the source's and the card's; only the change is reliable.) The recording's +14 ms in 10 min fits within the sawtooth (its files
   were cut, so their phases are lost): it is not a drift the other way.
2. The two lives were one drift: the first ended at −21.4 ms and the second began 4 min later at
   −31.2 ms, which −2 ms a minute gives. Where a live starts is where the card is at that moment.
3. A probe on the platform's own audio session (`target/t094/t094_probe.rs`, not in git; the app
   closed): per beep, its time by arrival (the callback's `Instant::now`), by `captured`, and after
   the follower. 5 min: **arrival −2.07 ms a minute** (−34 ppm, residual 0.01 ms), `captured`
   identical (4.0 ms before arrival throughout), the follower −2.35 (still settling: its ratio rose
   to +45 ppm). The card delivers 48 002.1 frames a second by the PC's clock (+44 ppm). Our times
   follow the samples exactly; the samples themselves come less and less late.
4. PipeWire does not resample the card: its ALSA input drives the graph (`pw-top`: the ezcap is the
   driver, the output follows). The +44 ppm is the card's own audio clock (its sound is a USB audio
   device on a USB controller on the card itself), faster than the HDMI sound it carries: the sound
   the card holds before sending it shrinks by about 2 ms a minute.
5. **Without CapturaX**: `gst-launch-1.0` with `v4l2src` and `pipewiresrc provide-clock=false` into
   Matroska for 5 min (`target/t094/g1.mkv`): flash −0.04 ms a minute, **beep −2.37 ms a minute**;
   beep minus flash +61.8 → +53.9 ms. The same drift.
6. **Whether the card corrects itself**: never seen while watching (T076's 63 min, today's 5 + 5 min:
   no step; the probe's residual 0.01 ms). Closing the app and stopping mpv for 2 min between T076's
   lives did not reset it (the drift went on, finding 2). But GStreamer's open some 40 min after the
   last live read +61.8 ms where the drift predicted far below −77 (the paths differ by fixed delays,
   not by 140 ms or more): the hold was restored at some point in that idle time, cause and moment
   unknown. It must happen at the latest when the hold runs out, since the sound cannot come before
   the game makes it.

**How others handle it**: OBS stamps a capture's audio by its arrival too (smoothing only jitter
under a threshold, `TS_SMOOTHING_THRESHOLD` in libobs), so it shows the same; its forum has many
threads of capture cards whose sound slowly leaves the picture, with no fix inside OBS: users take
the sound from elsewhere or make another interface the clock master
([OBS forum: capture card audio drift](https://obsproject.com/forum/threads/capture-card-audio-drift.170654/),
[gradually falls out of sync](https://obsproject.com/forum/threads/capture-card-audio-gradually-falls-out-of-sync.165692),
[AVerMedia GC573](https://obsproject.com/forum/threads/capture-card-audio-slowly-desyncs-over-time-avermedia-gc573.110513/),
[libobs commit 7b8793f](https://git.minetest.io/jp9000/obs-studio/src/commit/7b8793f6c3dec005cd537454f8521ec3ce3d1d60)).
GStreamer's `audiobasesrc` `slave-method` (skew, re-timestamp) also follows the device against the
pipeline clock; none can tell that the device's delay is shrinking
([gstreamer#2681](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/issues/2681)).

**Decision**: nothing changes in CapturaX. The fault is the card's (proved without the app, finding
5), and the maintainer's rule is not to compensate a fault outside CapturaX (2026-12-03 for SC-003,
2026-12-09). The only way to undo it would be to stamp the paired input by the video's clock instead
of its arrival, which assumes the card's sound is locked to its picture and breaks on its slips
(unknown here, finding 6). SC-003 is
judged on what CapturaX adds: our times follow the card's samples within 0.01 ms (finding 3).

## Probes (first tasks)

| Probe | Checks | Blocks |
|---|---|---|
| P1 | The muxer's chunks (P1a: `mp4mux` failed, `isofmp4mux` chosen): shape, `tfdt`, key flags, muxed A+V in Chrome, Firefox, iPhone (MMS and HLS fallback), delay vs the spike (R2) | the pipeline output, the chunker |
| P2 | Encoder low-delay settings on NVENC, AMF (iGPU), x264, NVENC on Linux: start time, chunk latency (R3) | `configure_live` |
| P3 | Dual-stack socket on Windows and CachyOS: IPv4 and IPv6 clients reach `[::]:8787`; the Windows firewall prompt (R6, R19) | the server's bind |
| P4 | UPnP against a fake IGD on 127.0.0.1 (automated; no real UPnP router is available, maintainer 2026-12-10) (R14) | the router openings |
| P5 | `/proc/net/if_inet6` and `GetAdaptersAddresses` on both PCs: the stable global IPv6 picked (R13) | Access's IPv6 |
| P6 | Screen session shared by the recording and the live at different sizes (`d3d12convert` in the live's pipeline) (R12) | the screen hub |
