# Data Model: Reliability

**Spec**: [spec.md](spec.md) | **Research**: [research.md](research.md)

Nothing here is saved to disk: every record lives in memory, and settings do not change.

## Backoff (pure, shared by video and audio)

| Field | Meaning |
|---|---|
| `failed_at` | moment of the failure; every time below counts from it |
| `tries` | tries already made |
| `limit` | 60 s for the preview, none for a recording or a live |

Next try: 1 s after the failure, then 2 s after the last try, then every 5 s. A try takes place only
after the one before has ended. **Try again** makes the next try now and does not move the limit.

## Reconnection (`device_source`, one per video device)

| Field | Meaning |
|---|---|
| `device` | the hub's device id, with its mode |
| `backoff` | as above |
| `preview_until` | until when the preview waits for it, 60 s after the failure (none once it stopped waiting); the backoff itself has no limit here |

**Starts** when a session that had delivered a first frame ends with an error and the device is still
listed. **Lives** while the preview waits or a recording or live holds the device.

| Event | Result |
|---|---|
| Try succeeds (first frame) | record dropped; every consumer plays; the preview joins the session even if it had stopped waiting (failed, in use or blocked), told by `Note::DeviceBack` |
| Try fails | next step of the backoff |
| Try finds the device in use, or blocked | the preview shows **In use** (or **Blocked**) and stops waiting; a recording or a live goes on |
| Try gets no signal | the preview shows **No signal**, with its own rule, and stops waiting; for a recording or a live the try goes on with the session `retry_signal` opens |
| 60 s pass | the preview shows the failed state and stops waiting; a recording or a live goes on |
| `Removed` | record dropped; Disconnected, with today's rule for its return |
| User picks another device or mode, or hides the preview | the preview stops waiting |
| The window goes to the tray | the preview stops waiting; the device opens again when the window is shown |
| No one waits or holds it | record dropped |
| Fails again after playing | new record, from 1 s |

## Preview state (one new)

`Reconnecting(device)`: title "Reconnecting", the device's name, **Try again**. Entered only from
`Playing`, and kept while a try opens the device. Leaves to `Playing`, `InUse`, `Failed`, `Disconnected`, or what the user chose.

**Blocked** on Linux (FR-023) also names a device that is not listed because this user may not open it: the
last used one, which is waited for, or the first refused one when none is listed (any device that comes then
opens).

## Audio state (two new)

| State | Shown | Entered | Leaves |
|---|---|---|---|
| `Reconnecting(name)` | tag and card "Reconnecting", **Try again** | a side that was playing is `Reset` | `Playing`; `InUse`; `Disconnected`; after 60 s, `Failed`, or for a chosen output the default output, as today |
| `Unavailable` (Linux) | tag "Unavailable", card "Audio unavailable / Waiting for PipeWire" | no PipeWire connection, over any other state | the normal states, once connected; the input that played opens when it is listed again |

Input and output each have their own backoff. With both waiting, the card names the input. A try that
finds a chosen output in use plays the default output, as today. `Removed` ends the tries at once.

A recording's or a live's own input stream (`InputHub`) has one backoff per endpoint, with no limit,
for every error of a device that stays listed. Each try is a new capture; the record is dropped when
one opens, when the preview's input runs on the endpoint, on `Removed`, or when no tap wants it.

## Audio error (one new)

`Reset`: a stream that was running lost its device while the endpoint stayed active, or stalled for 2 s.
Also the answer of a reopen after it, on the same endpoint, that finds the device still invalidated; never
that of a first open. An endpoint state the system cannot say (its service is down) counts as
still active: `Gone` would wait for a device event that may never come.

## Encoder failure

| Kind | When | Effect |
|---|---|---|
| Repeats | element missing, format refused, unsupported device, version or parameter | left out for the run |
| Passing | everything else | skipped by the **Try again** of its notice, once |

`skip_once` holds at most one encoder per output (recording, live): the last that failed. Start, Go live
and their keys clear it. With no other encoder, the same one is tried again. A live started by **Try
again** leaves the encoder out until it ends, so an Apply does not go back to it.

## Pacer tolerance

`tolerance`: 100 ms for a file, 0 for the live, fixed when the pacer is made. Slot deadline = slot end
+ learned delay + 1 ms + tolerance.

## Client record (the live's server)

| Field | Meaning |
|---|---|
| key | IPv4 address, or IPv6 /64 network |
| `open` | open connections (at most 64) |
| `bucket` | request rate (30 a second, 400 at once) |
| `last_seen` | for forgetting (10 min) and for eviction |

Wrong passwords are kept in a table with the same key and size limit (4,096). There, a
record is in use during its client's wait; with all in use a new client gets `503`, its password not
looked at. One more record, for the whole server, holds the times of the wrong passwords of the last minute.

## Suspended time

A duration that only grows, from the start of the app. A feature that keeps the last value it saw knows
a sleep happened, and for how long.
