# Data Model: Recording

## Settings (`crates/settings`)

New table `[recording]` (the Recordings folder included), and additions to `[devices."<id>"]`,
`[hotkeys]` and `[overlay.bubbles]`. File form and read rules: contracts/settings-file.md.

| Field | Type | Default | Spec |
|---|---|---|---|
| `recording.folder` | text | `"default"` (Videos + `CapturaX`) | FR-033 |
| `recording.category` | `source`, `audio`, `quality` | `source` | FR-002 |
| `recording.source` | `device`, `screen` | `device` | FR-014 |
| `recording.device` | device id or `""` | `""` (the preview's device) | FR-007, FR-014 |
| `recording.screen` | monitor device path (Windows) or `""` | `""` | FR-014 |
| `recording.portal_token` | text (Linux restore token) or `""` | `""` | FR-010 |
| `recording.title_bar` | bool (Windows) | false | FR-011a |
| `recording.resolution` | `native` or a height (1440, 1080, 720) | `native` | FR-023 |
| `recording.fps` | `native` or 120, 60, 30 | `native` | FR-023 |
| `recording.codec` | `h264`, `hevc`, `av1` | `h264` | FR-025 |
| `recording.bitrate` | `auto` or Mbps (1–150) | `auto` | FR-026 |
| `recording.system` | bool | true | FR-016 |
| `recording.system_volume` | u8, 0–100 | 100 | FR-022 |
| `recording.exclude` | list of app keys | `[]` | FR-019 |
| `recording.sources` | list of `AudioSource` | `[]` (only the user adds sources; none follows the video source) | FR-016–FR-018 |
| `recording.apps` | list of `KnownApp` (key, name) | `[]` | FR-020 |
| `devices."<id>".record_mode` | mode text, as `mode` | `""` (the preview's default mode) | FR-024 |
| `devices."<id>".record_range` | `auto`, `full`, `limited` | `auto` | FR-024 |
| `hotkeys.record` | key text | `Ctrl+Shift+F10` | FR-035 |
| `hotkeys.recording_screenshot` | key text | `""` | FR-035 |
| `overlay.bubbles` | adds kind `Recording` | bottom right, after the others, pinned | FR-034 |
| `overlay.recording` | `time`, `size`, `time+size`, `rec` (the REC tag alone) | `time+size` | FR-034 |

A window choice is never saved (FR-014): with `source = "screen"` on Windows and no listed
screen matching `recording.screen`, and after a window choice, the tab and choice fall back to
the device.

While a window is chosen the Audio list is the window's own (FR-018a, `record_panel::WindowAudio`,
held in `Recordings.window_audio`, never saved): `system`, `system_volume` and `sources` start as
System off and the window's app alone at 100 % (none when its key is unknown: the saved list
stays), every Audio change edits it, and the recorder's plan reads it
(`record_panel::audio_in_effect`). Choose apps' `exclude` and the known `apps` are still saved.
Another window starts again from its own app; a device, a screen or the portal's cast drops it.

