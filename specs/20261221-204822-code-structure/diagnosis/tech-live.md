# Technique review: direct-link live (crates/live, app live/router/access, viewer/src)

Read-only review, 2026-12-21. Read: research.md R1–R20, reference-comparison.md, then the code
listed below. Priorities: **must** (reliability or safety on other PCs/networks), **should**, **nice**.
Line numbers are from `main` at 8a2fa9d.

## 0. Does the code do what the research decided?

| Research decision | Code | Match |
|---|---|---|
| R6 httparse, 5 s head deadline, 8 KiB head, 64 headers, 256 B body, TE refused | `server.rs:23-30, 1073-1129, 1593-1621` | yes (deadline is per request, not per read: correct anti-slowloris) |
| R6 limits 128 total / 64 per address / 30 rps burst 400 / 4096 addresses | `server.rs:31-45, 785-835` | yes |
| R6 security headers, no `Server`, fixed route table, exact match, no decoding | `server.rs:79-90, 868-907`; `assets.rs:54` | yes, tested against traversal strings (`server.rs:1723-1755`) |
| R6 slow viewer: 2 s queue, skip to next key chunk, 10 s write timeout, send buffer 0.5 s (64 KiB–4 MiB) | `server.rs:64-73, 566-616, 1445-1452` | yes |
| R4 chunker, key flag from trun/tfhd/trex, key window ≤2 s | `chunks.rs:78-242, 370-412` | yes |
| R5 HLS: 1 s segments, 5 listed, 8 kept, EXT-X-MAP, version 7, discontinuities, ranges | `hls.rs`, `server.rs:958-992, 1534-1562` | yes; TARGETDURATION rounding is RFC 8216-correct |
| R8 SSE: state on connect + changes, 15 s comment, `ended` then close | `events.rs`, `server.rs:1379-1399` | yes |
| R9 key 128-bit getrandom, constant-time compare, 3 free failures then 1..30 s per address | `viewers.rs:17-27, 156-197, 331-348` | yes |
| R11 viewer = key with media; limit at admit; 10 s hold after Apply; events keep a counted key | `viewers.rs:98-116, 206-273` | yes |
| R14 SSDP IGD:1/:2, WANIP/WANPPP :1/:2, IPv6 FirewallControl, lease 3600 renewed 20 min, 725→lease 0, 718→Port closed, LAN-only targets, crash list | `upnp.rs:14-46, 123-321`; `router.rs:17-31, 199-347` | yes |
| R15 public IPv4: setting → router → STUN (Cloudflare, Google, 1 s each) | `links.rs:148-191`; `access.rs:221-261`; `stun.rs` | yes |
| R7 player: MMS → MSE (isTypeSupported) → native HLS; 0.3 s target, 1.08 rate, jump >1 s; stall 3 s refetch | `player.ts:36-311`; `edge.ts` | yes |
| reference-comparison §5 VBV for the live | `crates/record/src/encoders.rs:356-372` (1/8 s VBV, T087) | done |

No divergence found between the research and the code. The findings below are gaps the research
did not consider, or places where references are more robust.

---

## 1. HTTP server (security, principle V)

### 1.1 Parser: httparse, not hand-written — correct
- Ours: `parse_head` (`server.rs:1073-1129`) uses `httparse::Request` with 64 header slots; rejects
  `Transfer-Encoding`, conflicting `Content-Length`, non-digit lengths; HTTP/1.0 or `Connection:
  close` closes. Responses are framed by `Content-Length` or by close.
- Reference: hyper uses the same parser; hyper 1.x defaults are looser (header read timeout 30 s,
  ~400 KB read buffer, 100 headers; `hyper::server::conn::http1::Builder`). Ours is stricter.
- Verdict: **correct**. No request smuggling surface (no proxy, TE refused, CL duplicates checked).

### 1.2 Slowloris / slow read — correct, one starvation gap
- Ours: total 5 s deadline per head (`server.rs:1594`), 100 ms read slices, quiet keep-alive closes
  after 5 s (`1606`); write timeout 10 s (`51`); refused connections answered without waiting and
  lingered ≤1 s, max 64 (`1220-1246`).
