# Quickstart: Validating the Direct Link Live

How to prove the feature works, from automated checks to the maintainer's acceptance. Build and
run as in the [README](../../README.md).

## 1. Automated (agent, both systems)

```text
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd viewer && npm ci && npx tsc && git diff --exit-code dist && node --test
```

Covers: the live state machine and pending changes, the chunker and HLS playlist (recorded
chunks in `crates/live/tests/data/`), the STUN codec, UPnP bodies and description scanner, the
fake-IGD flow, address picks, link states (data-model.md "Link"), bitrate and modes lists,
settings rules, the screen hub; the server's integration tests (contracts/http.md: routes,
headers, limits, `405`/`404`/`400`, no media byte before a key, password throttle, viewer limit,
Stop closes within 1 s, a slow reader skips without slowing another); the stream output's
pipeline test (one audio track, chunk shape, a flash and a beep together).

## 2. Probes (agent, first tasks)

P1–P6 of [research.md](research.md), results in `measurements/probes.md`. P1's browser checks use
the maintainer's iPhone once (grouped with the first manual session).

## 3. Server probe (agent, SC-008)

During a live, `cargo run -p capturax-live --example probe -- <address>:<port>` sends: other methods, unknown and traversal paths (`/../capturax.toml`,
`/%2e%2e/`, `//etc/passwd`), a 1 MB head, a slow head, a malformed request line, 200 connections
from one address. Expected: only refusals, no file read, nothing changed in the app, the
preview's `[loop]` and the live's `[live]` lines unchanged.

## 4. Latency and load (agent scripted, maintainer present for the phone; SC-001 to SC-004)

Grouped into as few sessions as possible, 5-minute runs (SC-001) and the long runs unattended:

| Check | Setup | Pass |
|---|---|---|
| SC-001 | ezcap + PS5 1080p60, live of that device, automatic bitrate, one local viewer and the phone on mobile data; windowed and fullscreen; with and without the live | `[loop]` median +0.5 ms, p95 +1 ms at most; no extra drops; glass-to-glass within spec #3 |
| SC-002 | 30 min, 3 local viewers (browsers on the CachyOS PC and the Windows PC) | no pause > 1 s; ≥ 99% frames (`getVideoPlaybackQuality` in the debug overlay) |
| SC-003 | the PC's HDMI into the card playing tools/latency's sync video, live of it, a viewer page filmed | ±45 ms at the start and after 30 min |
| SC-004 | the PC clock page as a window source, `CAPTURAX_LIVE_DEBUG=1`, the viewer's `?debug` overlay; a phone on Wi-Fi and on 5G (an iPhone, or iOS under iDroid for function only), a PC on the local network; an old-iOS fallback forced with `?hls` | plays within 5 s; ≤ 1 s delay; ≤ 5 s on the fallback |
| SC-010 | recording and live of the ezcap together, 10 min | device opened once (log); both criteria met |

## 5. Network (SC-007)

- The maintainer's network (no UPnP, port 8787 forwarded by hand): Access shows the STUN address
  with the amber **No UPnP** tag within 5 s; the phone on mobile data watches through it.
- With the Public address set: the link uses it, no tag.
- Port held by another program (the server's test listener,
  `cargo run -p capturax-live --example hold_port`): **Port closed** and Go live refused with
  **Settings**.
- UPnP: no network with a router that answers UPnP is available (maintainer, 2026-12-10), so it
  is checked only against the fake router of the automated tests (a test IGD on 127.0.0.1, P4):
  the green tag, the mapping and pinhole made at Go live, renewed, and removed within 2 s of Stop
  and at quit, in 10 of 10 tries; a killed app's mapping removed at the next start; the refusals
  (`718`, `725`, `606`) giving their states. A real router stays untested until a user reports.
- IPv6: the choice present only with a global address; without UPnP, no tag.

## 6. Manual acceptance (maintainer, SC-011)

User stories 1 to 5 on Windows 11 and on CachyOS (KDE Plasma Wayland), on the spec's acceptance
scenarios, with the browsers of SC-009: Chrome, Edge and Firefox on Windows and Linux, Safari on
the iPhone, Chrome on an Android phone (sound after the speaker is clicked). Results in
`measurements/acceptance.md`.