Picking a row of the **Devices** tab (FR-007) saves `source = "device"` and, for the preview's
device, `device = ""` (the recording keeps following the preview's device), else the device's id.
The check marks the recorded device while recording, else `recording.device` (the preview's
device when empty); none when that device is not listed or another source kind is chosen. Each
row shows the mode the device will record in: the preview's device its stored mode (FR-024),
another device its `record_mode` (empty: its default mode).

`AudioSource { kind: Input | App, id: String, name: String, volume: u8 }`: `id` is the input
endpoint id for `Input`, the app key for `App`. Only **Add device** and **Add app** add one and only its remove button
removes one; the video source never changes the list (FR-018). At most 7 entries (8 with System,
FR-017). The track order is the list order (FR-021).

## Capture source (`crates/platform`, `crates/capture`)

| Kind | Fields | Source of truth |
|---|---|---|
| Device | the existing `capture::Device` | device monitor (spec #3) |
| Screen (Windows) | `path` (monitor device path, identity), `model` (may be empty), `left`, `top` (desktop position, for N), `width`, `height`, `refresh_hz`, `handle` (current `HMONITOR`, as u64) | `platform::capture::screens()` |
| Window (Windows) | `handle` (HWND as u64), `process_id`, `app` (key), `title`, `icon` (RGBA 32 × 32), `width`, `height`, `minimized`, `screen` (the `HMONITOR` holding most of it: its refresh is the window's native rate) | `platform::capture::windows()` |
| Portal (Linux) | `fd`, `node`, `kind` (monitor or window), `name` (what the portal returns, may be empty), `width`, `height` | `platform::screencast` |

Shown name: a screen its model, or "Screen N" when its model is empty or shared (N by desktop
position, FR-008); a window its title; a portal
source its name, else "Screen" or "Window".

## Known app (`crates/platform::apps`, app)

`KnownApp { key, name, icon: Option<Rgba>, state: Playing | Open | Closed, own_track: bool }`.
`key` is the executable name, lowercase, without `.exe` (research R13). `state` comes from the
platform's app watcher; `Closed` is a saved app that is not running. The Choose apps list is
ordered Playing, Open, Closed, then by name (FR-020). `own_track` is true when an `App` entry of
`recording.sources` has the key; its switch is off and disabled.

## Encoder table (`crates/record::encoders`)

`EncoderEntry { format: H264 | Hevc | Av1, element: &'static str, vendor: Nvidia | Amd | Intel |
Software, adapter: Option<u64> }`, at most one per format after the order rule (research R4).
States: `Probing` (the table is being built; the Codec select shows H.264 Software until done
and then the real list), `Ready(Vec<EncoderEntry>)`. An entry that fails at Start is removed
for the rest of the run.

## Recording settings in effect (`crates/record::Plan`)

Built from the settings and the chosen source at Start, then fixed for the recording (FR-004):

| Field | Rule |
|---|---|
| `width × height` | Device: the mode's size. Screen or window: native size, or the chosen height with the width keeping the source's aspect, rounded to even; never above native (FR-023). |
| `fps` | Device: the mode's rate. Screen or window: native refresh, or the chosen FPS when lower. |
| `range` | Always limited in the file; the input range is the session's range in use (research R6). |
| `encoder` | The table's entry for `codec`. |
| `bitrate_kbps` | `auto`: research R5's table; else the Mbps × 1000. |
| `tracks` | `Mix`, then `System` when on, then each source; each with its title. |
| `path` | `<folder>/CapturaX <YYYY-MM-DD HH-MM-SS>.mp4`, ` (2)`, ` (3)` added when it exists (FR-028). |

## Recording (`app/src/recording.rs`, pure state machine)

State: `Idle`, `Starting { plan }`, `Recording { started, path, size, missing_since, missing_total }`,
`Finishing { reason }` (it keeps the recording's path, size and missing time, and the stop time).
`WriteFailed` is the pipeline's `Failed` with `DiskFull` or `NotWritable`. The hotkey (FR-035)
sends `Start { from: Hotkey }` when idle, else `Stop(Hotkey)`; the tray's Record sends `Stop(Tray)`.
Every move from `Recording` to `Finishing` plays the stop sound (FR-035a). Where a Start came
from (`from`) no longer changes what a refusal or a failure does: neither opens the Record panel,
the notice's button leads to the fix (FR-035b): `NoticeAction::RecordingFolder` (**Settings**,
the settings panel on **Folders**), `NoticeAction::RecordSource` (**Choose source**, the Record
panel on its source category), `NoticeAction::RetryRecording` (**Try again**, `Start { from:
Hotkey }`), each with its own system notification tag beside the screenshot's
`settings:screenshot`. The first two light their target until the pointer passes over it or the
panel closes: a flagged folder row (`Prefs.folder-flag`: none, screenshots, recordings) and a
flagged devices list (`Record.devices-flag`), both UI state only. Events and effects:

| Event | Idle | Starting | Recording | Finishing |
|---|---|---|---|---|
| `Start { from }` (button, hotkey) | Checks: folder creatable, ≥ 1 GB free, a source available, an encoder. Refused: notice with its button (FR-035b), stays `Idle`. Else → `Starting { from }`, commands `BuildPipeline`, `OpenSources` (the sources attach to the built recorder). | ignored | ignored | ignored |
| `PipelineStarted` | — | → `Recording`; `ShowStatus`; dock, tray, taskbar, bubble on; start sound (FR-035a) | — | — |
| `PipelineFailed(e)` | — | → `Idle`; notice with the reason (encoder failed, …); encoder marked failed when it was the encoder; its button (FR-035b) | → `Finishing { Error }` | — |
| `Stop` (button, hotkey, tray) | tray: open the panel (FR-037) | cancel → `Idle` | → `Finishing { User }`; command `SendEos` | ignored |
| `WindowClosed` | — | → `Idle` | → `Finishing { WindowClosed }` | — |
| `SharingStopped` (Linux) | — | → `Idle` | → `Finishing { SharingStopped }` | — |
| `WriteFailed(DiskFull or NotWritable)` | — | → `Idle` | → `Finishing { DiskFull or NotWritable }` | — |
| `SourceMissing` / `SourceBack` | — | — | sets / clears `missing_since`, adds to `missing_total` | — |
| `Tick` (1 s) | — | — | elapsed and file size for the footer and the bubble | — |
| `Finished` | — | — | — | → `Idle`; status off; command `Copy { path, notice }` (the notice: the name, the reason, "Source missing for …" when `missing_total > 0`) |
| `Copied { notice }` (any state) | notice "Recording saved" with **Show** | same | same | same |
| `Quit` | quit | → `Idle`, quit | → `Finishing { Quit }`, quit after `Finished` (at most 5 s) | quit after `Finished` |

A running copy (FR-028) is cancelled at quit: its part file is deleted and the recorded file stays.

Volumes (FR-022) change in any state and, while `Recording`, are sent to the pipeline at once.

## Source hub (`app/src/sources.rs`)

`Hub { sessions: Map<DeviceId, Open { session, mode, range, consumers: Set<Preview | Recording> }> }`.

| Call | Effect |
|---|---|
| `acquire(device, mode, range, consumer)` | The device's session if open (`Joined`, with what it reported so far: `Playing`, the range in use, the first frame; mode and range must match, as FR-024 guarantees, a mismatch is logged and the session's kept), else opens one (`Opened`). Adds the consumer; the preview joining sets `set_presenting(true)`, a session opened for another consumer starts with `set_presenting(false)`. |
| `release(device, consumer)` | Removes the consumer and its tap; closes the session (taps first) when none is left; the preview leaving a session still held sets `set_presenting(false)`. |
| `tap(device, consumer, depth, on_buffer)` | Adds the consumer's tap (one per consumer; research R1), kept to tap a reopened session; dropped by `release`. Its drops are summed across reopens. |
| session `Error` | marks the session lost |
| device monitor `Added(id)` with a lost session | reopens it with a new number, the same mode, range, taps and presenting state (FR-013a), before the preview handles the event |

The hub numbers the sessions (frames and events carry the number). The app keeps the preview's
own session number from its `Open` command and hands the preview only the events of the session
the preview holds, under that number; on `Joined` it replays what the session reported, so the
preview state machine sees the usual `Playing`, range and `FirstFrame` sequence.

The preview's `Command::Open` and `Command::Close` become `acquire(…, Preview)` and
`release(…, Preview)`. The preview state machine itself does not change, except that while its
device is recorded, `ChooseMode` and `ChooseRange` are refused (FR-024; the toolbar locks them
first). The device source tells the preview which device it holds (`set_recorded`): from Start,
the wait for the device to play included, to the device's release before the end of stream or
after a refused start; the lock applies while that device is the toolbar's (open, or while hidden
the one showing would open).

## Audio routing (`app/src/inputs.rs`, `app/src/sound.rs`, `app/src/sound/tap.rs`)

`InputHub` (`inputs.rs`, pure, tested on its own): recording taps, each on an input endpoint;
in come the taps added and removed, the preview session's input (asked, live after its input's
`Opened`, released), capture events, the monitor's lists and a timer; out come commands
`Open { endpoint, number }`, `Close { number }` and `Route { tap, Route }` with
`Route::{Preview, Capture(number), None}`. Rules, for each endpoint with a tap:

