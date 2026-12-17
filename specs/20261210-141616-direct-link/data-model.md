# Data Model: Direct Link Live

## Settings (`crates/settings`)

New tables `[live]` (the Stream panel's choices and the router openings to clean up) and
`[streaming]` (the settings panel's Streaming category); additions to `[hotkeys]` and
`[overlay]`. File form and read rules: [contracts/settings-file.md](contracts/settings-file.md).

### Live settings (`[live]`, FR-039)

Saved apart from `[recording]`; the Source and Audio fields have the recording's meaning and
rules (recording data-model.md "Settings").

| Field | Type | Default | Spec |
|---|---|---|---|
| `category` | `source`, `audio`, `quality`, `access` | `source` | FR-003 |
| `source`, `device`, `screen`, `portal_token`, `title_bar` | as `[recording]` | device, the preview's | FR-007 |
| `resolution` | `native`, 1440, 1080, 720, 480 | `native` | FR-010 (every source) |
| `fps` | `native`, 120, 60, 30 | `native` | FR-010 (every source) |
| `bitrate` | `auto` or Mbps (1–50) | `auto` | FR-010 |
| `system`, `system_volume`, `exclude`, `sources` | as `[recording]` | System on, 100, none, none | FR-009 |
| `paired_added` | bool: the preview device's paired input was put in `sources` once, or the user edited the list first (T032) | false | US1 #1 |
| `link` | `ipv4`, `ipv6`, `local` | `ipv4` | FR-012 |
| `viewer_limit` | 0 (unlimited), 1, 2, 3, 5, 10 | 0 | FR-012, FR-017 |
| `password` | text, empty for none | `""` | FR-012, FR-018 |
| `openings` | list of `Opening` | `[]` | FR-016 (written by the app, not the user) |

`native` is the preview's size and rate for the preview's device, the largest mode for another
device, the screen's or window's own for those; a choice above the source reads as `native` (the
live never scales up). A `mode` key from an earlier build is kept as an unknown key and ignored.
`Opening { kind: Port | Pinhole, router: String (control URL), service: String (the
type of the router's service there, named in every request), id: String (port number or pinhole
UniqueID), client: String (the PC's address it points to) }`.

### Streaming settings (`[streaming]`, FR-030)

| Field | Type | Default | Spec |
|---|---|---|---|
| `port` | 1024–65535 | 8787 | FR-030 |
| `upnp` | bool | true | FR-030 |
| `public_address` | an IPv4 address or a host name, empty for none | `""` | FR-030, FR-013 |

A host name: 1–253 characters, labels of letters, digits and `-` (not at a label's ends), at
least one dot. Anything else is refused in the field (shown red, the last valid value kept).

### Additions

| Field | Default | Spec |
|---|---|---|
| `hotkeys.live` | `Ctrl+Shift+F9` | FR-031 |
| `hotkeys.live_screenshot` | `""` | FR-031 |
| `overlay.live` | `time+viewers` (`time`, `viewers`, `time+viewers`, `live`) | FR-038 |
| `overlay.bubbles` | kind `live`: bottom right, after the others, pinned | FR-038 |

## Live (`app/src/live.rs`, pure)

```text
          Go live / key                first key chunk served
Idle ───────────────────▶ Starting ──────────────────────────▶ Live ◀──────┐
  ▲      refusal, failure, key  │                          │ Apply          │ first key chunk
  │◀────────────────────────────┘                          ▼               │
  │                                                     Applying ──────────┘
  │              Stop, key, source closed, encoder failed, sleep (from Live or Applying)
  └──────────── Ending ◀───────────────────────────────────┘   (server closed, openings removed)
```

| Field | Meaning |
|---|---|
| `state` | `Idle`, `Starting`, `Live`, `Applying`, `Ending` |
| `started` | when Live was first reached (the footer's and bubble's time; Apply does not reset it) |
| `viewers` | the server's count (FR-025) |
| `quiet_until` | set at Apply: no viewer sound until 10 s after the live resumes (FR-025a); after it, a change of `viewers` gives `PlaySound(ViewerIn)` or `PlaySound(ViewerOut)` once per viewer added or removed |
| `applied` | the Live settings in effect (a copy taken at Go live and at each Apply) |
| `pending` | per category (Source, Audio, Quality, Access): the saved settings differ from `applied` in that category's fields, volumes excluded (FR-006) |
| `links` | the three `Link`s (below) |
| `ended_reason` | why a live ended by itself (FR-033): `WindowClosed`, `SourceError`, `EncoderFailed`, `Sleep`, `SharingStopped` |
| `ended_unseen` | the end's notice that went out without the window's focus (FR-033): shown in the app at the next focus, then cleared; a new Go live clears it |

Refusals at Go live (FR-033), each with its notice button: `PortInUse` / `PortRefused`
(**Settings**, Streaming → Port), `NoSource` (**Choose source**), `EncoderFailed` (**Try
again**), `Other` (none). Volumes go to the running pipeline at once and into `applied`, so they
never mark a category pending.

Access's fields pending (FR-006): only the password; the viewer limit and the chosen link apply
at once (they change no stream). Quality is pending when the plan's size, rate or bitrate
differ, both seen from the running source: a new source alone lights only Source. Source compares
what is streamed (a live that follows the preview's device is pending when the preview changes device;
the title bar only for a window; a portal pick by its token); the preview's device unplugged is
not a change. Audio leaves out the order of the sources (the live has one mix) and, with System
off, its exclusions.

While an Apply runs no category is pending, so the dots and **Apply** leave at the click; a choice
changed meanwhile that the new pipeline did not take shows once the live is back.

Apply's steps: the server restarts and the old pipeline is dropped, the sources are swapped
(`SwapSources`, answered by `SourcesReady`), the new pipeline is built, `Serving` resumes the live.
Apply with nothing pending does nothing; with its chosen source not available (a window that
closed) it is refused with `NoSource` (**Choose source**) and the live goes on as it was. A new
pipeline that serves no key chunk within 5 s ends the live with `EncoderFailed`.

The swap (T064): a source that did not change stays open. One whose Resolution or FPS changed opens
again in the mode or size that gives them, when the live alone holds it; shared with the preview or
the recording, it keeps its size and the live's pipeline scales it down. A screen or window that
does not change gives no new frame, so the new pipeline begins with the last one. A device or screen
that is unplugged counts as not available. A source that does not open within 5 s ends the live with
`SourceError`; the portal's picker, shown for a stale token, waits for the user, and closing it ends
the live with `SharingStopped`. **View in preview** follows to the new source. `applied` is what
really runs: the password given to the server and the pick of the cast held.

## Link (`crates/live::links`, pure)

`Link { path: Ipv4 | Ipv6 | Local, address: Option<String>, port: u16, tag: Option<Tag>, card:
Option<Card>, copy: bool }`. `Tag`: `Upnp` (green), `Cgnat` (red), `PortClosed` (red),
`NoUpnp { known: bool }` (amber when the address is known, red when not). `Card`: `Cgnat`,
`PortClosed`, `NoUpnp`. A card's button (FR-013): `PortClosed` → **Settings** (Streaming, Port
row lit), `NoUpnp` → **Settings** (Streaming, Public address row lit), `Cgnat` → none. The URL:
`http://<address>:<port>`, IPv6 in brackets.

IPv4's state from what was found (FR-013's table, first match wins):

| Input | Address | Tag | Card | Copy |
|---|---|---|---|---|
| `public_address` set | it | none | none | on |
| port held by another program (bind failed) | the best known | `PortClosed` | `PortClosed` | off |
| UPnP answered, external address private or `100.64.0.0/10` | it | `Cgnat` | `Cgnat` | off |
| UPnP answered, mapping refused or taken by another host | external | `PortClosed` | `PortClosed` | off |
| UPnP answered, mapping made (live) or possible (idle) | external | `Upnp` | none | on |
| UPnP off in the settings, address from STUN | STUN's | none | none | on |
| UPnP on, no answer, STUN answered | STUN's | `NoUpnp{known}` | none | on |
| no answer and no STUN | "IPv4 unknown" | `NoUpnp{!known}` | `NoUpnp` | off |

IPv6: present only with a global address (R13); `Upnp` tag when the pinhole is open for the
address shown (not for one the PC had before), else none;
its line "May not work: viewers need IPv6." always. Local: the default route's IPv4, no tag.
When IPv6 disappears while chosen, `link` becomes `ipv4` (FR-015).

Read in T029: the router rows take its external address, else STUN's (a router that gives none, or
`0.0.0.0` while its internet side is down); an open or possible mapping with neither address is
"IPv4 unknown". With UPnP off a router found earlier is ignored. Local is always listed; with no
default route its address is unknown and Copy is off. `valid_public_address("")` is false: an empty
field means no Public address, which the settings take apart.

