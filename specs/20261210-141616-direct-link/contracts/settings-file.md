# Contract: Settings File (additions)

Adds to the [recording's settings file](../../20261126-171330-recording/contracts/settings-file.md);
its rules (lenient read, unknown keys kept, atomic save) apply unchanged. No version bump: new
tables and keys.

```toml
[live]
category = "source"                # source | audio | quality | access (FR-003)
source = "device"                  # device | screen, as [recording]
device = ""                        # "" = the preview's device
screen = ""
portal_token = ""
title_bar = false
resolution = "native"              # every source: native | 1440 | 1080 | 720 | 480 (FR-010)
fps = "native"                     # every source: native | 120 | 60 | 30
bitrate = "auto"                   # auto | Mbps, 1–50
system = true
system_volume = 100
exclude = []
paired_added = false               # the paired input was listed once (US1 #1); written by the app
link = "ipv4"                      # ipv4 | ipv6 | local (FR-012)
viewer_limit = 0                   # 0 = unlimited | 1 | 2 | 3 | 5 | 10
password = ""                      # "" = no password (FR-018)

[[live.sources]]                   # as [[recording.sources]]
kind = "input"
id = "{0.0.1.00000000}.{…}"
name = "HDMI (ezcap Live GAMER ULTRA)"
volume = 100

[[live.openings]]                  # written by the app during a live; cleaned at the next start (FR-016)
kind = "port"                      # port | pinhole
router = "http://192.168.0.1:5000/ctl/IPConn"
service = "urn:schemas-upnp-org:service:WANIPConnection:1"   # its type, named in every request
id = "8787"                        # the port, or the pinhole's UniqueID
client = "192.168.0.10"

[streaming]
port = 8787                        # 1024–65535 (FR-030)
upnp = true
public_address = ""                # "" | an IPv4 | a host name ("me.duckdns.org")

[hotkeys]
live = "Ctrl+Shift+F9"
live_screenshot = ""

[overlay]
live = "time+viewers"              # time | viewers | time+viewers | live

[overlay.bubbles]                  # the arrangement gains the kind "live"
```

Rules:

1. `[live]`'s Source and Audio keys read as `[recording]`'s (its rules 2–6). The known apps list
   stays `[[recording.apps]]` (one list for both panels).
2. Unknown `category`, `link` read as their defaults; `resolution` or `fps` not in its
   list reads as `native`; `bitrate` outside 1–50 or not a number reads as `auto`; `viewer_limit` not in the
   list reads as 0.
3. `password` is kept as written (any text, at most 256 bytes; longer is cut at a character
   boundary).
4. `openings`: entries with an unknown `kind` or an empty `router`, `service` or
   `id` are dropped.
5. `port` outside 1024–65535 or not a number reads as 8787. `public_address` that is neither an
   IPv4 address nor a host name (data-model.md) reads as `""` (logged).
6. A file without `[live]` (from spec #9) reads every default: the live's device is the
   preview's, System on.
