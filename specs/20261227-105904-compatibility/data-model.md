# Data Model: Compatibility

**Spec**: [spec.md](spec.md) | **Research**: [research.md](research.md)

Only **Color standard** is saved. The rest lives in memory.

## Encoder (`record`)

| Field | Meaning |
|---|---|
| `codec`, `vendor` | as today |
| `element` | the factory's name, now any name from the registry |
| `card` | the graphics card: LUID on Windows, render node on Linux; none for software or when not told |
| `limit` | largest width and height (research R2) |
| `low_power` | ranks after the normal one of the same maker |

## Fitted size (pure)

`fit(size, limit, live)` gives the size to encode: `size` when it fits, else one factor for both sides, rounded
down to even. `live` adds the viewers' limit. The panel, the notice and the start all call it: the size shown is
the size made. It is applied after the Resolution choice, and again at Start with the source's size then.
The warning is `Some((size, codec))` exactly when the result differs from the chosen size.

## Device color choice (settings, `devices."<id>"`)

| Field | Values | Default |
|---|---|---|
| `color_range`, `record_range` | as today | Auto |
| `color_standard` | `auto`, `bt601`, `bt709` | `auto`; an unknown value reads as it |

An older version ignores the new field; a file without it is valid.

**Range detector**: `streak`, the samplings in a row with evidence (0 to 3). Full at 3. A sampling without
evidence sets it to 0. A reset (device, mode, or frames back after **No signal**) sets it to 0 and the range to the declared one.

## Overload (one per recording or live)

`window`: pushed and lost frames of the last 10 s; `told`: whether the notice came. Told once, when lost ÷ pushed
is over 5 % in a full window. The first 10 s give no notice. Its total goes to the log at the end.

## Channel layout (`audio`)

A set of speaker positions, in the stream's order, beside `Format`. From it a matrix input → output (R9). The same
layout on both sides passes unchanged. Mono goes to the front left and right.

## Audio availability

| State | When | Shown |
|---|---|---|
| per-app sound unavailable (Windows) | build under 19041, or activation not supported | System and apps disabled, with the detail |
| PipeWire without sound (Linux) | connected, first list complete, no input and no output | "Audio unavailable / PipeWire required"; leaves when one is listed |

The second is not Reliability's **Unavailable**, which has no connection at all and reads "Waiting for PipeWire".

## Router opening (`live/router.rs`)

| Field | Meaning |
|---|---|
| `router` | the one chosen; none while no one answers |
| `pc` | the addresses the openings lead to |
| `port`, `pinhole` | each: made, refused or conflict |
| `next_try` | 60 s after a failure; none while made |

States and rules: [contracts/router.md](contracts/router.md).

## Links

| Link | New case | Tag | Copy |
|---|---|---|---|
| IPv4 | router's address public and different from the looked-up one | **VPN/CGNAT**, amber, with its tooltip, no card | on |
| IPv6 | live, UPnP on, no opening, firewall not known to be off | **No UPnP**, amber, with its tooltip | on |

The new IPv4 row comes after Port closed and before UPnP. No lookup answer: no new row.

## Playback delay (viewer)

`target` (0.3 to 1.5 s), `stalledAt`, `quietSince`, `filling`, `least`, `most`. Rules: [contracts/viewer-delay.md](contracts/viewer-delay.md).