- Reference: Go `ReadHeaderTimeout`, Apache `mod_reqtimeout` (header=20-40,MinRate=500), nginx
  `client_header_timeout`. Ours equals or beats them per connection.
- Gap: with only 128 slots, two IPv4 addresses (64 each) reconnecting every 5 s keep the server full
  and every real viewer gets `503`. Apache's mod_reqtimeout shortens time under load; nginx relies on
  much larger pools.
- Verdict: **risky (low)**. Recommendation (**should**): when the total is above ~75 %, give new
  connections a 1 s head deadline, and reserve a few slots for requests carrying a valid key (media,
  events) so viewers are not starved by key-less connections.

### 1.3 Per-address limits keyed by the full IPv6 address — **must**
- Ours: `Limits.addresses: HashMap<IpAddr, Address>` (`server.rs:780-835`), `to_canonical()` only;
  the password throttle is also per /128 (`viewers.rs:134, 156-174`).
- Problem A (lockout): a new address past `MAX_ADDRESSES = 4096` is refused `503` (`792-794`) and a
  record lives 10 min after its last activity (`42, 831-834`). One host with a /64 (every IPv6 home
  user) can open 4096 short connections from distinct addresses and lock every *new* viewer out
  for 10 minutes. Reachable whenever the IPv6 link/pinhole is offered.
- Problem B: 64 connections per address and 3 free password tries per address are per /128, so
  they do not bind an IPv6 client at all.
- Reference: Mastodon's Rack::Attack throttles by IPv6 /64 (`config/initializers/rack_attack.rb`,
  `throttleable_remote_ip`); Cloudflare and most rate limiters aggregate IPv6 at /64 (one
  subscriber gets at least a /64, RFC 6177).
- Recommendation (**must**): key `Limits` and `Failures` by the /64 for IPv6 (keep /32 for IPv4);
  when the table is full evict the least-recently-seen record with nothing open instead of refusing.

### 1.4 Password brute force — should
- Ours: constant-time compare (`viewers.rs:341-348`, timing depends only on the given length: good),
  3 free then 1,2,4..30 s per address, reset after 10 min.
- Gap: no global budget; with 1.3 fixed, distributed guessing is still unbounded. A short
  human-typed password is the only gate to the stream.
- Reference: fail2ban/sshd `MaxStartups`-style global back-off; Jellyfin locks the account after N
  failures (`LoginAttemptsBeforeLockout`).
- Recommendation (**should**): a global failure bucket (e.g. after 20 failures/min from all
  addresses, every try waits 2 s), and optionally a log line counting failures per minute.

### 1.5 One key can open unlimited `/live.mp4` streams — should
- Ours: `admit` increments `viewer.streams` (`viewers.rs:217-218`) and counts the key once; nothing
  caps streams per key. One holder of a key (or the link, without password) can open up to 64
  streams per address, each the full bitrate, while the app shows 1 viewer and the viewer limit
  never triggers.
- Reference: MediaMTX counts readers per connection (`readers` in its API); Jellyfin per session.
- Recommendation (**should**): cap at 2 streams per key (the tab handover needs the overlap,
  `tabs.ts`); a third closes the oldest.

### 1.6 Headers — correct; nice additions
- Ours: CSP `default-src 'none'…frame-ancestors 'none'`, nosniff, no-referrer, CORP same-origin,
  no-store (`server.rs:79-90`).
- Nice: `Cross-Origin-Opener-Policy: same-origin`, `Permissions-Policy: camera=(), microphone=(),
  geolocation=()`. No `Host` check: DNS rebinding could read the stream from a LAN browser, but the
  same is reachable by link anyway and a password still gates it (**nice**, not needed).

### 1.7 Read-only toward the host — correct
- Embedded assets only (`assets.rs:22-79`), routes compared exactly, the only non-GET is
  `POST /api/key` (mints a key, changes nothing in the app). `/api/time` only with
  `CAPTURAX_LIVE_DEBUG=1`. No request logging, so keys never reach logs. Correct.
- Nice: aggregate counters of refusals (429/503/401) in the `[live]` stats line for user reports.

### 1.8 Minor
- `hls()` calls `admit` before finding that the segment does not exist (`server.rs:1504-1512`): a
  404 takes a place for 4 s. **nice**.
