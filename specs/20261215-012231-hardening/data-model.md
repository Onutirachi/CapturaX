# Data Model: Hardening

No stored data changes. The states below are in memory.

## Watchdog (per device session, `crates/capture/src/session.rs`)

| Field | Meaning |
|---|---|
| `first_frame` | frames flowed (existing) |
| `last_frame_ms` | milliseconds from the session's open to its last frame (new, atomic) |

- Before the first frame: no frame within 5 s → `NoSignal` (existing).
- After it: `last_frame_ms` older than 3 s → `NoSignal` (new). Checked every 250 ms by the open
  worker until the session closes or errs.

## Signal retry (preview and source hub)

- Preview: `NoSignal(id)` with the device listed and the preview not closed → the device opens
  again at once; the state stays `NoSignal(id)` while that session opens; its first frame →
  `Playing`; its `NoSignal` → opens again. A device that leaves → `Disconnected` (existing).
- Source hub entry: `lost` (existing) plus `signal: bool` (lost to `NoSignal`). After every
  consumer saw the error, `retry_signal(device)` reopens an entry still lost to `NoSignal`.
  `acquire` on a lost entry reopens it.

## Screen hub entry (`app/src/screens.rs`)

| Field | Change |
|---|---|
| `duplication` | new: a monitor opened through desktop duplication after a full-rate start failed |
| `seen.missing` | now also for a window whose session failed while the window exists |

- Window error, window still exists → `Missing`, closed, reopened every second (`SCREEN_POLL`);
  its first frame → `Back`.
- Window error, window gone → `Gone` (existing).
- Monitor error before its first frame, `duplication` off → reopened at once with it on.

## Display hold (`crates/platform/src/power.rs`)

`DisplayHold` — held while wanted, released on drop. Wanted = (a device playing in the preview
&& window shown && preview not hidden) || recording running || live running.

## Per-app retry (`loopback.rs`)

| Field | Meaning |
|---|---|
| `pid` | the process |
| `tries` | attempts made (≤ 5) |
| `next` | when the next attempt is due (3 s after the last) |

Removed when an attempt works, after the fifth failure, or when the process exits.
