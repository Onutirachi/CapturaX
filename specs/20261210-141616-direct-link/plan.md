# Implementation Plan: Direct Link Live

**Branch**: `feat/20261210-141616-direct-link` | **Date**: 2026-12-10 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/20261210-141616-direct-link/spec.md`

## Summary

The live is the recording's pipeline with another end. `crates/record` gains a stream output:
the same `appsrc`s, feeder, encoder table and clock rules, but one mixed AAC track and
`isofmp4mux` cutting a fragmented MP4 into 100 ms chunks handed to the app instead of a
file (research R2, R3; probe P1). The app feeds it from the same taps as the recording: the
source hub gains a third consumer, and a new screen hub shares Windows screen and window
sessions between the recording and the live (R12).

A new crate, `crates/live`, is the server and everything network: a chunker that turns the
muxer's bytes into an init segment, key chunks and HLS segments (R4, R5); a small HTTP server on
std threads with `httparse`, one dual-stack socket, fixed routes, limits and security headers
(R6); viewer keys, the password check (the one `POST`, R9), the count and limit (R11) and the
state sent to pages over Server-Sent Events (R8); a UPnP IGD client for the IPv4 port and the
IPv6 pinhole (R14) and a STUN lookup (R15). The PC's own addresses come from the platform layer
(R13).

The viewer page is TypeScript in `viewer/`, compiled to committed JavaScript and embedded in the
app: one continuous fMP4 stream into MediaSource or ManagedMediaSource with a 0.3 s live edge,
HLS cut from the same chunks for old iPhones, and the app's look (R7). The Stream panel is the
Record panel's twin on the same shell and components, with a pure live state machine that keeps
pending changes for Apply (R16), plus the dock button and popover, the key, tray, taskbar and
the LIVE bubble (R17).

## Technical Context

**Language/Version**: Rust 1.99, edition 2024; TypeScript 5 for the viewer page (compiled to
ES2020 modules).

**Primary Dependencies**: as before (GStreamer 1.28.8 through `gstreamer` 0.25, wgpu 30, Slint
1.18.1, winit 0.30, `windows`/`windows-sys`, `pipewire` 0.10, `zbus` 5). New: `httparse`,
`socket2`, `getrandom` in `crates/live`; `windows-sys` features for IP Helper (research R20);
`typescript` as a development dependency of `viewer/` only.

**Storage**: `capturax.toml`: new `[live]` and `[streaming]` tables, two hotkeys, the live
bubble (contracts/settings-file.md). No files written by the live.

**Testing**: `cargo test` for pure logic (live state machine and pending changes, chunker, HLS
playlist, STUN codec, UPnP messages and description scanner, address picks, bitrate table,
modes list, key and limit rules, settings rules, screen hub); integration tests in
`crates/live/tests` (a real server on 127.0.0.1 and `::1` fed recorded chunks: routes, headers,
limits, password, no media before the key, Stop within 3 s, slow viewer, a fake IGD); pipeline
tests in `crates/record/tests` (test sources → x264 → stream output: chunk shape, one audio
track, A/V together); `node --test` for the page's pure modules; probes P1–P6 and the manual
checks in quickstart.md.

**Target Platform**: Windows 11; Linux (CachyOS, KDE Plasma 6.8 Wayland). Viewers: current
Chrome, Edge, Firefox (Windows, Linux), Safari on iPhone, Chrome on Android (SC-009).

**Project Type**: desktop app (Cargo workspace) with an embedded HTTP server and web page.

**Performance Goals**: SC-001 (preview median +0.5 ms, p95 +1 ms at most, no extra drops),
SC-002 (30 min, 3 viewers, ≥ 99% frames), SC-003 (±45 ms A/V), SC-004 (plays within 5 s; ≤ 1 s
delay, ≤ 5 s fallback), SC-005 (Apply ≤ 5 s, Stop ≤ 3 s), SC-007 (link right within 5 s; router
openings gone within 2 s).

**Constraints**: nothing added to the preview's present path; taps are leaky; a slow viewer
never blocks the encoder or other viewers; no OS call outside `crates/platform`; no network
traffic but the live's own, UPnP to the local router and the STUN lookup (constitution V); every
text in both catalogs (app and page); down to 640 × 360.

**Scale/Scope**: a few viewers (the upload is the limit, spec Assumptions); one panel with four
categories, a settings category, a dock button and popover, 2 hotkeys, tray, taskbar, bubble;
one new crate, one web page, a screen hub.

No NEEDS CLARIFICATION remains. Items marked **to probe** in research.md are checked by the first
tasks before the code that depends on them.

## Constitution Check

*Constitution 1.3.0. Checked before research and again after design: passes, with the
justifications in Complexity Tracking.*

| Principle | How the plan complies |
|---|---|
| I. Preview latency | The live taps the device after the decoder through the recording's leaky queue; scaling, encoding, muxing and serving run on their own threads; the present path is untouched. Budget and method: SC-001, measured on both systems with two viewers (quickstart, R18). |
| II. Simple by default | One source per live. Defaults go live with the preview's device, its paired audio, automatic bitrate, UPnP on, no password, no limit. Network states are a word and a short card with the next action (Settings, Choose source, Try again). |
| III. One native pipeline | Devices and Windows screens open once (R12); one encoding for every viewer (R1). Capture, encoding and muxing are GStreamer (`isofmp4mux`, R2). One clock for audio and video in one muxed stream. Hardware H.264 first, x264 fallback (R3). The chunker and HLS segmenter only regroup the muxer's boxes, justified below. |
| IV. Platform layer | Addresses and routes: `crates/platform/src/net.rs` (R13). UPnP and STUN are portable socket code in `crates/live`; the boundary test gains `crates/live`. Linux portal casts not shared: the degraded behavior is written in the spec's FR-008 (R12). |
| V. Private and safe | Traffic: the live's own, UPnP to the local router, the STUN lookup only when Access is shown or a live starts and nothing else gives the address (1.3.0). Server read-only toward the PC: fixed routes, embedded files, no route that changes the app, limits, CSP and other headers (R6); the one `POST` only mints a read key, justified (R9). No account for viewers. |
| VI. Portable | Settings and the router openings to clean up live in `capturax.toml`; the page is embedded in the binary. GStreamer elements used are already shipped, except `isofmp4mux` (Arch `gst-plugin-isobmff`, R2) for the bundling spec. |
| VII. Spec-driven, tested | Spec approved before this plan (2026-12-10). Pure logic unit tested; server integration tests; pipeline tests with test sources; manual checks listed. New dependencies justified (R20). |
| Technology constraints | Rust; GStreamer; viewer page in HTML and TypeScript without a framework, shared with spec #11's server; H.264 for the live; up to 8 audio sources, the live's one track is the mix; texts in locale files (`app/lang`, `viewer/lang`). Direct link: the PC serves the stream (constitution "Live streaming"). |
| Workflow | English; Conventional Commits without AI trailers; commits only after validation. |

## Design

### Media path

```text
device tap ─┐  (Consumer::Live, R12)          screen hub tap ─┐
            ▼                                                  ▼