- `accept` errors such as EMFILE log a warning every 10 ms (`1163`). **nice**: back off.

---

## 2. Delivery to slow and many viewers

### 2.1 Shared chunks, per-viewer bounded queue, skip to next key — correct
- Ours: `Queue::offer` (`server.rs:577-597`), 2 s or 64 chunks; `deliver` never blocks the
  encoder (`448-472`); per-socket `SO_SNDBUF` = 0.5 s (`606-616`).
- Reference: OBS RTMP drops non-key frames beyond a 700 ms/900 ms backlog and waits for a key
  (`plugins/obs-outputs/rtmp-stream.c`, `drop_frames`); MediaMTX gives each reader a ring buffer
  (`writeQueueSize`) and discards on overflow ("reader is too slow"); go2rtc the same. Ours matches.
- Verdict: **correct**. Upload is the real limit: N viewers × ~6 Mbps. Nothing in code is wrong;
  the viewer limit is the only guard (see 1.5).

### 2.2 Thread per connection — correct at this scale
- 128 connections max; blocking std threads. hyper/axum would add Tokio for no gain here. Correct.

---

## 3. Viewer page (MSE, Safari, Firefox, background)

### 3.1 Player choice — correct
- `player.ts:36-42, 81-84, 198-205`: MMS first, MSE with `isTypeSupported(X-Codecs)`, else native
  HLS, else "unsupported"; `disableRemotePlayback = true` for MMS (`218`). Matches WebKit's
  guidance (webkit.org/blog/14735, Safari 17.1 "ManagedMediaSource": MMS needs remote playback off
  or an AirPlay alternative). A level the device refuses (1440p/2160p high fps) falls to HLS: fine.

### 3.2 One `appendBuffer` per network read — should
- Ours: each `reader.read()` value is queued and appended alone (`player.ts:245-250, 288`). Fetch
  delivers 16–64 KB pieces: at 13–20 Mbps that is 50–150 appends/s, each waiting for `updateend`.
  On slower devices (iPhone, low-end Android) the queue can grow and latency drift.
- Reference: mpegts.js and hls.js append whole fragments; dash.js appends per segment.
- Recommendation (**should**): when the SourceBuffer is free, concatenate everything queued into one
  `Uint8Array` and append once.

### 3.3 QuotaExceededError → full refetch — should
- Ours: any `appendBuffer` exception refetches (`player.ts:251-254`); old data is removed only when
  >10 s behind (`edge.ts KEEP_BEHIND`).
- Reference: hls.js on `QuotaExceededError` flushes back buffer and retries the same append
  (`src/controller/buffer-controller.ts`). MMS on iOS may also evict at any time (`bufferedchange`).
- Recommendation (**should**): on `QuotaExceededError` remove up to `currentTime - 2` and retry the
  append; keep the refetch for `InvalidStateError` only. Also lower `KEEP_BEHIND` to ~3 s (a live has
  no use for 10 s behind; Android Chrome's quota is far smaller than desktop's).

### 3.4 Fixed 0.3 s target, no jitter adaptation — should
- Ours: `edge.ts` TARGET 0.3 s, jump above 1 s; never grows after stalls.
- Reference: WebRTC NetEq/jitter buffer grows its target with measured jitter; hls.js
  `liveSyncDuration`/`liveMaxLatencyDuration`; dash.js `liveCatchup` with a target that can be set
  per network; Twitch-style LL players raise the target after rebuffering.
- Risk: mobile and Wi-Fi viewers with 200–500 ms jitter will rebuffer repeatedly (spinner) instead of
  sitting 0.2 s further back.
- Recommendation (**should**): after each stall raise the target ×1.5 (cap ~1.5 s); after ~30 s
  without stall lower it slowly back to 0.3 s. Pure, testable in `edge.ts`.

### 3.5 Gaps after a slow-viewer skip — correct
- The server's skip leaves a timestamp gap; `steer` seeks to the edge when the playhead is outside
  the buffered ranges (`edge.ts`, `range === undefined`). Chrome jumps small gaps itself, Firefox
  does not: our explicit seek covers Firefox. Correct.

