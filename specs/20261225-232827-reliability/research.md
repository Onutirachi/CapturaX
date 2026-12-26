# Research: Reliability

**Spec**: [spec.md](spec.md) | **Date**: 2026-12-25

The faults and their evidence are in the code structure spec's
[research.md](../20261221-204822-code-structure/research.md) (R4, R6) and
[diagnosis/](../20261221-204822-code-structure/diagnosis/). This file holds what was checked for this
plan and what it decides. Sources were opened on 2026-12-25 from each project's main branch, unless a
line says otherwise. **Not proven** marks what the implementation must still check.

## R1. When to reopen a source, and for how long (FR-001 to FR-003, FR-005, FR-007)

**What others do**

| Project | On a device that fails | Source |
|---|---|---|
| GStreamer `fallbacksrc` | restarts the source after `restart-timeout` 5 s, gives up after `retry-timeout` 60 s (defaults) | gst-plugins-rs `fallbacksrc` |
| OBS win-wasapi | retries every 3 s (`RECONNECT_INTERVAL`), with no end | `win-wasapi.cpp` |
| OBS win-dshow | nothing: "handle disconnections and reconnections" is a TODO in its header | `win-dshow.cpp` |
| Chromium Media Foundation capture | restarts up to 2 times (`kMaxD3DRestarts`) when the graphics device is removed; any other error ends the capture | `video_capture_device_mf_win.cc` |

**Decision**: 1 s, 2 s, then every 5 s; the preview gives up 60 s after the failure, a recording or a
live does not. One pure `Backoff` serves video and audio. The `device_source` feature owns one
Reconnection per device, because it already sees every session event of the device hub, whichever
consumer holds the device. A try is one step in a fixed order: the preview first, then the hub reopens
the device only if it is still lost. The hub gives the new session all the old one's taps, so one
reopening serves every consumer. Rule: [contracts/reconnection.md](contracts/reconnection.md).

**Rationale**: the maintainer's numbers sit within what `fallbacksrc` and OBS use; the shorter first
steps suit a preview someone is looking at. One owner is what makes FR-007 true by construction.
Today's signal retry already uses this order (preview first), with tests.