feeder ─▶ appsrc ! [videoscale] ! [range] ! H.264 (live settings) ! h264parse ─┐
inputs ─▶ appsrc ! volume ─┬ audiomixer ! avenc_aac 128k ! aacparse ───────────┤
                           ┘    isofmp4mux fragment=1s chunk=100ms ! appsink
                                                                               │ bytes
crates/live: Chunker ─▶ init + key chunks ─┬─▶ /live.mp4 per viewer (bounded queue)
                                           └─▶ HLS segments ─▶ /hls/live.m3u8, /hls/<n>.m4s
```

- `crates/record/src/pipeline.rs`: `Plan.output` (`File` | `Stream`), `Plan.tracks`
  (`Separate` | `MixOnly`), `Plan.audio_kbps`, `Plan.scale` (contracts/live.md); the stream's
  `appsink` callback.
- `crates/record/src/encoders.rs`: `configure_live` (R3). `bitrate.rs`: `live_auto_kbps`,
  `mbps_per_viewer` (R10).
- `crates/record/tests/pipeline.rs`: the stream output's shape and A/V alignment.

### Server and network (`crates/live`, NEW)

- `chunks.rs`: R4. `hls.rs`: R5. `server.rs`: R6, the routes of contracts/http.md. `viewers.rs`:
  keys, password, throttling, count and limit (R9, R11). `events.rs`: SSE (R8). `assets.rs`: the
  embedded page (R7). `upnp.rs`: R14. `stun.rs`: R15. `links.rs`: the link states of FR-013
  to FR-015 from what the network parts found (pure).
- `tests/server.rs` (integration), `tests/upnp.rs` (fake IGD), `tests/data/` (recorded chunks
  and router descriptions).

### Platform

- `crates/platform/src/net.rs` (NEW): `local_ipv4`, `global_ipv6` (R13); Windows
  `windows/net.rs`, Linux `linux/net.rs`.
- `tray.rs`, `taskbar.rs`: the streaming and both variants (R17).

### App

- `app/src/live.rs` (NEW, pure): the live state machine, pending changes by category, start
  facts and refusals (R16, data-model.md "Live").
- `app/src/stream_panel.rs` (NEW): the Stream panel's models (Source, Audio, Quality, Access),
  reusing `record_panel.rs`'s device rows, screen and window cards, audio rows and Choose apps.
  Shared pieces are moved into a common module where both panels need them.
- `app/src/screens.rs` (NEW): the screen hub (R12); `app/src/app/screen_source.rs` moves its
  session, window poll and missing-screen poll into it.
- `app/src/app/streamer.rs` (NEW): the live's wiring, the twin of `recorder.rs`: the plan from
  the settings, the `Recorder` with a stream output, the `live::Server`, the router openings,
  the links refresh, notices (FR-033), sounds (FR-035, FR-025a), the live screenshot (FR-036).
- `app/src/sources.rs`: `Consumer::Live`. `app/src/inputs.rs`: the live's taps.
- `app/src/hotkeys.rs`: `live`, `live_screenshot`. `app/src/bubbles.rs`: the `live` kind.
  `app/src/stats.rs`: the `[live]` line. `app/src/screenshot.rs`: the live screenshot.
- `app/src/app.rs`: panel exclusion (one of settings, Record and Stream open, FR-003), the dock
  button and popover, View in preview (the recording's R17 path with the live's source), tray
  and taskbar state, quit (the router openings removed before exit).
- `crates/settings`: `[live]`, `[streaming]`, hotkeys, bubble, the openings list.

### UI (Slint)

- `components/stream-panel.slint` (NEW): on `panel-shell.slint`, the Record panel's Source and
  Audio parts (factored where they differ only by the Track column and the Mix row), Quality
  (the **Resolution and FPS** select for a device), Access (segmented link control, the link
  field with its tag and Copy, the problem card, the IPv6 line, Viewer limit, Password), the
  footer with LIVE, time, viewers, Apply, Copy link, View in preview and Stop, the orange
  pending dots on categories.
- `components/settings-panel.slint`: the **Streaming** category (Port with its lock, UPnP
  switch, Public address with its validation); Hotkeys → **Live**, **Live screenshot**.
- `components/live-button.slint`: the Live button and its popover, on `popover-button.slint` (the Record button's popover
  component, R17). `components/info-bubbles.slint`: the LIVE bubble.
- Icons (Tabler, MIT): `broadcast`, `world`, `link`, `copy` if the field's Copy needs its own.
- `app/lang/pt-BR/LC_MESSAGES/capturax.po`: every new app text. `viewer/lang/*.json`: the page's.

### Viewer page (`viewer/`, NEW)

- `index.html` (the control icons as inline SVG elements, so no route is added),
  `style.css`, `src/{main, player, edge, screens, controls, ambient, lang, debug}.ts`,
  `dist/` (compiled, committed), `lang/{en, pt-BR}.json`, `test/*.test.js`, `package.json`,
  `tsconfig.json`. CI: `npm ci && npx tsc && git diff --exit-code viewer/dist && node --test`.

## Project Structure

### Documentation (this feature)

```text
specs/20261210-141616-direct-link/
├── spec.md
├── plan.md              # this file
├── research.md          # R1–R20, probes P1–P6
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── http.md          # the server's routes, answers and limits (viewer page ↔ PC; spec #11 keeps it)
│   ├── live.md          # crates/live and the crates/record additions
│   ├── platform.md      # net.rs, tray and taskbar variants
│   ├── settings-file.md
│   └── stats.md
├── checklists/requirements.md
├── handoff.md
├── measurements/        # live-delay.md (spike); probes.md, latency.md, acceptance.md later
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/live/                     # NEW: capturax-live (server, chunks, HLS, viewers, UPnP, STUN, links)
├── src/{lib, chunks, hls, server, viewers, events, assets, upnp, stun, links}.rs
├── tests/{server, upnp}.rs, tests/data/
└── examples/{hold_port, probe}.rs   # the port holder (quickstart §5) and the server probe (SC-008)
crates/record/src/{pipeline, encoders, bitrate}.rs   # stream output, live encoder settings, live bitrate
crates/platform/src/{net.rs (NEW), windows/net.rs (NEW), linux/net.rs (NEW), tray.rs, taskbar.rs}
crates/settings/src/model.rs     # [live], [streaming], hotkeys, bubble, openings
app/src/{live, stream_panel, screens, panel_common}.rs, app/src/app/streamer.rs   # NEW
app/src/{app, sources, inputs, hotkeys, bubbles, stats, screenshot, ui}.rs, app/src/app/screen_source.rs
app/ui/components/stream-panel.slint                 # NEW
app/ui/{main.slint, texts.slint, components/{settings-panel, dock, info-bubbles, record-panel}.slint}
app/ui/assets/icons/             # broadcast, world, link
app/lang/pt-BR/LC_MESSAGES/capturax.po
app/tests/platform_boundary.rs   # covers crates/live
viewer/                          # NEW: the viewer page (TypeScript), embedded by crates/live
.github/workflows/ci.yml         # the viewer job
```

**Structure Decision**: one new crate, `crates/live`, for everything that faces the network: it
holds no GStreamer and no OS call, takes bytes in and gives states out, so it is tested as a
plain server; spec #11's server can reuse its chunker, HLS and viewer rules if it wants. Encoding
stays in `crates/record` (one pipeline builder for both outputs), addresses in
`crates/platform`, the panel, hubs and the state machine in the app. The page lives at the
repository's root in `viewer/` because the server (spec #11) serves it too.

## Decisions taken during planning

To confirm with the maintainer; written into the spec where they change it:

- **Linux portal casts are not shared** between the recording and the live (R12): written into
  FR-008.
- **The live scales in its own pipeline** for a lower device mode or a screen shared at another
  size; the device keeps the preview's mode (R10).
- **Password**: one `POST /api/key` route, justified in R9; the password is kept as written in
  `capturax.toml`.
- **Viewer page build**: TypeScript compiled by `tsc`, the output committed, CI checks it (R7).
- **Muxer**: `isofmp4mux` (R2): probe P1a found `mp4mux streamable` writes one fragment per
  track; `isofmp4mux` is packaged for Arch/CachyOS as `gst-plugin-isobmff` (maintainer,
  2026-12-10).

## Complexity Tracking

| Item | Why needed | Simpler alternative rejected because |
|---|---|---|
| Chunker and HLS segmenter regrouping the muxer's boxes (custom media code, constitution III) | FR-024a, FR-024b: one muxed stream for every path; a continuous stream that starts at a key chunk; segments for the fallback | `hlscmafsink` truncates segment files on Windows and lists them early (spike); no GStreamer element serves one stream to many HTTP clients from a key frame |
| Own UPnP IGD client | FR-013, FR-015, FR-016: IPv4 mapping and IPv6 pinhole with leases | `igd-next` has no pinhole and pulls an HTTP client and XML crate for four SOAP calls (R14) |
| Own STUN request | FR-013's lookup | 20 bytes of protocol; a crate adds more than it saves (R15) |
| `POST /api/key`, the one non-GET route (F33) | FR-018: the password must not travel in URLs | GET puts it in history and logs; Basic auth shows the browser's dialog and resends it (R9) |
| Screen hub | FR-008: a Windows screen or window used by the recording and the live is captured once | two sessions on one window double the capture cost and can disagree on its state |