### 3.6 Background tab — correct, two nice items
- `background.ts`: hidden + silent + not PiP for 30 s → release media, keep events (FR-024c).
- Nice: Chrome disables the video track of hidden audible media and needs a key frame when shown
  again (≤1 s freeze with 1 s GOP): acceptable. EventSource has no `onerror`: a 403 after the server
  restarted closes it permanently (`main.ts:349-355`); the player's 403 path recovers only while
  media runs. **nice**: on `readyState === CLOSED`, run the same reconnect as `refused`.
- Nice: honor MMS `startstreaming`/`endstreaming` (WebKit docs): appending while not streaming is
  allowed, so this is power only.

### 3.7 HLS fallback — correct
- iOS < 17.1 only; ~4 s; LL-HLS rightly skipped (R5).

---

## 4. Reachability on other networks

### 4.1 CGNAT detection only from the router's WAN address — should
- Ours: `links.rs:170-172` tags CGNAT when the router's external address is private or 100.64/10.
- Gaps: (a) some ISPs (common in Brazil) put the CPE behind CGN with a public-range or squatted WAN
  address, so the router reports a "public" address that is not reachable; (b) without UPnP, the
  STUN address is offered as a copyable link (`links.rs:182-184`) with no hint that it may be CGN.
- Reference: libp2p AutoNAT and Syncthing compare the address the router reports with the address
  observed from outside; a mismatch means another NAT upstream.
- Recommendation (**should**): when the router gives an external address, also run STUN and tag
  CGNAT on mismatch. This needs the constitution's "STUN only when 1 and 2 gave nothing" relaxed
  (one more 20-byte request), a maintainer decision.
- Nice: a private WAN address is double NAT (a second router), not CGNAT; the card could say so
  (the user can fix double NAT with bridge mode; not CGNAT).

### 4.2 Several IGDs / the wrong IGD — should
- Ours: the first answering device with a connection service wins (`upnp.rs:142-153`); no
  `GetStatusInfo`.
- Reference: miniupnpc `UPNP_GetValidIGD` (`miniupnpc/src/miniupnpc.c`): prefers an IGD that is
  `Connected` (GetStatusInfo) with a non-reserved WAN address, then connected with reserved, then
  untested; libtorrent maps on every IGD found (`src/upnp.cpp`).
- Risk: mesh systems or a second router left with UPnP on answer first; the mapping goes to a box
  that is not the gateway.
- Recommendation (**should**): collect every answer within the 2 s, prefer the device whose
  LOCATION host is the default gateway (`platform::net` already reads the route), then
  GetStatusInfo Connected and a public WAN address.

### 4.3 One M-SEARCH, discovery and refused mappings never retried during a live — should
- Ours: one datagram per device type (`upnp.rs:127-129`); a discovery failure at Go live waits for
  the stop (`router.rs:83-90`); a refused or failed `AddPortMapping` is never asked again
  (`router.rs:216-220`, only made openings are renewed).
- Reference: libtorrent resends M-SEARCH on a growing timer (up to 12 times when nothing answered;
  `resend_request`) and retries mappings with `failcount` up to 5.
- Recommendation (**should**): send each M-SEARCH twice (~300 ms apart); during a live, retry
  discovery and refused mappings every 60 s (the existing read tick).

### 4.4 718 on renewal is taken as "another host" — should
- Ours: renewal re-sends `AddPortMapping` (`upnp.rs:213-216`); a `Conflict` drops the opening from
  the list and tags Port closed (`router.rs:288-306`).
- Some routers answer 718 to a re-add of an identical mapping. Then the live shows Port closed
  while the mapping works, and the end of the live never deletes it (lease ends it).
- Reference: libtorrent treats 718/501 at add as "try another external port" (random 40000–49999,
  up to 4 failures; `src/upnp.cpp on_upnp_map_response`).
- Recommendation (**should**): on 718, ask `GetSpecificPortMappingEntry`; if the internal client is
  this PC, it is ours (Made). **nice**: on a real conflict at Go live, map a different external port
  (as libtorrent) and put that port in the IPv4 link.

