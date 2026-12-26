# Diagnosis: flaky real-time sync tests and the device that fails while listed (spec 10b input)

Date: 2026-12-21. Read-only on the repo; tests run locally (Windows, 32 logical CPUs).

---

## Bug 1: the real-time sync tests fail on a loaded machine

### What the CI shows (gh run view --log-failed)

| Run | Test | Failure |
|---|---|---|
| 48443269272 (main, #13) | `a_flash_and_a_beep_pushed_together_stay_together` | `flashes [500000000, 2500000000, 3500000000]`, 3 != 4: the flash of second 1 is missing |
| 48443269272 (main, #13) | `thirty_seconds_of_1080p30_with_two_sources` | `pushed: 897, repeated: 3, dropped: 3`; `assert_eq!(stats.video.pushed, 900)` fails |
| 50902918420 (main, #15) | `thirty_seconds_of_1080p30_with_two_sources` | `pushed 899` vs 900 (pipeline.rs:423) |

(The Ubuntu failures in 48438276889 and 50883518218 are something else: `mp4mux` / `isofmp4mux` missing on the
runner. `app/src/sound/tap.rs` `a_tap_records_a_continuous_track_through_a_gap` also failed twice on Ubuntu:
another timing-dependent test, out of this report's scope but the same class.)

Every Windows failure is **video**: a frame counted as `dropped` with a matching `repeated`. No beep was seen
missing in any log I found (roadmap says "a flash or a beep"; the evidence is flashes and frame counts).

### Reproduced locally

Baseline (no load): the three tests pass (`base.log`). With 48 busy loops on 32 logical CPUs, 3 runs
(`load-1.log` .. `load-3.log`):

| Run | live flash/beep | file flash/beep | thirty_seconds |
|---|---|---|---|
| 1 | FAILED: second 0 flash +83.2 ms (5 frames late) | ok | FAILED: pushed 893, repeated 7, dropped 7 |
| 2 | FAILED: `flashes [500 ms, 2500 ms, 3500 ms]`, second 1 missing | ok | FAILED: pushed 883, repeated 17, dropped 17 |
| 3 | ok | ok | ok |

Same signatures as CI. Beeps were always within +0.04 ms.

### Cause

The tests push frames from the test thread paced by the wall clock (`push`, crates/record/tests/pipeline.rs:134-181;
`record_flash_and_beep`, pipeline.rs:883-939), and the recorder's video feeder decides on the **wall clock** too:

- `Feeder::push` takes `now = Instant::now()` (crates/record/src/feeder.rs:316-328) and the timer thread repeats the
  last frame once a slot's deadline passes (feeder.rs:283-299).
- A slot's deadline is its window's end + the learned arrival delay + 1 ms (`deadline_of`, feeder.rs:113-116;
  `MARGIN` feeder.rs:51). The test stamps each frame with its exact intended time, so the learned delay is about 0:
  at 60 fps a frame that reaches the feeder about **9-10 ms late** has already been replaced by a repeat.
- A frame that comes after its slot was repeated is held for the next slot (`Fate::Held`, feeder.rs:178-186), and
  the next on-time frame replaces it (feeder.rs:194-198, counted `dropped`). Net: one frame lost, one repeated.
- The flash is 3 frames (pipeline.rs:927, frames 30..33 of each second). A stall of about 50 ms or more of the test
  thread (or of the feeder lock) around it loses all 3 white frames: "flash missing". A shorter one shifts it by
  whole frames (+83 ms = 5 frames, seen locally): ±2 ms check fails.
- `thirty_seconds_...` asserts `stats.video.pushed == 900` (pipeline.rs:423): any single late frame fails it.

Why it got worse on CI: `cargo test` runs the test functions of the binary in parallel (several x264 encodes at
720p60/1080p30, read-backs and copies at the same time, in a debug build) on a 4-vCPU `windows-latest` runner, so the
pusher thread misses 10 ms deadlines now and then.

Other real-time deadlines in the path, not seen failing but of the same kind:

- `audiomixer latency=200 ms` (pipeline.rs:58, 1153-1154) in a live pipeline (`appsrc is-live=true`, pipeline.rs:678-693):
  audio more than 200 ms late is mixed out (silence) and the late samples dropped. This is the only way a beep could
  go missing; it needs a 200 ms stall.
- `appsrc` leaky downstream with `max-time=1 s` (pipeline.rs:60-62, 684-687): drops after a 1 s stall.
- `isofmp4mux` in a live pipeline (the live test) times out on late pads.
- `finished(&events, Duration::from_secs(2))` (pipeline.rs:418) and `assert_ends_near` ±0.1 s (pipeline.rs:387-397)
  are wall-time bounds too.

### Is it a product bug?

Mostly behaviour by design, with one weakness worth fixing:

- The feeder is an output grid (research R8, live R21): a frame that arrives after its slot is repeated and then
  skipped. OBS does the same ("frames missed due to rendering lag", the video thread picks the closest async frame
  per output tick) and so does Sunshine. A slow or stalled PC gives a stutter (one repeat + one skip) in a real
  recording too; the content shifts by at most a frame, a whole flash vanishes only with a ~50 ms stall of the tap.
- Weakness: the tolerance is only the arrival delay learned lately (decays 2 ms/s, `DELAY_DECAY` feeder.rs:49), so
  after a calm stretch a 10-20 ms hiccup of the capture tap costs a frame. For a **file** recording latency does not
  matter: a fixed floor on the delay (for example 50-100 ms, `Output::File` only) would absorb normal scheduling
  hiccups at no visible cost (the repeats are decided later; frames still go out as they arrive). The live keeps the
  low floor. This is a product choice for the maintainer (recommended: yes, for files).
- The mix's 200 ms window can drop late audio; separate tracks are not affected. OBS grows its audio buffering
  instead (up to ~1 s) when a source is late. Not seen failing; note only.

### Proposed fix (tests deterministic, still testing what the product needs)

What the three tests really check is timestamps through the chain (no AAC priming, no B-frame offset, edit lists,
fragment/copy, slot fill, length, track titles): none of it needs real time. So:

1. **A simulated clock for the feeder.** Make the feeder's notion of "now" injectable (a `Clock` given at
   construction): the product uses `Instant::now()` and the timer thread; the simulated clock uses
   `now = pts + a fixed arrival delay` and calls `Pacer::tick` before each frame instead of a thread. The `Pacer`
   is already pure (feeder.rs:57-235) and has deterministic unit tests (feeder.rs:400+), so the decisions stay the
   same code.
2. **A non-live pipeline for the simulated pacing.** In that mode `appsrc` is `is-live=false`, `block=true`, not
   leaky; the mixer and muxers then run non-live (no timeouts): the pipeline back-pressures instead of dropping. The
   test pushes as fast as the machine goes, results are identical on any machine, and the 30 s test runs in seconds.
   Shape: a `Plan` field (`pacing: RealTime | Simulated`) or a `Recorder::start_simulated` behind a `test-support`
   feature; the product always uses RealTime.
3. **Assertions on behaviour, not speed.** In simulated mode the existing exact assertions stay (900 pushed, every
   flash and beep within ±2 ms, length ±0.1 s). `finished(...)` gets a generous safety bound (e.g. 60 s), not 2 s.
4. **One real-time smoke test kept** for the live configuration (leaky appsrc, mixer latency, live muxer):
   asserts only machine-independent facts: the file is valid with all tracks, `pushed + repeated` equals the slots,
   `dropped` equals the repeats caused by late frames, every flash/beep that is present is in step. The real-time
   quality (no drops on the maintainer's PC) stays a measurement in the spec, not a CI test.

Rejected: `--test-threads=1` on CI or longer sleeps: they lower the odds, not the dependency on machine speed.

---

## Bug 2: a device whose stream fails while it stays listed stays on "Could not open"

### Evidence (target/h-check/capturax.log, marks.log, pnp.log of the 2026-12-21 check)

- 18:44:58 `Disable-PnpDevice` round 1: `off failed: Falha genérica` (pnp.log): Windows refused to disable the C920.
- capturax.log:38-39: `session 1: Internal data stream error ... GstMFVideoSrc:source: streaming stopped, reason error (-5)`.
- capturax.log:40: `mapped to Failed("Internal data stream error.") (since playing 14.8 s, listed true, access Allowed)`.
- capturax.log:42: preview `Playing -> Failed(...)`; :47 devices read again: the C920 still listed. Nothing more
  until round 2's successful disable 19 s later (:52 `Failed -> Disconnected`, then `added` → reopened, Playing).

### Cause

1. Mapping: on Windows, an error of a device still listed, camera access allowed and not used by others is
   `DeviceError::Failed` (crates/capture/src/session.rs:121-133).
2. Preview: `session_event` turns `Failed` into `PreviewState::Failed` (app/src/preview.rs:1101-1118) and calls
   `retry_signal`, which only acts on `NoSignal` (preview.rs:901-916). Nothing else reopens it:
   - `came` reopens only a `Disconnected`/`Blocked` device (preview.rs:748-779), and it was never removed;
   - the 3 s re-read runs only while `waiting()` (preview.rs:286-297): not for `Failed`;
   - the relist after the error (`Command::Relist`, preview.rs:1108) finds the device listed, so it stays `Failed`;
   - only `TryAgain` (preview.rs:933-966), a wake (`Resumed`, preview.rs:503-521) or a removal + arrival reopen it.
3. Recording / live: the hub marks the session lost and remembers `signal` only for `NoSignal`
   (app/src/sources.rs:344-357); `retry_signal` reopens only `lost && signal` (sources.rs:361-366), called only for
   `NoSignal` (app/src/app.rs:2031-2040); `added` reopens only when the monitor lists the device again
   (sources.rs:371-376). So a recording or a live holding the device goes `SourceMissing`
   (app/src/app/device_source.rs:207-212) and keeps the last frame **forever**, not only the preview: the bug is wider
   than the observation.
4. The same holds on Linux for `ResourceRead` (or another error) of a device still listed (session.rs:143-145).

Why the NoSignal path cannot simply be reused as-is: a `NoSignal` reopen paces itself (each attempt waits the
session's 5 s first-frame wait, `NO_SIGNAL_AFTER` session.rs:100-101). A `Failed` reopen fails at once, so reopening
on the error would loop tightly. It needs a timer with backoff.

### How others do it

- **OBS Studio, win-dshow** (plugins/win-dshow/win-dshow.cpp): no automatic recovery. `Activate()` failing just
  clears the output (`obs_source_output_video2(source, nullptr)`); the header TODO still says "handle disconnections
  and reconnections". libdshowcapture's `reactivateCallback` (source/device.cpp) fires only for an HDR signal change.
  The user recovers by toggling the source (Deactivate/Activate) or a settings change. CapturaX would do better.
- **Chromium, VideoCaptureDeviceMFWin** (media/capture/video/win/video_capture_device_mf_win.cc): retries
  `MF_E_INVALIDREQUEST` calls up to 200 × 50 ms; on `DXGI_ERROR_DEVICE_REMOVED` it recreates the source and restarts
  capture by itself, bounded (`kMaxD3DRestarts`); `MF_E_HW_MFT_FAILED_START_STREAMING` checks the sensor activity
  monitor for "camera in use". Other errors go to the client (the page) to decide.
- **GStreamer `fallbacksrc`** (gst-plugins-rs, fallbackswitch): the proven GStreamer pattern: on a source error or
  stall it restarts the source every `restart-timeout` (default 5 s) until `retry-timeout`, showing a fallback
  meanwhile.

### Proposed behaviour

- A session that **had delivered frames** and fails with `Failed` while its device stays listed is reopened by
  itself, same mode, with backoff: about 1 s, 2 s, then every 5 s (fallbacksrc's 5 s), for the preview, the
  recording and the live alike. A reopen that plays returns everything as after No signal (hardening FR-002/FR-003).
- While retrying the preview shows a retrying state (options: keep **Could not open** with Try again and retry
  under it; or show **No signal**-like "reconnecting"). After a bound (e.g. 60 s or ~10 attempts) it stops and
  stays on **Could not open** + **Try again**, so a truly broken device does not loop forever. Recording/live keep
  trying as long as they run (like No signal today).
- Not changed: a device that fails on its **first** open (never played) stays **Could not open** (manual); **In use**
  stays manual (retrying could grab the camera from another app the moment it frees it; Chromium instead watches
  the activity monitor). Both are questions for the maintainer.

### Where the fix goes

- `app/src/sources.rs`: one supervisor for retries: keep why a session was lost (signal / failed-after-frames) and a
  next-retry time with backoff in the entry (sources.rs:344-366); a `next_wake()` so the app ticks it. Today the
  NoSignal retry is written twice (preview.rs:901 and sources.rs:361): in spec 10b's direction (`handle(event) ->
  Vec<Command>`) the hub should own the reopen policy for every consumer and the preview only show the state.
- `app/src/preview.rs`: `session_event` (1101-1118) maps `Failed` after `Playing` to the retrying state; `waiting()` /
  a wake for the timer; `try_again` unchanged.
- `app/src/app.rs:2031-2040`: route the retry for failures, not only `NoSignal`.
- `crates/capture/src/session.rs`: no change needed (the hub knows `seen.first_frame`); optionally tell
  "failed after playing" apart in `DeviceError` for clearer logs.
- Tests: pure tests in preview.rs/sources.rs (Failed after FirstFrame → reopen at the backoff times; Failed before any
  frame → no retry; bound reached → Failed + Try again; device removed meanwhile → Disconnected rule wins).
- Check: repeat the C920 `Disable-PnpDevice` refusal (it happened once by chance) or simulate it: hard to force; the
  unit tests carry it, and the C920 run confirms the reopen when a refusal recurs.
