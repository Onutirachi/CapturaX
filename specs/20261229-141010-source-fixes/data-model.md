# Data Model: Source Fixes

No new setting and no change to the settings file. What is new lives in memory. Reasons and sources: [research.md](research.md).

## Values

| Value | Is | State | For |
|---|---|---|---|
| Steps of a device's or a lost sound's tries | 1 s, 2 s, then every 5 s; the preview gives up at 60 s | existing (`core/backoff.rs`) | FR-001, FR-002 |
| Page's wait after a refusal | 1, 2, 4, 8, 8 s..., not under `Retry-After`, plus up to 50 % at random | hls.js; the random part assumed | FR-003, FR-004 |
| Settings read tries | every 100 ms for 2 s | assumed | FR-005 |
| Settings save tries | 5, 100 ms apart (Windows); then every 5 s | Chromium; 5 s assumed | FR-006 |
| Second start's wait | 20 s | Chromium | FR-007 |
| Pause after a failed accept | 1 s | assumed | FR-007 |
| Raw pictures waiting, recording | 1 s and 200 MB, whichever comes first | 200 MB assumed (= OBS's 16 pictures at 4K) | FR-016 |
| Raw pictures waiting, live | 0.25 s and 200 MB | assumed (15 pictures at 60 FPS, inside OBS's 6 to 16) | FR-016 |
| A left partial copy | not written for 60 s | the screenshots' rule | FR-017 |
| An input's time is wrong | over 200 ms old | ours: the silence limit of our tracks | FR-012 |
| Address lookup, each server | sent at 0 and 0.5 s, ends at 1.5 s | 0.5 s RFC 8489; the rest assumed | FR-021 |
| Clipboard at quit | at most 1 s; on Wayland alive 0.5 s after the last copy | assumed | FR-022 |

## State

- **Lost app sound** (`inputs`): by tap, its tries. Made at the capture's error, gone when it opens, when its track goes or at exit.
- **Unsaved change** (`settings::Store`): stays marked until a save works, with the time of the next try. `flush` ignores that time.
- **Load outcome**: no file / loaded / damaged (a copy was kept) / **unreadable** (new: nothing is written in this session).
- **Refusals** (viewer page): one count for the stream, one for the updates; back to 0 when accepted.
- **Old IPv6 opening** (`live/router.rs`): the same id as the new one: kept; gone or another's: forgotten; else closed later, with the
  existing list of openings left.