### 4.5 Address changes during a live — should
- Ours: `Pc { ipv4, ipv6 }` is read once at Go live (`streamer.rs:771-779`); Access re-reads
  addresses every 30 s (`access.rs:26, 143-144`) and updates the link, but the Keeper is not
  restarted. A DHCP renumbering or an ISP IPv6 prefix rotation (daily on many ISPs) leaves the
  mapping/pinhole pointing at the old address while the link shows the new one.
- Recommendation (**should**): when the local IPv4 or the global IPv6 changes during a live, stop
  the Keeper (closes the old openings) and start a new one.

### 4.6 IPv6 — partly correct
- Link without a pinhole has no tag (`links.rs:128-135`): most home routers drop inbound IPv6 by
  default, so this link fails silently for friends. **should**: an amber tag "Inbound IPv6 not
  confirmed" when no pinhole was made (the same as No UPnP for IPv4).
- IPv6-only mobile viewers (NAT64/464XLAT) still reach the IPv4 literal link: iOS synthesizes
  NAT64 for literals, Android uses CLAT. No change needed.
- Known gap kept (R14): miniupnpd checks the pinhole request comes from the pinhole's IPv6. **nice /
  to evaluate**: PCP (RFC 6887) MAP over IPv6 opens pinholes on miniupnpd builds with PCP enabled,
  and PCP/NAT-PMP (RFC 6886) cover Apple and some OpenWrt/pfSense routers without UPnP. One small
  UDP protocol to gateway:5351 (reference: libnatpmp, libplum). Decision for a later spec.

### 4.7 STUN — correct
- RFC 8489 Binding without attributes, transaction checked, XOR-MAPPED-ADDRESS then MAPPED-ADDRESS,
  checked against RFC 5769 vectors (`stun.rs`). One datagram per server, no retransmission (RFC 8489
  §6.2.1 retransmits at RTO 500 ms); the second server covers a loss. **nice**: one resend at 500 ms.

### 4.8 Plain HTTP on mobile networks — external, document
- Some carriers' transparent proxies "optimize" or throttle `video/mp4` over plain HTTP (e.g.
  T-Mobile US Binge On, Verizon video management). Not ours to compensate; HTTPS is out of scope.
  **nice**: one README line; the spec #11 relay may bring HTTPS.

---

## 5. Summary of recommendations

| # | What | Priority |
|---|---|---|
| 1.3 | IPv6 limits and password throttle by /64; evict LRU instead of refusing new addresses | must |
| 1.2 | Reserve slots for keyed requests; shorter head deadline under load | should |
| 1.4 | Global password-failure budget | should |
| 1.5 | Cap streams per key (2) | should |
| 3.2 | Coalesce queued pieces into one append | should |
| 3.3 | QuotaExceeded: trim and retry; keep ~3 s behind | should |
| 3.4 | Adaptive latency target after stalls | should |
| 4.1 | STUN vs router address to detect upstream NAT (constitution decision) | should |
| 4.2 | Choose the gateway IGD (default gateway, Connected, public WAN) | should |
| 4.3 | Resend M-SEARCH; retry discovery and refused mappings during a live | should |
| 4.4 | 718 on renewal: check if the mapping is ours | should |
| 4.5 | Restart the Keeper when the PC's addresses change | should |
| 4.6 | Amber tag for an IPv6 link without a pinhole | should |
| rest | COOP/Permissions-Policy, refusal counters, EventSource CLOSED, MMS events, STUN resend, alt external port, PCP/NAT-PMP, double-NAT wording, carrier README line | nice |

Sources: hyper `server::conn::http1::Builder` docs; httparse; Apache mod_reqtimeout; Go net/http
`ReadHeaderTimeout`; Mastodon `config/initializers/rack_attack.rb`; RFC 6177; OBS
`plugins/obs-outputs/rtmp-stream.c`; MediaMTX `writeQueueSize`; WebKit blog 14735 (Safari 17.1
ManagedMediaSource); hls.js `src/controller/buffer-controller.ts`; dash.js live catch-up settings;
miniupnpc `miniupnpc/src/miniupnpc.c` (`UPNP_GetValidIGD`, fetched 2026-12-21); libtorrent
`src/upnp.cpp` RC_2_0 (fetched 2026-12-21: 725 lease 0, 718/501 random external port, M-SEARCH
resend up to 12); RFC 8489, 5769, 6886, 6887, 8216.
