# Contract: Settings File (additions)

Adds to the [preview extras' settings file](../../20261123-213544-preview-extras/contracts/settings-file.md);
its rules (lenient read, unknown keys kept, atomic save) apply unchanged. No version bump: one new
table and new keys.

```toml
[recording]
folder = "default"                 # or an absolute path (FR-033)
category = "source"                # source | audio | quality (FR-002)
source = "device"                  # device | screen (FR-014)
device = ""                        # a device id; "" = the preview's device
screen = ""                        # Windows: a monitor device path
portal_token = ""                  # Linux: the ScreenCast restore token
title_bar = false                  # Windows: record a window with its title bar (FR-011a)
resolution = "native"              # native | 1440 | 1080 | 720
fps = "native"                     # native | 120 | 60 | 30
codec = "h264"                     # h264 | hevc | av1
bitrate = "auto"                   # auto | a number of Mbps, 1–150
system = true
system_volume = 100
exclude = ["discord"]              # app keys left out of System

[[recording.sources]]
kind = "device"                    # device | input | app
id = "{0.0.1.00000000}.{…}"        # input endpoint id, or the app key
name = "HDMI (ezcap Live GAMER ULTRA)"
volume = 100

[[recording.apps]]                 # apps seen playing, for "Closed" (FR-020)
key = "spotify"
name = "Spotify"

[devices."<id>"]
record_mode = "1920x1080@60"       # as `mode`; "" = the preview's default mode (FR-024)
record_range = "auto"              # auto | full | limited

[hotkeys]
record = "Ctrl+Shift+F10"
recording_screenshot = ""

[overlay]
recording = "time+size"            # time | size | time+size | rec: what the recording bubble shows

[overlay.bubbles]                  # the existing arrangement gains the kind "recording"
```

Rules:

1. `folder` reads as the screenshot folder does (a missing, empty, relative or non-text value is
   `"default"`).
2. An unknown `category`, `source`, `codec` reads as its default. `resolution`, `fps`: an
   unknown value reads as `native`. `bitrate`: a number outside 1–150 or not a number reads as
   `auto`.
3. Volumes outside 0–100 are clamped; a non-number reads as 100.
4. `sources`: entries with an unknown `kind` or an empty `id` are dropped (logged); duplicates
   (same kind and id) keep the first; more than 7 keep the first 7.
5. `exclude` and `apps`: keys are lowercased; empty keys and duplicates dropped. A missing
   `exclude` is `["discord"]`; an empty list is kept (the user switched Discord on).
6. `screen` and `portal_token` are kept as text, never checked at read.
7. Hotkeys: the screenshot spec's rules, except rule 3: two actions may now share a key (FR-036,
   data-model.md "Hotkey binding").
8. `overlay.bubbles`: a file without the kind `recording` places it last at the bottom right,
   pinned (FR-034). `overlay.recording`: an unknown or missing value reads as `time+size`.