- the preview's input is live on it: the taps take the preview's samples; no capture stream;
- the preview is opening on it: exclusive, a capture stream on it closes first (the preview
  waits for its `Closed` as for an older session); shared, a capture stream open keeps feeding
  until the preview's input is live, then closes;
- otherwise a capture-only stream (research R12) opens, numbered; not while the preview's
  closing session still holds the endpoint (its `Closed`, at most 1 s); one lost with `Gone`
  opens again when the monitor lists the endpoint; any other error is retried after 2 s.

`sound.rs` runs the commands (it owns the preview's session and its close queue): the preview's
`Feed` and each capture's samples hand each packet to their routed taps. A **recording tap**
(`RecordTap`) is a thread fed through a bounded `std::sync::mpsc` channel with a pool of sample
buffers (the audio thread only copies; nothing blocks and nothing is allocated once warm); the
thread runs a `Follower` (research R2) and pushes 48 kHz stereo into `Recorder::audio(i)` with
`pts = captured − zero`. The track is continuous from zero: samples before zero or before what
the track already has are cut, a gap is filled with silence, and when no samples come (no input,
a disconnected one, a handover) silence is pushed up to 200 ms behind real time, so the mux never
waits for a track.

System (when on) and each `App` source open a `Capture` of their own, not through the hub
(`CaptureTarget::System { exclude }` with `recording.exclude` plus the `App` sources' keys, or
`CaptureTarget::App(key)`), one tap thread each. A parts source (`Track::parts`) gives each part
its own follower and track, the track starting at the part's first sample and filled with silence
as above; `PartAdded` and `PartRemoved` reach the tap thread in order with the part's samples
(the platform sends them from the part's own thread) and become `add_part`/`remove_part`. A
capture that fails is not retried: its track stays silent. The track order is System, then the
list's sources (inputs and apps) in order.

## Recording status (UI)

| Place | Idle | Recording |
|---|---|---|
| Dock Record button | dot icon, off | dot icon, toggled red (FR-001) |
| Record button popover | start (play icon; disabled while starting) | **View in preview** / **Back to preview** (eye, crossed eye; not for the preview's device), **Stop** (FR-001a) |
| Panel footer | start (play icon) | red dot, `HH:MM:SS`, size (`812 MB`, `1.4 GB`), the popover's icon buttons (FR-003) |
| Panel controls | enabled | locked except volumes (FR-004) |
| Toolbar Mode, Color range | as today | locked, "In use by the recording", when the preview's device is recorded (FR-024) |
| Recording bubble | hidden | orange **REC** tag + time, size or both, per `overlay.recording` (FR-034) |
| Tray icon / menu | idle icon / **Record** | recording icon / **Stop recording** (FR-037, FR-038) |
| Taskbar | no overlay | red dot overlay (Windows, FR-038) |

## Hotkey binding (changes spec #5's rule)

Several actions may share one key (FR-036). The table registers each distinct key once; a press
runs each action bound to it in table order: `screenshot`, `recording_screenshot`, `record`
(and `live`, `live_screenshot` in spec #10). The recorder's "Taken" refusal no longer applies.
Under the Wayland portal too each key is proposed once, on its first action; the others are proposed with
none, and a press runs the one action the desktop reports.
