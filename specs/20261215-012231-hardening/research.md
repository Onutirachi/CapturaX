# Research: Hardening

One decision per fault. The references are OBS Studio's and Sunshine's code as read on 2026-12-15
([reference-comparison.md](../20261210-141616-direct-link/reference-comparison.md)).

## R1. The device watchdog (FR-001, FR-004)

**Decision**: the session's open worker keeps watching after the first frame. The appsink
callback stores the time of each frame in an atomic (milliseconds since the session opened); the
worker, which already sleeps in 50 ms steps until the first frame, goes on in 250 ms steps until
the session closes or errs, and fails it with `DeviceError::NoSignal` once the last frame is
3 s old (`STALL_AFTER`). The first-frame wait keeps its 5 s (`NO_SIGNAL_AFTER`): opening a card
takes longer than a stall.

**Rationale**: one store per frame (FR-004); the existing error path does the rest (the preview's
**No signal**, the recording's and the live's source missing). OBS does the same with a timer
on the last frame time (`obs-source.c` `async_frame` timeout, about 3 s for "no signal").

**Alternatives considered**: a GStreamer `watchdog` element (adds an element to the frame path,
and its error text would need mapping); a timer in the app (the app does not see every frame of a
session the preview does not present).

## R2. Reopening a device in No signal (FR-002, FR-003)

**Decision**: two places, the ones that hold sessions.

- **The preview** (`app/src/preview.rs`): a `NoSignal` error of its session, for a device still
  listed and a preview not closed, opens the device again at once in the same mode and keeps
  showing **No signal** until a first frame (the state stays `NoSignal` while the reopen is in
  flight, so the text does not flicker to "Opening"). Each attempt lasts the session's own 5 s
  first-frame wait, so attempts come every 5 s with no timer in the app. A wake (`woke`) keeps its
  rule (Disconnected first).
- **The source hub** (`app/src/sources.rs`): an entry lost to `NoSignal` that no preview reopens
  (only the recording or the live holds it) is reopened by the app right after the event was
  handed to every consumer (`Hub::retry_signal`), with the same mode, range, taps and presenting
  state as `Hub::added` does for a device that came back. `acquire` on a lost entry reopens it
  instead of joining a dead session (a preview reopen while the recording keeps it).

**Rationale**: the recording and the live already turn an error into the source missing (last
frame repeated) and the next first frame into the source back (recording FR-013a, direct link);
only the reopen was missing. Reopening right after the error keeps the picture's return under
6 s (SC-001): the attempt in flight takes the first frames when the signal returns.

**Alternatives considered**: a 5 s timer in the app's tick (one more state to keep, and a return
up to 10 s after the signal); restarting only the pipeline inside the session (a UVC device
that stopped needs to be opened again).

## R3. Torn frames (FR-005): probe first