**Alternatives**: `fallbacksrc` itself (it wraps the source inside the pipeline: our capture hands
frames to a mailbox outside GStreamer, and it would add an element to the preview's path); a timer per
consumer (reopens twice at once); the retry inside the hub (a service with no `next_wake`, not pure).

## R2. Disconnected or failed (FR-006)

Today the session's error thread sleeps 1 s, then asks the device list. **Decision**: it waits for the
list's own `Removed` event of that device and stops waiting when it comes; 1 s is only the upper
bound. The event carries the moment of the failure, and the tries count from that moment, not from the
end of the wait. A `Removed` that comes later turns Reconnecting, or the failed state, into
Disconnected, and a record of tries is dropped.

**Alternatives**: no wait at all (an unplug would flash **Reconnecting** before **disconnected**, a
visible change); asking the list repeatedly (a slower version of the event).

## R3. Windows audio that is reset (FR-004, FR-005, FR-017)

Today every "device invalidated" error on an endpoint that is still active is read as **Device in
use**. **Decision**:

- A new error, `Reset`: a stream that *was running* got an invalidated device, a stopped service or
  invalidated resources, or stalled for 2 s, and the endpoint is still active. `InUse` stays for an
  open refused because the device is in use.
- Another app taking the device for itself first looks like a reset; the first try, 1 s later, gets
  the "in use" answer and shows **Device in use** (US1 scenario 5).
- While the audio service restarts, a reopen can be told "invalidated" by an endpoint that is still
  active. That is not another app: one that holds the device gives `AUDCLNT_E_DEVICE_IN_USE` (measured,
  preview audio research R7). So a reopen of the endpoint whose stream was cut gives `Reset` for it, a
  try that failed, and the tries go on. A first open keeps `InUse` for it, as today (FR-005).
- Input and output reopen each on their own, with the existing `ReopenInput` and `ReopenOutput`, so an
  audio service restart brings both back without one waiting for the other.
- After 60 s the audio shows its failed state; a chosen output then falls back to the default, as
  today. The recording's and the live's inputs use the same steps with no end (today: every 2 s).
- Exclusive output: the wait says whether the device asked for sound. When it did not, nothing is
  written; after 2 s of that the stream counts as `Reset`. Microsoft's exclusive sample does the same
  ([Exclusive-Mode Streams](https://learn.microsoft.com/en-us/windows/win32/coreaudio/exclusive-mode-streams)):
  it waits 2 s, then ends the stream. It also fills the first buffer before the start; ours does so
  with silence, as the write on a timeout no longer covers a device that waits for it. The 2 s are 20
  waits of 100 ms in a row, not a clock: the PC's own sleep is not a stall. During a stall the
  stream's padding is asked at each wait, only so that a lost device is still told at once.

**Rationale**: OBS treats an invalidated device the same way (log and retry). **Alternative**: reopen
at once on a reset: the endpoint is often not usable yet, and FR-001 asks for one pace.

## R4. A frame up to 100 ms late (FR-008, FR-009)

`Pacer` fills an output slot when its deadline passes: the slot's end, plus the learned delay of the
source, plus 1 ms. **Decision**: it gets a tolerance when it is made: 100 ms for a file, 0 for the
live. A frame that arrives still fills any earlier empty slot at once, so nothing waits when frames
are on time. What this needs around it:

- **Queue**: the tap to a file recording is 2 frames deep and drops the oldest. A burst after a stall
  would be lost there, so the file's tap holds 100 ms of frames at the source's rate, with a limit
  (2 to 32 frames). The live keeps 2. A screen counts twice the rate its session was opened at: the
  Windows 11 capture asks for at most a picture every half frame, and the portal keeps its own rate
  (above twice the rate asked, its queue holds less than 100 ms). The rate is the open session's, also
  when the recording joined it. A deeper queue does not starve a Linux camera: when `v4l2src` runs
  low on driver buffers it adds one or copies the frame (`gstv4l2bufferpool.c`, 1.28,
  `resurrect_buffer` and `copy_threshold`); the portal already copies (`always-copy`).
- **Stop**: Stop marks the end time, waits at most 100 ms for frames captured before it, fills the
  slots up to that time, and only then ends the file. It ends sooner at a frame captured after Stop
  or once the slot of Stop's own moment is filled. The app let every source go before the end of
  stream, so no late frame could come: now the sound's taps go first, as before, then Stop, and the
  video source is let go once the file is finished.
- **Muxer**: nothing to change (T012, 2026-12-26). `mp4mux` waits for every track that has not ended
  and never gives up on a late one: `GstAggregator` uses a deadline only when the element gives
  `get_next_time`, and `gstqtmux.c` does not (read in GitHub's mirror of `main`; the log of 1.28.8
  shows no wait with a deadline either). Measured on the product's pipeline in real time, 60 fps,
  sound on time, frames released in bursts every 100, 400 and 1000 ms, x264 with and without its own
  latency: every packet that entered the muxer is in the file, same bytes and times, with
  `min-latency` 0 and 100 ms alike (the 1000 ms case ran only with 100 ms). So the video `appsrc` keeps `min-latency` 0. The limit is the
  inputs' 1 s queue: with 3 s bursts frames and sound are dropped there, before the muxer.

**Memory**: at 4K60 in NV12 a frame is about 12 MB, so 100 ms is about 75 MB in the worst case, only
during a stall. At 1080p60 it is about 19 MB. A screen, counted at twice its rate, can hold double.

**Alternatives**: raising the learned delay's limit (it would also delay the live); a queue inside the
pipeline (the repeat is decided before it).

## R5. Tests that do not depend on the machine (FR-026)

The four tests push frames on the wall clock and compare against a pacer that reads the wall clock, so
a slow machine changes the result. **Decision**: `Feeder` takes its time from a value given at
construction. The product passes real time. The tests pass a simulated one: "now" is the frame's own
time plus a fixed delay, the pacer is ticked before each frame, no timer thread runs, and the pipeline's
sources are not live and block when full, so nothing is dropped however slow the machine is. The exact
checks stay. A generous time limit only stops a hung test. One smoke test stays in real time and checks
only what holds anywhere: the file plays, has both tracks, its length is within its source's, and its
times always go up.

The simulated mode is a Cargo feature of `record` named `test-support`, turned on only by
dev-dependencies, so the product cannot be built with it by accident.

**Alternatives**: GStreamer's `GstTestClock` (drives the pipeline's clock, not our pacer, which is
where the dependence is); wider margins (hides real shifts, against US6 scenario 2); reruns in CI.

## R6. Encoder failures (FR-014, FR-015)

`nvenc` in GStreamer 1.28 reports every failure to open or start as the same `STREAM/ENCODE` error;
only its debug text, with NVIDIA's status name, tells them apart (`gstnvencoder.cpp`).

**Decision**: a pure function says whether a failure **repeats**: the element cannot be created, the
format is refused, or the text names an unsupported device, version or parameter. Everything else is
**passing**, an unknown text included: a wrong "passing" costs one more failed try, a wrong
"repeats" costs the encoder until the app restarts. A passing failure is remembered only for the
**Try again** of its own notice, which becomes an event of its own (today it is the same event as
Start). Start and Go live always begin with the first encoder.

The check gets two limits: 10 s to open, then today's 1 s to encode. 10 s is a safety limit, not a
measurement; the check runs off the main loop. The encoders are still checked one after the other and
the table comes when all are done, so each stuck one delays it by up to 10 s; it blocks none.

**The check** (T033). "Open" is the first frame reaching the encoder: the session opens when it takes the
format, just before. Each encoder runs on a thread of its own, abandoned when it does not open in time,
because closing a stuck one would not return either. OBS does the same with a small program per vendor
that it can end (`obs-nvenc-test.cpp` and `obs-amf-test.cpp` 2.5 s, `obs-qsv-test.cpp` 10 s, master,
2026-12-26). Ours stays in the process: NVENC must be checked where Media Foundation was loaded first,
and a stuck driver costs one idle thread. While the check runs the panel shows H.264 Software and waits
for nothing (unit test in the recording's logic; not watched in the running app).

**The texts** (T032; GStreamer 1.28 `gstnvencoder.cpp`, `gstnvencobject.cpp`). Repeats: `NO_ENCODE_DEVICE`,
`UNSUPPORTED_DEVICE`, `INVALID_VERSION`, `UNSUPPORTED_PARAM`, `UNIMPLEMENTED`, "Failed to set format",
and a `CORE/NEGOTIATION` error. Passing: "Failed to open session" (posted without a status, so a full
session limit looks like any other refusal there), `OUT_OF_MEMORY` and `INCOMPATIBLE_CLIENT_KEY` (OBS's
`nvenc-helpers.c` reads both as too many sessions, and the first two repeating ones and `INVALID_VERSION`
as an unsupported device and an old driver). `INVALID_PARAM` is passing too: we expect it for a size the
encoder does not take, which another source may not have (not tried), and a closing session gives it.

**Limit found (T032)**: the AMD (`amf*`), Intel (`qsv*`) and `d3d12*` elements post no error of their own
in 1.28; they only return a failed flow, so the error comes from the pipeline's source. It is reported as
`Other`, as before this spec: no other encoder is offered. Only NVENC, `va*` and the software ones reach
this function. The maintainer chose to leave it so (2026-12-26).

**Alternatives**: skipping the encoder for some minutes (Q1's other options, not chosen); asking the
driver for free sessions (NVIDIA only, and true only for that instant).

## R7. PipeWire not running at start (FR-016)

Today the PipeWire thread ends if its first connection fails, while a later loss is retried every 1 s.
**Decision**: the first failure enters the same 1 s retry; the thread ends only if its own loop cannot
be made. A new event says connected or not (true only once the server has answered: with socket
activation a connection can be accepted before the server runs), and the audio choice shows **Unavailable** while it is not,
also after a later loss.

## R8. Internal errors (FR-010 to FR-013)

- **Panics**: a hook set where the log starts writes the thread's name, the message, the place and a
  backtrace, then calls the default hook. The release build keeps unwinding, so a thread's panic does
  not end the app.
- **Server**: `Server::start` returns an error instead of panicking when a thread cannot start; the
  live shows "Live not started" with the reason (the existing `Refusal::Other`).
- **Properties**: a value for a GStreamer property is parsed first, and an unknown property or value is
  logged and skipped. Today `set_property_from_str` panics. gstreamer-rs's own fallible
  `value_from_property_str` is private: `capture::set_option` calls what it calls
  (`glib::Value::deserialize`) and checks the number's limits, since glib-rs panics on a value out of
  range too. It is in `crates/capture`, which `crates/record` uses, because the screen capture sets
  options the same way.
- **Locks**: `crates/record/src/pipeline.rs` has the only four locks in product code that panic when
  another thread panicked while holding them (searched in every crate). They take the data as it is,
  like the others already do.

## R9. The live's server (FR-018 to FR-022)

| Point | Decision | Basis |
|---|---|---|
| Client | IPv4 address, or IPv6 network /64, after an IPv4 address written as IPv6 is turned back into IPv4 | Mastodon does `ip.mask(64)` (`rack_attack.rb`); RFC 6177 gives a site at least one /64 |
| Full table (4,096) | drop the idle record (nothing open) unused the longest; refuse when all are in use | FR-019. The table of wrong passwords gets the same limit |
| All wrong passwords | past 20 in the last minute, every password answer comes 2 s late, right or wrong | a delay, not a refusal, so an attacker cannot lock friends out |
| Streams per key | 2; a third closes the oldest `/live.mp4` of that key | 2, not 1: a handover between tabs overlaps for a moment |
| Slow requests | above 96 of 128 connections, a request's head has 1 s instead of 5 s | FR-022. Apache's `mod_reqtimeout` limits the same thing (20 to 40 s, minimum rate), with no evidence that it shortens under load: the shortening is ours |
| Kept places | the last 16 of 128 serve only requests with a valid key; others get `503` | the key is in the request (`k=`), so it can only be checked after connecting |
| All 128 taken | the connection waiting the longest with no request in progress is closed for the new one | without it an accepted viewer could not present its key |

**Closing a stalled stream** (T039, measured on Windows): shutting a socket from another thread does not
wake a write blocked on it; the closed stream stayed open 9.7 s, until the write's 10 s limit. A shorter
write limit was not used: a search result, not checked against Microsoft's own text, says a socket is
in an unknown state after a send times out. `/live.mp4` writes without blocking instead, trying again
every 10 ms while the viewer's buffer is full, with the same 10 s limit. This also lets Stop end a
stalled stream.

**Known limit**: the 2 s delay does not stop many parallel tries. With 112 places for requests without
a key, an attacker with many networks gets at most about 56 tries a second. The per-client wait still
applies to each network. Refusing instead would give that attacker a way to lock everyone out.

## R10. A device the user may not open, on Linux (FR-023)

GStreamer's v4l2 device provider lists only nodes it can open, so a blocked device is invisible to it.
**Checked** on the Linux PC (2026-12-25) with a `v4l2loopback` device and `chmod 000`, as the normal
user, then removed: opening gives "permission denied", while its name
(`/sys/class/video4linux/<node>/name`), its number and its udev record
(`/run/udev/data/c<major>:<minor>`, with `ID_V4L_CAPABILITIES=:capture:…`) stay readable.

**Decision**: a platform function returns the capture nodes that exist but refuse access, with their
names. The preview shows **Blocked** naming one when it is the wanted device, or when no other device
is listed. Nodes whose capabilities do not include capture are left out.

**As built (T042)**: the rule is GStreamer's own
([`gstv4l2deviceprovider.c`](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/main/subprojects/gst-plugins-good/sys/v4l2/gstv4l2deviceprovider.c)):
a node that is also an output is left out, and the id comes from the same udev properties (`ID_PATH`, or
the place in `/sys` with none). Access is asked with `access()`, reading and writing, so no device is
opened or woken. **Limit**: udev keeps the capabilities of when the node appeared; a virtual camera
(`exclusive_caps=1`) appears as an output only and is not named unless udev reads it again while a
program feeds it.

**As built (T043)**: GStreamer's provider reacts only to a device's `add` and `remove` (`uevent_cb`, same
file) and keeps its list, so a permission given later is never seen. The app reads the refused devices with
each preview event; once one of them is no longer refused while the preview waits, a new monitor is started,
the way Windows' camera switch already does. A device that stays listed and loses its permission is opened
again once it is back. The last used device, when refused, is waited for even with another one listed.

**Auto audio row**: `auto_name()` gives the name of the disconnected input even when the choice is not
Auto. It uses that name only when the choice is Auto.

## R11. The tray menu, and a real sleep (FR-024)

**Tray**: `tray-icon` shows the menu with `TrackPopupMenu`, which runs its own message loop on the
thread that made the icon until the menu closes. Today that is the main thread, and winit's timers do
not run inside that loop. **Decision**: the icon and its menu live on a thread of their own. Changes
to the menu are sent to it and applied after an open menu closes; clicks come back as today's events.

**Sleep**: today a gap of 10 s between 1 s ticks counts as a sleep, for the preview; the live compares
the system's uptime with what the server sent. **Decision**: the platform says how long the PC has been
suspended since the app started, and only the growth of that number is a sleep.

- **Linux**: `CLOCK_BOOTTIME` minus `CLOCK_MONOTONIC` (the first counts suspended time, the second does
  not), and logind's `PrepareForSleep` for a suspend-to-idle that the clocks miss (below, "Linux,
  corrected").
- **Windows**: `PowerRegisterSuspendResumeNotification` with a callback; the time between suspend and
  resume is measured with `QueryInterruptTime`, which counts sleep. Chromium registers for these
  notifications because PCs with modern standby send the suspend message only to programs that do
  (`power_monitor`). The function is already in the `windows` crate the project uses.
- The live keeps its 5 s limit; the preview reopens after any real sleep, with its 30 s rule.

**Alternatives**: `QueryInterruptTime` minus `QueryUnbiasedInterruptTime` (as Chromium's
`time_win.cc` describes; simpler, but **not proven** on modern standby, where laptops could lose
today's behavior); a longer gap (a menu can stay open longer than any limit).

**As built (T046)**: `suspended()` counts from its first call, so the app calls it once at start (T047).

- **Windows** (`windows/sleep.rs`): the callback is the one Go's runtime registers for its timers
  ([`os_windows.go`](https://github.com/golang/go/blob/master/src/runtime/os_windows.go),
  `monitorSuspendResume`). Chromium registers a hidden window instead
  ([`power_monitor_device_source_win.cc`](https://chromium.googlesource.com/chromium/src/base/+/master/power_monitor/power_monitor_device_source_win.cc));
  the callback needs none. The first resume ends the sleep: a wake by the user sends two, a wake by the
  system only the automatic one. The count includes the up to 2 s between the notice and the sleep
  itself, and it grows when the notice of the wake comes, which may be after the app's first tick.
- **Linux** (`linux/sleep.rs`): the two clocks are read one after the other, so a reading that took 10 ms
  or more is taken again, and a growth under 100 ms is not a sleep.
- **Linux, corrected**: the clocks alone miss a suspend-to-idle on some PCs. Measured on CachyOS (kernel
  7.3.8, no cpuidle driver; `systemctl suspend`, woken by `rtcwake`'s alarm): frozen for 12.2 s, the
  difference grew 0.000 s; in suspend to RAM (`deep`) it grew 13.6 s in a gap of 14.6 s. The direct link's
  research R16 had measured it, and T046 first missed that. Thomas Gleixner's explanation: when the
  cpuidle driver has no `enter_s2idle`, the kernel does not stop its clocks
  ([thread](https://lkml.iu.edu/hypermail/linux/kernel/2507.1/05696.html)). logind's signal came in both
  modes, before the sleep and 0.7 s after the wake, so it counts what the clocks did not; a sleep that
  both tell of counts once. Electron follows the same signal
  ([`power_observer_linux.cc`](https://ayakael.net/mirrors/electron/src/commit/0917ed5f6f7f862f044e1b3097ce1becc0107670/shell/browser/lib/power_observer_linux.cc)).
  A sleep that skips logind (`rtcwake -m freeze`) is seen by the clocks alone.
- **Both**: a program that runs 10 s after the notice of a sleep has woken (Windows sleeps at most 2 s
  after it, logind 5 s), so the sleep counts then, without waiting for the notice of the wake: the live
  ends for the sleep, not for what the sleep broke. A shorter one may come a moment later.
- **Modern standby is still not proven**: one
  [forum report](https://en.delphipraxis.net/topic/12984-modern-standby/) says the callback told nothing
  there (cause not found); [another project](https://github.com/myn/deskhopplus/issues/292) measured that
  the window form does arrive, on one PC. If a user reports it, the window form is the next thing to try.

**As built (T047)**: both features keep the last `suspended()` they saw and act on its growth: the preview on
any, the live on more than 5 s, whose count of the server's chunks is gone. `platform::uptime` is gone too;
`Ctx.wall` stays, for the name of a screenshot's file. In the app on CachyOS (debug build, a virtual camera,
a preview and a live, 2026-12-26):

| Case | Result |
|---|---|
| The app stopped for 12 s (`SIGSTOP`) | no sleep; the live goes on (the camera shows No signal and is back in 50 ms) |
| Suspend to idle (`s2idle`) | "slept 14.2 s", once: the live ended for the sleep as the app ran again, the preview played 1.2 s later |
| Suspend to RAM (`deep`) | "slept 14.3 s", once: the same, the preview played 1.0 s later |

**As built (T048)**: `windows/tray.rs` has a `tray` thread that makes the icon, runs a message loop and reads
a queue of changes after every message.

- Sunshine does the same on Windows
  ([`system_tray.cpp`](https://github.com/LizardByte/Sunshine/blob/master/src/system_tray.cpp),
  `init_tray_threaded`), and `tray-icon` asks only for an event loop on the thread that made the icon.
- The queue is read after every message, not only after a wake of its own, because an open menu's loop
  takes that wake. `tray-icon` posts a `WM_NULL` after its menu, so the queue is read when it closes.
- Dropping the tray closes the queue, posts `WM_CANCELMODE` to the icon's window, which closes an open
  menu, and waits for the thread. So the app can quit by another way with the menu open.
- The tests use a window nobody sees, whose procedure runs a message loop as `TrackPopupMenu` does. Each of
  four broken variants fails one: no `WM_CANCELMODE`, no wait, the queue read only on its own message, a
  thread that does not end. The real menu: quickstart step 5, in measurements.md.

## R12. A device marked missing (FR-024)

The live clears the mark when it prepares a device again and the recording does not. **Decision**:
neither clears nor keeps it: both set it from the hub's real state at that moment.

**As built (T045)**: the hub's answer to a hold says whether the session is lost (it reported an error
and was not opened again since). One prepared while lost is present once it plays, not at its first
frame, which may come before an inferred range.