Read in T056: before a live only another PC's mapping is a conflict (a router that does not tell
shows `Upnp`, and Go live finds out); a mapping the router does not make for any other reason is
`Refused`. A renewal that gets no answer changes nothing (the lease outlives two more tries).

## Server side (`crates/live`)

| Entity | Fields | Rules |
|---|---|---|
| **Run** | init segment, codec strings, chunks since the last key chunk, HLS segments (last 8), the look (background, watermark, shadow) | replaced at each Apply; the server outlives it (R16) |
| **Chunk** | bytes, key (bool), decode time, duration | R4 |
| **Viewer key** | 128-bit random, created, last media time, counted | revoked by a password change and at the end (R9); keeps its place 10 s across an Apply (R11) |
| **Viewer connection** | address, key, kind (stream, HLS, events, other), queue of chunks | never listed or sent to the app; only the count leaves the server (FR-025, F32) |
| **Address record** | requests in the last second, open connections, password failures and the next allowed try | for the limits and the throttle (R6, R9); forgotten 10 minutes after its last request |
| **Live state** (sent to pages) | `live`, `minimized`, `restarting`, `password`, `ended` | R8 |

## Screen hub (`app/src/screens.rs`)

As the source hub (recording data-model.md "Source hub") for Windows screen sessions: key =
monitor device path or window handle; consumers `Recording`, `Live`; the session's size and rate
are the first consumer's; each consumer's tap; the window state (`Normal`, `Minimized`, `Gone`)
and a missing screen reach every consumer. Linux portal casts stay per consumer (R12).

- A joining consumer gets the session's size as its source (R12); a window joined with another
  **Title bar** choice keeps the session's (the first consumer's), logged, as a device's mode.
- Taps per consumer in two slots, **Feed** (its pipeline) and **View** (**View in preview**);
  a reopen (a screen back, a resize) taps the new session again and keeps the drops counted.
- Changes reaching the consumers: `Minimized`, `Restored`, `Gone` (window, polled every 250 ms,
  or its session's end), `Missing` (a screen's session lost: closed, the screen list read every
  1 s), `Reopened` (listed again, with its new `HMONITOR`), `Back` (its first frame).
- `resize` opens the session again at another size with its taps (the source that plays at
  another size than listed), only by the consumer that opened it and while it holds it alone
  (`alone`): another consumer planned its pipeline at the session's size, so a session two
  consumers hold is never resized (a window with its title bar then stays at its listed size,
  scaled with borders by the session; T046). A joiner never adopts the size or rate `Playing`
  reports. Session numbers come from the backend, shared with the source hub's.