**Decision**: probe before any change. `target/h-torn/`: a generator fills the whole AOC screen
with one gray level per frame (a new level each refresh, 144 Hz); the app records it at 144 fps for
60 s; a script decodes every frame and checks that each one is uniform (spread of the luma under
a small threshold, except at the encoder's edges). A mixed frame shows two levels.

If frames mix, the fix is a Direct3D 11 fence after our copy (`ID3D11DeviceContext4::Signal`
with a shared fence that GStreamer's 11-to-12 copy waits on), or as a minimum a `Flush` after the
copy and the pool raised to 3 buffers. If none mixes, the probe's result is recorded and nothing
changes.

**Rationale**: our copy and GStreamer's import run on the same immediate context of the same
device (`gst_d3d11_device_new_wrapped` wraps our device), and Direct3D 11 orders work on one
context; a texture goes back to the spares only when GStreamer frees its memory. The order may
well be safe already; only a probe tells.

**Alternatives considered**: adding the fence blind (Sunshine's model); it costs a fence wait per
frame and may be redundant.

**Result (T005, 2026-12-15)**: no mixed frame. Two gray levels alternating each refresh full
screen on the AOC at 144 Hz (`videotestsrc pattern=blink`, contrast 0.3), a 60 s screen recording
at 1920x1080@144 (nvh265enc): 8631 frames decoded, each checked on the 1140 of 2304 sampled
points that alternate (the app's window and the taskbar covered the rest): 4321 light, 4310 dark,
0 with both. Nothing changes; the probe is in `target/h-torn/`.

## R4. A lost graphics device (FR-006)

**Decision**: the full-rate capture (`gpu_capture.rs`) starts a watcher thread that every 250 ms
reads `ID3D11Device::GetDeviceRemovedReason`; a failure ends the feed with an error ("the
graphics device was lost: <reason>"), as `TryGetNextFrame` failing with
`DXGI_ERROR_DEVICE_REMOVED` does. The screen hub then:

- a screen: as today, missing, closed, reopened by its path every second;
- a window: when the window still exists (`window_state` reads it), the same as a screen — missing,
  closed, reopened every second (a new capture makes a new Direct3D 11 device); only a window that
  no longer exists is **Gone**.

**Rationale**: OBS's `winrt-capture.c` recreates its device on `DXGI_ERROR_DEVICE_REMOVED`;
Sunshine reinitialises its display on `capture_e::reinit`. Our hub already reopens a screen that
left; a window was wrongly ended for good on any error.

**Alternatives considered**: `IDXGIFactory7::RegisterAdaptersChangedEvent` (tells of an adapter
change, not of a removed device); a reopen inside the platform (the hub owns the reopen and its
taps).

**Result (T009, 2026-12-15)**: Win + Ctrl + Shift + B (sent by script) 10 s into a 30 s screen
recording at 1920x1080@144 stalled the whole desktop for about 4 s (the preview's loop shows a
2.8 s gap), but did not remove our Direct3D 11 device: no "device was lost" line, the capture went
on by itself, the feeder repeated the last frame through the stall, and the file is 30.05 s and
plays through (`target/h-lost/`). So that key is not a device loss on this driver; a real one (a
driver update, a TDR) could not be forced here (no `dxcap -forcetdr`, no admin shell). The lost
path is covered by the hub's tests (a window that still exists opens again every second, a screen
by its path) and the watcher's `GetDeviceRemovedReason` check. The yellow border request answered
`Allowed` (status 4).

## R5. Desktop duplication when the full-rate capture fails to start (FR-007)

**Decision**: the screen hub's monitor entry gets a `duplication` flag. A monitor session that
fails before its first frame while the flag is off logs "full-rate capture failed (…); desktop
duplication" and reopens at once with the flag on; the backend opens `ScreenSource::Duplication`
for it. The flag stays for the entry's life.

**Rationale**: OBS's monitor capture falls back from WGC to DXGI duplication on a start failure
(`duplicator-monitor-capture.c` method `auto`). Duplication is the pre-24H2 path, already tested.

**Alternatives considered**: deciding before opening (no cheap way to know WGC will fail).

## R6. The cursor in a window capture (FR-008)

**Decision**: the same watcher thread (R4), for a window, compares the foreground window's
process (`GetForegroundWindow` → `GetWindowThreadProcessId`) with the captured window's, every
250 ms, and sets `GraphicsCaptureSession::IsCursorCaptureEnabled` when it changes. A screen keeps
the cursor on.

**Rationale**: OBS's window capture (`window-capture.c`, `wgc_cursor_toggle`) does exactly this;
inside the platform it needs no API through the capture crate and the hub.

## R7. The yellow border (FR-009)

**Decision**: once per run, before the first full-rate capture,
`GraphicsCaptureAccess::RequestAccessAsync(Borderless)`; its result is logged once. Each session
still calls `SetIsBorderRequired(false)`; a failure is logged once.

**Rationale**: OBS does the same (`winrt-capture.c`). Unpackaged apps are usually allowed; the log
tells when not.

## R8. A window minimized at start (FR-010): probe first

**Decision**: probe: start a window recording with the window minimized, restore it after 5 s,
read the log and the file. Windows Graphics Capture on a minimized window gives frames of the
minimized size, or none; on restore the content size changes and our handler recreates the pool.
If the probe shows frames after the restore within 2 s, nothing changes; if not, the hub's window
poll reopens the session on the Minimized → Restored change when the session never gave a frame.

**Result (T006, 2026-12-15)**: the capture itself is fine: a `d3d11videosink` window minimized
before `full_rate` started gave 0 pictures, then 15 in the second of the restore and 60 a second
after it (`target/h-min/`). The fault is the app's: a fed session sets its caps on its first
picture, so a minimized window never reports `Playing`, and Start gave up after its 5 s
(`OPEN_WAIT`) with "no source". Fix: while Start waits for `Playing`, a window the hub reads as
minimized is ready at once, at its restored size, beginning with the black frame the feeder
repeats until the restore (recording FR-013).

## R9. The display hold (FR-011)

**Decision**: `platform::power::DisplayHold`, held while wanted and released on drop.

- Windows: `PowerCreateRequest` (a simple reason string) and
  `PowerSetRequest(PowerRequestDisplayRequired)`; `PowerClearRequest` and `CloseHandle` on drop.
  Not tied to a thread, unlike `SetThreadExecutionState`.
- Linux: `org.freedesktop.ScreenSaver.Inhibit("CapturaX", reason)` on the session bus, on a thread
  of its own that keeps the connection (the inhibit ends with the connection) and calls
  `UnInhibit` on drop. A failure is logged once.

The app computes *wanted* in its tick: a device playing in a visible preview (window shown,
preview not hidden), or a recording running, or a live running. Changes are logged.

**Rationale**: OBS calls `os_inhibit_sleep_set_active` (Windows `SetThreadExecutionState`, Linux
the screen saver D-Bus inhibit) while it outputs; Sunshine keeps the display awake while
streaming. A power request is the documented modern call.

**Alternatives considered**: the XDG portal's `Inhibit` (asks the user on some desktops; the
screen saver interface is what KDE and GNOME both honour without a dialog).

## R10. WASAPI timestamp errors and discontinuities (FR-013)

**Decision**: in the capture loops of `stream.rs` and `loopback.rs`, a packet flagged
`AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR`, or whose QPC time is 0, takes the arrival time
(`Instant::now()` minus the packet's length) instead of its device time;
`AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY` is counted and logged (rate-limited). The mix
(`tap.rs`) already places sound by time; a wrong time in the past would cut it, an arrival time
cannot.

**Rationale**: OBS's `win-wasapi.cpp` ignores the device position when the timestamp-error flag
is set and uses its own clock; its audio core resyncs on a discontinuity.

## R11. Retrying per-app captures (FR-012)

**Decision**: in `loopback.rs`, a process whose stream failed to start goes to a retry list with
its next try 3 s later and a count; the manager's existing process scan retries it when due, up to
5 attempts, and forgets it when the process exits. A stream that ends with an error after it
delivered counts as a failure too.

**Rationale**: OBS's application audio capture re-hooks on its 3 s window scan; our comment at
`loopback.rs:15` records the gap.

## R12. Logging a cut (FR-014)

**Decision**: `Track::samples` in `tap.rs`, when a packet starts before the track's end by more
than the rounding (`CONTINUOUS`), logs at warn the track's name, the time and the milliseconds
cut, at most once a second per track with the total since the last line.

## R13. A token that gives no stream (FR-015)

**Decision**: in `crates/platform/src/linux/screencast.rs`, when a cast started with a restore
token gets no stream (empty `streams`, or a `Start` response other than cancel), the cast logs it,
reports the token as stale (a `CastEvent` that makes the app clear `screen.restore_token`), and
runs `SelectSources` and `Start` once more without the token (the picker opens). A cancel of that
picker is the existing cancel.

## R14. Adaptive quantization on NVENC recordings (FR-016)

**Decision**: `configure_recording` sets `spatial-aq=true` and `temporal-aq=true` on the `nv*`
encoders (the new `nvcodec` elements have both properties; `temporal-aq` is H.264/HEVC only on
some GPUs, so it is set only when the element has it). The live is unchanged. A probe records the
highest mode (2160p60) with and without AQ and compares encode speed and size.

**Rationale**: OBS's NVENC defaults to psycho-visual tuning (spatial AQ on) and lookahead off;
temporal AQ is on in OBS's "max quality" presets. Size stays within the bitrate (CBR/VBR keep
their rate).

**Result (T016, 2026-12-15)**: 1800 frames of a real 1080p recording decoded and scaled to 2160p
on the GPU (`d3d12h264dec ! d3d12scale`), encoded at 40 Mb/s VBR p5 (`target/h-aq/`):

| Encoder | AQ off | AQ on | Size vs target (150.2 MB) |
|---|---|---|---|
| nvh265enc | 18.1 s, 123.1 MB | 15.2 s, 154.0 MB | +2.5% |
| nvh264enc | 19.7 s, 143.8 MB | 19.4 s, 155.8 MB | +3.7% |
| nvav1enc | 12.7 s, 153.2 MB | 12.2 s, 154.7 MB | +3.0% |

Every run is 92–148 frames a second, well above 60 (the decode and scale bound it), and AQ costs
nothing measurable. Without AQ, VBR undershoots on this content; with it the encoder spends the
budget, within 5% of the target (SC-007).

## R15. A source that does not change starts late (FR-010a)

**Found** (maintainer's validation, 2026-12-15): two recordings of a Chrome window began 2.1 s and
3.0 s after their first frame, when the pointer passed over the window.

**Cause**: Start waits for the source's first frame, and only then builds the recorder. The feed tap
dropped every frame while there was no recorder, that first one included. A capture gives a picture
only when its source changes, so a still window gave the recorder nothing until something in it
changed. The feeder then filled the file from zero with that late picture.

**View in preview** stayed empty for the same reason: its tap, added while recording, waited for the
next picture. The video area was also cleared after the tap was added, which would drop a picture
that came at once.

**Decision**: a screen or window session keeps the last frame that reached its tee, and a tap added
later begins with it, stamped now: the view, and a live that joins a recording's still window (or
the reverse). The view's tap is added after the clear, and again when what the view shows changes.
The held source also keeps the last frame its feed tap gave, and hands it to each recorder before
any newer frame. The same path serves the live's Apply and the Linux portal. A device's session
keeps nothing: the preview's path is unchanged. A source with no frame yet still begins
black (recording FR-013). The cost is a reference to one frame, which the feeder holds anyway.

## R16. A minimized window's size and caption (FR-010b)

**Found** (maintainer's validation, 2026-12-15), with a maximized Chrome:

- Minimized at Start, it was recorded at 968x812, its size when not maximized, with bars once it
  came back at 1920x1032. `rcNormalPosition` is never the maximized size. **Fix**: when the
  placement restores maximized (`WPF_RESTORETOMAXIMIZED`), the size is its screen's work area.
- Minimized while recording, the file showed a blown-up corner of the window. Chrome draws its own
  caption, so its client area while minimized is 144x20, not empty, and that picture replaced the
  last one. **Fix**: no picture of a window is taken while it is minimized (`IsIconic`),
  nor after its restore while the picture still holds only the caption.

**Left as it is**: a Chrome restored while recording gives about 50 ms of black pictures at its full
size before its content. Keeping the capture's buffers at their size while it was minimized did not
change it. The likely source is Chrome not having drawn yet, which is not proven. Holding the last
picture longer would delay every restore, and the maintainer did not notice it.

**Limit**: the client area of a minimized window cannot be read, so both sizes are of the whole
window. One with the system's title bar, recorded without it, can still get narrow bars.
