# Contract: The Live Server's HTTP Routes

What the viewer page and any client may ask the PC's server during a live (FR-021, F33,
constitution V). Spec #11's server serves the same page and keeps these routes and answers, so
the page does not know which one it talks to.

## General rules

- HTTP/1.1 over plain TCP on the configured port, IPv4 and IPv6 (research R6). No HTTPS.
- Only the routes below. Any other path: `404`. A known path with another method: `405`
  (`Allow` given). `HEAD` is answered as `GET` without a body for static routes only.
- A request head over 8 KiB, a body over 256 bytes, a head not complete in 5 s, or a malformed
  request: `400` (or `431`, `413`, `408`) and the connection closes.
- Limits: 128 connections in total, 64 per address, 30 requests a second per address after a burst
  of 400 (ten viewers behind one router opening the page at once, research R6). Over a limit: `503`
  (total) or `429` (per address), `Retry-After: 2`, then close.
- Query strings are ignored except `k` (the viewer key) where a route names it. Paths are
  compared exactly (no decoding, no `..` handling: nothing maps to a file).
- Every answer carries:

  ```text
  Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'
  X-Content-Type-Options: nosniff
  Referrer-Policy: no-referrer
  Cross-Origin-Resource-Policy: same-origin
  Cache-Control: no-store
  ```

  No `Server` header, no CORS headers (same origin only).
- Errors have an empty body except where a JSON body is listed.

## Static routes (embedded files)

| Path | Type |
|---|---|
| `/` | `text/html; charset=utf-8` (viewer/index.html) |
| `/style.css` | `text/css` |
| `/js/<name>.js` for each file of `viewer/dist/` (a fixed list made at build) | `text/javascript` |
| `/lang/en.json`, `/lang/pt-BR.json` | `application/json` |
| `/logo-light.svg`, `/logo-dark.svg`, `/x.svg` (watermark), `/favicon.svg` | `image/svg+xml` |
| `/inter.ttf` (the app's Inter, app/ui/assets/fonts) | `font/ttf` |

## API

### `GET /api/status`

```json
{ "state": "live", "password": true, "look": { "background": "theme", "watermark": true, "shadow": "always" } }
```

`state`: `live`, `minimized` or `restarting` (the server answers nothing at all once ended).
`password`: whether a key needs one. `look`: what the app used when the live (re)started
(FR-026): `background` `theme` | `black`, `watermark` bool, `shadow` `always` | `ambient` |
`off`. No viewer count, no names, nothing about the PC (FR-021, F32).

### `POST /api/key`, `POST /api/key?k=<key>`

Body: `text/plain; charset=utf-8`, the password (empty when the live has none), at most 256
bytes. The only non-GET route (research R9). `k`: the key this browser already has; with the password
right it is answered back when it is still one of the live's, else a new one is.

| Answer | When |
|---|---|
| `200 {"key":"<22 chars base64url>"}` | password right, or none set |
| `401` | wrong password; the page clears and shakes the field |
| `429` with `Retry-After` | the address is in its wait after repeated failures (R9) |

### `GET /api/events?k=<key>`

`text/event-stream`. On connect and on each change: `event: state` with `data: live` |
`minimized` | `restarting` | `password` | `ended`. A `:` comment every 15 s. After `ended` or
`password` the server closes the stream. A missing or revoked key: `403`. A key already counted as a
viewer stays one, with its place, while its event stream is open, even with no media asked (FR-024c).
Refused for a passing reason (`429`, `503`), the page asks for the same address again after growing waits,
to learn the status, and opens the stream once accepted (source fixes FR-004).

### `GET /live.mp4?k=<key>` — the continuous stream (FR-024b)

`200`, `Content-Type: video/mp4`, no `Content-Length` (`Connection: close`; the body ends when
the run ends). Body: the init segment, the chunks since the last key chunk, then each new chunk
(research R4). The codecs are given in a header, `X-Codecs: avc1.640028, mp4a.40.2`, for
`isTypeSupported`.

| Answer | When |
|---|---|
| `403` | no valid key |
| `403 {"full":true}` | the key is not counted and the live is at its viewer limit (FR-017) |
| `503` | restarting (between an Apply's runs); the page starts at `live`, or asks again after growing waits (source fixes FR-003) |

A viewer that falls 2 s behind skips to the next key chunk (R6); the connection stays.

### `GET /hls/live.m3u8?k=<key>`, `/hls/init.mp4?k=<key>`, `/hls/<n>.m4s?k=<key>` — the fallback (R5)

The playlist (`application/vnd.apple.mpegurl`) lists the last 5 segments, each URI carrying the
same `k`; segments are `video/iso.segment`, the init `video/mp4`; `Range` requests get `206`. A
segment no longer kept: `404`. Key and limit rules as `/live.mp4`.

### `GET /api/time` (debug only)

Only when the app runs with `CAPTURAX_LIVE_DEBUG=1` (research R18): `{"t": <ms since the Unix
epoch>}`. Otherwise the route does not exist (`404`).

## The end of a live

`ended` on every event stream, then within 1 s every connection and the listening socket close.
Later requests get no answer from the PC (connection refused, FR-020).
