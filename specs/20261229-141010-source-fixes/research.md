# Research: Source Fixes

**Date**: 2026-12-29 | **Spec**: [spec.md](spec.md) | Code read at `e9a09e35`

Each item of #10d's [source-comparison.md](../20261227-105904-compatibility/source-comparison.md) was read again on both sides: the
source, and our code with its callers. Its rows were leads; where one was wrong, the item says so. The central quotes were opened a second
time before the plan. **[S]** or *source*: opened now; **[M]** or *measured*; **[A]** or *assumed*.

**Paths**: `REF/`, `ref/` and bare paths (`obs/`, `gst/`, `web/`...) are the sources of the comparison, at the commits it lists (`web/`: single
files downloaded then). `NEW/`, `new/`: downloaded on 2026-12-29 (WirePlumber 0.5.8 `ac69acb3`, xdg-desktop-portal-kde by tag, Chromium's
dialogs, SDL, miniupnpd, WebRTC, Tailscale, Firefox and Chromium's EventSource). Paths of ours begin at the repository or at the crate.

## R0. Which faults were seen happening

| Fault | Result, 2026-12-29, Windows |
|---|---|
| CAP-2 | **measured**: a recording held, No signal, then a reopening that fails: nothing schedules another try (unit test) |
| PLA-1 | **measured**: a second start that asks and leaves before the first listens frees the name; the next start is "first" (unit test) |
| PLA-2 | **measured**: a good file held without sharing gives `Damaged { kept_as: None }`, and the next save replaces it with no copy left |
| PLA-3 | **measured**: the save fails with error 5 while another program has the file open; the file keeps the old content |
| LIV-3 | **measured**: the compiled player with a fake server asks once in 60 s after a 503, 61 times after a 429 or 500 |
| All others | read in the code |

The tests that showed the first four are the start of the fixes' own tests (kept by the agent in `scratch/sf-repro.patch`).

## R1. CAP-2: retry after No signal when the reopening fails (FR-001)

- **Fault real?** Yes, reproduced (R0).
  - No signal makes no record: `app/src/features/device_source/logic.rs:412-416`. Only a `failure.played` error (`:417`) or an existing record (`:429`) goes on.
  - Preview: `machine.rs:1106` reopens at once and keeps the state NoSignal. If that session fails before a frame, `reconnects` (`machine.rs:1322`) is false for NoSignal, so it becomes **Failed**.
  - Recording or live alone: `Hub::retry_signal` (`services/sources.rs:373`) wants `signal`, false after another error; `reopen_lost` (`:388`) is only called by a record. Only a relisting (`added`) reopens it.
  - Same hole after **Gone**: the record ends, the relisted device is opened once, and a failure there is not tried again for a recording or live. FR-001 does not name it; the rule below covers it for them.
- **Who drives retries**: No signal, the preview's `retry_signal` first, then `Note::DeviceSignalLost` -> `RetrySignal` -> hub, which does nothing if the preview already reopened. Other errors, the `Reconnection` record's timer in `device_source` (1, 3, 8, 13 s).
- **Source**: `REF/gstrs/utils/fallbackswitch/src/fallbacksrc/imp.rs:1961-1968` (state change failure) and `:4032` (error message) both call `handle_source_error`, which restarts the source: "Try again later if we're not shutting down".
- **Decision**: keep the No signal loop. Start a **new** record at the first other failure after it. In `failed()`, the branch `failure.played` becomes `failure.played || after_signal || (no record && a consumer's hold is missing)`.
  - `after_signal`: the failed session is the preview's and the preview's published state is `NoSignal(device)`. `io::session` computes it from `facts.preview` (published before the preview hears this event) and passes it in `Event::Session`. No memory to clear.
  - `machine.rs:1322`: `NoSignal(_) => true`, so the preview shows Reconnecting.
  - The record must be new, not the old one continued: No signal sets the old one's `preview_until` to None, so the preview would show Reconnecting with no 60 s limit, and stay there when the recording ends.
  - In use or blocked: unchanged (reliability rule 5). The preview stops with its own state; a recording or live goes on trying. The 60 s count from the new failure. No signal again during the tries: as today.
- **Left as today**: **Try again** pressed during No signal shows Opening (`machine.rs` test `try_again_reopens_in_the_same_mode`); a failure then shows Failed with its button, for the preview alone.
- **Alternatives rejected**: a record made at No signal (an unheld one is dropped by `end_unwanted` in the same call, and its steps would be long past); a set of "devices without signal" (must be cleared in five places, else a device chosen later is retried by mistake); letting `retry_signal` ignore `signal` (reopens in a tight loop when the failure is immediate).
- **Tests that fail without the fix**: `device_source/logic/tests.rs` (No signal, then `broken()` not played: tries at 1, 3, 8 s; preview alone gives up at 60 s; InUse stops the preview only; held and missing with no preview); `machine.rs` (NoSignal then Failed -> Reconnecting); `core/route.rs` `Return` simulation, whose `Outage` needs a first error of No signal: back within 6 s for preview, recording, live.
- **Files**: `device_source/{logic,io}.rs`, `device_source/logic/tests.rs`, `preview/logic/machine.rs`, `core/route.rs` (tests), a rule added to the reliability contract `reconnection.md` or this spec's own.
- **Claims**: steps 1/2/5 s and 60 s, existing (`core/backoff.rs`). "Every error is retried", **source**. That a device really fails so after No signal, **assumed**.
- **Risk**: low. A device that never played but gave No signal first is now tried too, which FR-001 asks.


## R2. AUD-4: System and app sound after PipeWire restarts

- **Fault real?** Yes for System and an app; **no for an input**, which already returns.
  - System/app: `Graph::lost` (`crates/platform/src/linux/pipewire.rs`, end of `impl Graph`) drops sink, links and stream, sets `failed` and reports `Error`; `relink` skips a `failed` loop for ever. A stream's own `Error`/`Unconnected` is only reported (`Graph::stream`, `state_changed`): the dead stream stays in `entry.stream`, so nothing remakes it. `Graph::open` without a connection is `failed` too, so a recording started while PipeWire is down never gets sound. The app only logs: `app/src/features/inputs/logic.rs` `apps_capture`.
  - Input: `Reports::lost` sends `Removed`, `Sessions::lost` sends `Error(Failed)`; `InputHub::capture_error`/`monitor` (`inputs/logic/hub.rs`) reopen on `Added`, or by `Backoff` with no limit. Both orders of the two events work (traced). When the preview feeds the tap, `preview_lost`/`preview_live` do it.
- **Source**: OBS `ref/obs/plugins/win-wasapi/win-wasapi.cpp:1110` `#define RECONNECT_INTERVAL 3000`, and after a failed read `reconnect = true;` with no limit. PipeWire `ref/pipewire/src/pipewire/stream.c:1520` `if (id == PW_ID_CORE && res == -EPIPE) stream_set_state(stream, PW_STREAM_STATE_UNCONNECTED, ...)`: a lost stream must be made again. obs-pipewire-audio-capture has no reconnect (its core error callback only logs, `pipewire-audio.c:333`).
- **Decision**: in the app, with the reliability `Backoff` (1 s, 2 s, then every 5 s, no limit), as the hub does for inputs.
  - `Inputs` gets `apps_lost: BTreeMap<TapId, Backoff>`. `AppsCapture` `Error` (not `Unsupported`): entry made or kept, `try_failed()`. `Opened`: entry removed. `Tick`/`next_wake`: also these; a due try gives `Command::ReopenApps(tap)`. `Exiting`: cleared.
  - Optional, 3 lines: `Monitor(Connected(true))` starts the try at once (`try_again`).
  - `io.rs`: `AppsCapture` keeps its `target`; `start_apps` is split so that `ReopenApps` closes the old capture and opens a new one **on the same `RecordTap`** (same sender). A tap that is gone: ignored. `untap` tells `TapRemoved` for every tap, not only inputs', so the entry goes (`hub.remove_tap` on an unknown tap changes nothing).
  - Do not clear the entry on `Closed`: a reopening closes the old capture, whose `Closed` comes later.
- **The gap stays in sync, no new code**: the tap's thread fills silence to 200 ms behind real time (`io/tap.rs` `SILENCE_LAG`, `run`). The first new packet is >100 ms from where the follower expects it, so it restarts at its capture time (`crates/audio/src/follower.rs` `GAP_SECONDS`), and `Track::samples` fills exactly up to it. Another graph rate makes a new `Follower`. On Linux an app is always part 1 (`linux/audio.rs` `Loopback::open`) and closing sends no `PartRemoved`, so its lane and mix input continue.
- **Alternatives rejected**: rebuilding inside `Graph` at the next connection: needs its own timer for stream failures (the existing one quits the main loop), repeats `Backoff`, and is testable only with a real server. A new tap per try: a second track.
- **Test that fails without the fix**: `inputs/logic.rs`: `Error` → nothing at once; +1 s `Tick` → `ReopenApps(3)`; error again → +2 s; `Opened` → no wake; `TapRemoved`/`Exiting` → no wake; `Unsupported` → never. Replaces the "failure only logged" half of `an_apps_capture_s_close_is_handed_back_and_its_failure_only_logged`. Input: a hub test with `Removed`, `Error(Failed)`, `Added` (passes today; guards FR-002). The gap itself is covered by the missing-second test in `tap.rs`. Linux PC: restart PipeWire 10 times in one recording with System, an app and an input (SC-001).
- **Files**: `app/src/features/inputs/logic.rs`, `inputs/io.rs`; comments in `crates/platform/src/audio.rs` stay true ("the caller opens a new capture").
- **Marks**: steps 1/2/5 s: source (ours, `core/backoff.rs`), from reliability R1. Return ≤ 5 s step + 1 s `RETRY` + opening, under SC-001's 10 s: assumed until measured. WirePlumber alone restarting relinks our stream: assumed. OBS's 3 s not used, to keep one set of steps.
- **Risk**: Windows shares the logic, so a failed device enumerator there would also be tried again (harmless; hold it to Linux with `ctx.os` if FR-002 is read strictly). Not covered: another program destroying our sink (no error reaches us on WirePlumber 0.5.8).


## R3. LIV-3 and LIV-29: what the server answers and what the page must do

From `crates/live/src/server.rs` (all [S]). A page cannot see an EventSource's status, only that it is CLOSED.

| Answer | When (server.rs) | `/live.mp4`, playlist: page today | `/api/events`: page today | Page after the fix |
|---|---|---|---|---|
| 200 | served | plays | updates | the count of refusals starts again |
| 403 `{"full":true}` | viewer limit (`full`, 1704) | asks every 5 s | never given | unchanged (5 s, direct-link FR-017) |
| 403 empty | no key or a revoked one (1550, 1574, 1666) | new key after 2 s | **dead** | both: new key after 2 s, then password or ended |
| 503, no Retry-After | no run served: Apply, or before the first key chunk (1577, 1620, 1680) | MSE: **stops for good**; HLS: 1 s | never given | growing wait |
| 503, Retry-After 2 | 128 connections, client table full (`admit`), or over 112 without a valid key (`answer`, keys_only) | MSE: **stops for good**; HLS: 1 s | **dead** | growing wait, at least 2 s |
| 429, Retry-After 2 | 64 connections of one client, or its 30 requests/s after a burst of 400 | every 1 s, below what the server asks | **dead** | growing wait, at least 2 s |
| 400, 404, 405, 408, 431 | malformed or slow request; not from our page | 1 s | **dead** | growing wait |
| no answer | network, PC gone | 1 s | browser retries, or **dead** in Firefox for some errors | stream 1 s as today; updates growing wait |

`POST /api/key` (401, 429 with its real wait, 503) is already handled by `key.ts`; it is not changed.

Shared rule, one pure function `retryWait(refusals, retryAfterMs, random)` in a new `viewer/src/retry.ts`:
`max(min(1000 * 2^n, 8000), Retry-After) * (1 + random/2)`: 1, 2, 4, 8, 8 s..., each up to half longer.
- 1 s, doubling, 8 s cap: **[S]** `ref/hlsjs/src/config.ts:607-611` "maxNumRetry: 6, retryDelayMs: 1000, maxRetryDelayMs: 8000"; formula in
  `ref/hlsjs/src/utils/error-helper.ts:36-44`. No limit of tries (hls.js: 6): the page has nobody to press retry. Ours, **[A]**.
- Added up to 50% at random: **[A]**, hls.js has no jitter. Only added, never subtracted, so Retry-After is always respected.
- Longest wait 12.0 s **[M]** (1e6 draws), inside SC-001's 15 s. Load, both channels of each page refused, modelled **[M]**: 10 pages of one
  address: 20 requests in the busiest later second, then 2/s; 64 pages: 128 then 13/s. Under 30/s with a burst of 400 (server.rs:46-49).


## R4. LIV-3: Page's retry after a 503 on the stream

- **Fault real? Yes, reproduced [M].** The compiled `viewer/dist/player.js` with a fake `fetch` on simulated timers: 503 gives **1 fetch in 60 s and
  tells the page nothing**; 429 and 500 give 61. Script: `scratch/sf-player-503.mjs`.
  - `viewer/src/player.ts:218-222` sets its own `running = false`. `main.ts:182` starts it only when the page's `playerRunning` is false, and only
    `restarting` (`main.ts:190`), `unsupported` or a disconnect clears that. A `live` that comes without a `restarting` before it changes nothing.
  - Triggers: the updates' connection was down during `restarting` and came back at `live`; or 503 for a full server, which no `live` follows.
  - Not on native HLS: a 503 falls to `video.src`, whose `onerror` starts again after 1 s (`player.ts:177-182`), with two requests each time.
- **Source [S]:** `ref/hlsjs/src/utils/error-helper.ts:86-92` "Do not retry on status 4xx [...] (httpStatus < 400 || httpStatus > 499)".
  mediamtx's page retries any fatal error at a fixed 2 s: `ref/mediamtx/internal/servers/hls/index.html:83,120` "const retryPause = 2000;".
- **Decision:** in `player.ts`, any answer that is not OK, other than 403, tells `stalled()` (spinner) and starts again after `retryWait`; the 503 case that
  stops goes away. The same for a refused HLS playlist, instead of giving the URL to the video. The count goes back to 0 on an OK answer. It is kept
  across `start()`, because a retry calls `start()`. `restarting` still cancels it (`stop()` clears timers) and `live` then starts at once.
- **Kept as today:** a network failure or a read that ends is retried after 1 s. Growing those would make a phone that lost Wi-Fi wait up to 12 s instead of 1.
- **Differs from hls.js:** we also retry 429. hls.js never retries 4xx; our server sends 429 with Retry-After, which means "later".
- **Alternatives rejected:** starting the player at every `live` (does not cover a full server, which sends none); a fixed 2 s as mediamtx (all pages return
  together); clearing `playerRunning` on 503 (still waits for an event that may never come).
- **Test that fails without the fix:** new `viewer/test/player.test.js` on `dist/player.js`, with stubs as in `p.mjs`: 503 five times, then 200: the
  sixth fetch comes, waits never under Retry-After. Also: 503, `stop()`, no more fetches; full 403 stays at 5 s. New `viewer/test/retry.test.js`: the values.
- **Files:** `viewer/src/player.ts`, new `viewer/src/retry.ts`, their `viewer/dist` (committed, CI compares it; the server's
  build script embeds every compiled file, so no table changes), tests, and the http contract's line "503 [...] the page waits for `live`".
- **Risk:** low. Background tabs run timers late, so SC-001's 15 s holds for a visible page only **[A]**.


## R5. LIV-29: Page when the event stream is refused

- **Fault real? Yes, read [S], not run in a browser.** `main.ts:349-355` listens to `state` only, with no `error` handler. `server.rs:1548-1551` answers 403;
  429 and 503 come from `admit` and `answer`. While the player reads without trouble, nothing else tells the page of `ended` or an Apply.
- **Source [S]:** HTML, `ref/web/html-sse.html:203-205` "if response's status is not 200, or if response's `Content-Type` is not `text/event-stream`, then fail the connection"; 306-311 sets readyState CLOSED, fires `error`,
  "it does not attempt to reconnect". While the browser retries by itself, `error` also fires, but with readyState CONNECTING (282-283).
  - **Firefox closes for more than refusals:** `new/es_gecko.cpp:814-824` calls `DispatchFailConnection()` for every network error not in its list (refused, timeout,
    reset, interrupted...). An unreachable network or a DNS failure is not in the list. Chromium reconnects on those (`new/d_es_blink.cc:320-341`).
- **Decision:** a small class `Updates` in `retry.ts` that owns the EventSource. On `error` with readyState CLOSED (2) only:
  1. wait `retryWait`; 2. `fetch` the same `/api/events?k=` to learn the status, and abort it as soon as the headers come;
  3. OK: open a new EventSource; 403: the player's `refused` path; anything else or no answer: count one more, honour Retry-After, back to 1.
  The count goes to 0 at EventSource's `open`, not at the probe. The server sends the current state on connect (`events.rs`, `subscribe`), so a missed
  `restarting`, `live` or `minimized` needs nothing more. `close()` cancels timer and probe: `disconnect()` calls it.
- **Also needed for "password or ended state":** `refused` in `main.ts:338-347` ignores `connect()` returning false (nobody answers), and the page then spins for ever:
  player and events are both gone. `watchHere` (`main.ts:223-229`) already shows "ended" there. Do the same in `refused` and in the `password` state (`main.ts:169-174`).
- **A missed end:** the ended server is gone, so the page cannot learn it: it keeps the spinner until a new live answers 403, then recovers. As today. FR-004 says "when the
  server accepts it again", so this is outside it.
- **Alternatives rejected:** reopening blindly (403 cannot be told from 503, so a revoked key would be asked for ever); `connect()` on every close (restarts a video
  that plays well, and sends the password again); reading SSE by `fetch` instead of EventSource (a parser of our own); `/api/status` as the probe (does not check the key).
- **Test that fails without the fix:** `viewer/test/retry.test.js` with a fake EventSource, `fetch` and clock (`Clock` of `popover.ts`): CLOSED + 503, 429, 200 opens a second one;
  403 calls `refused` once; CONNECTING does nothing; `close()` during the wait opens nothing. `main.ts` itself runs on import and has no test today: the wiring
  is checked in a real browser (block the port or fill the 64 connections during a live).
- **Files:** `viewer/src/retry.ts`, `viewer/src/main.ts`, `viewer/dist`, test.
- **Risk:** the probe opens a second event stream for up to 0.5 s (`events.rs:15` `LOOK`): the viewer's count counts keys, so it does not change **[S]**. A connection that
  hangs without closing (a phone that changes network) is not covered: EventSource has no timeout. Outside FR-004.


## R6. PLA-2: Settings file that cannot be read at start

- **Fault real?** Yes. `crates/settings/src/file.rs:25-28`: every read error except NotFound goes to `damaged()`, which renames (`:55`); `app/src/main.rs:73-76` then sets `write_now`, and `save_soon()` writes defaults 300 ms later. Two ways to lose: the rename works (file readable by nobody but renameable) and the settings become `.damaged-*`; or the rename fails (`kept_as: None`) and the defaults overwrite the file once it is free.
- **Second path, not in the comparison**: `main.rs:167` `file_time` uses `File::open`, so a held per-user file has no time; if a read-only app folder also has a file, `location.rs` picks the app's file, loads it, and later saves it over the held user file. `fs::metadata` instead: a stat works on a file held with no sharing (measured, Python `os.stat`).
- **Also**: a really damaged file whose rename fails is overwritten today (against app-shell FR-030). Same fix.
- **Source**: `web/cr_json_pref_store.cc:682-687`: "case PREF_READ_ERROR_ACCESS_DENIED: case PREF_READ_ERROR_FILE_OTHER: case PREF_READ_ERROR_FILE_LOCKED: ... read_only_ = true"; `:574` a read-only store never writes. Parse errors are the only "damaged" ones (`:698`). It does not retry the read.
- **Which errors**: no list is needed: as in Chromium (FILE_OTHER), *every* read error but NotFound = unreadable. Measured on Windows: held without sharing 32, `LockFile` region 33, ACL denied 5. Linux has no mandatory locks; expect EACCES, EIO, EISDIR (assumed). Invalid UTF-8 and bad TOML were read, so they stay damaged.
- **Decision**: `LoadOutcome::Unreadable`. `load` tries every 100 ms for 2 s; NotFound on a retry = NoFile. A damaged file that cannot be renamed also returns `Unreadable`, so `Damaged.kept_as` stops being an Option. In `main.rs`, `Unreadable` gives `Store::new(default, None, ..)`: path None is the existing memory-only mode, so saver, `flush` at quit and `Shell::FlushSettings` never write. New `Notice::Held` (existing title, new detail); `Damaged(None)` and its text `settings-unreadable` go.
- **Who else touches the file**: only `file::load`, `file::save` (through `Store`) and `file_time`. `remove_temps` touches only `.capturax-*.tmp`; it may run. Log and write probe are other files.
- **Order**: claim the instance before loading, so only the instance retries, reads and sets aside (today a second start can rename a damaged file before it knows it is second). The hand-over's language then needs a read that never renames. Small, recommended; see FR-007.
- **Alternatives rejected**: a list of lock error codes (5 is both ACL and others; misses EIO); reloading when freed (spec: not written in that session).
- **Test**: `file.rs`: a directory at the path (fails to read on both systems) gives `Unreadable`, still there; Windows: `share_mode(0)` held, freed after 300 ms gives `Loaded`; held past the limit gives `Unreadable` and the same bytes; damaged + rename blocked gives `Unreadable`. `store.rs` already has the memory-only test.
- **Files**: `settings/src/file.rs`, `app/src/main.rs`, notices `logic.rs`/`ui.rs`, `app/ui/texts.slint` and catalogs, app-shell `contracts/settings-file.md` rule 5.
- **Marks**: error split source; codes 5/32/33 measured; 2 s and 100 ms assumed (ours).
- **Risk**: a permanently unreadable file delays every start by 2 s.


## R7. PLA-3: Settings save refused

- **Fault real?** Yes. `store.rs:138` clears `dirty` before the write; `write` (`:150`) only logs. Neither the saver nor `flush` (quit, `app.rs:599`; session end, `:376`) tries again.
- **More common than the row says**: `tempfile` 3.27 `src/file/imp/windows.rs` persists with `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`; measured: it fails with error 5 while *any* other handle is open on the target, even one sharing read+write+delete. A plain reader at that instant is enough.
- **Source**: `web/cr_important_file_writer.cc:55` `kReplaceRetries = 5`, `:63` `kReplacePauseInterval = Milliseconds(100)`, `:359`: "gets hit on a regular basis on some systems (https://crbug.com/1099284), so we retry a few times before giving up". Windows only; "In contrast with Windows, we don't retry" elsewhere.
- **Decision**: (1) in `file::save`, on Windows, retry `persist` 5 times, 100 ms apart, with the same temporary file (`PersistError` gives it back). (2) `save` failure returned to `save_if_dirty`, which sets `dirty = true` again and `retry_at = now + 5 s`; the saver waits for the later of the debounce and `retry_at`. `flush` ignores `retry_at`. Log the first failure of a run and the recovery only.
- **Trap**: setting `dirty` back without `retry_at` makes the saver spin, since the debounce has already passed.
- **Differs from Chromium** (2026-12-29): the 5 tries are made on Linux too. The settings crate may have no platform condition
  (`app/tests/platform_boundary.rs`), and there they only add up to 0.5 s to a save that fails.
- **Concurrency**: the 100 ms waits hold only `saving`, not `state`, so `get`/`update` do not block. A change during the write sets `dirty` itself, and the next snapshot has both.
- **Alternatives rejected**: `ReplaceFile` as Chromium (keeps ACLs, but more failure modes, `cr_file_util_win.cc`); giving up after the 5 tries as Chromium (FR-006 asks to keep the change).
- **Test**: `store.rs`, both systems: a non-empty directory at the settings path makes the save fail; remove it: the saver writes by itself, and in a second test `flush` writes at once. Windows, `file.rs`: a reader holds the file 250 ms during `save`; the save succeeds.
- **Files**: `settings/src/file.rs`, `settings/src/store.rs`.
- **Marks**: 5 x 100 ms source; error 5 measured; 5 s assumed (ours).
- **Risk**: quit takes up to 0.5 s more (1 s if the saver is retrying at that moment) while the file is held. A folder gone for good is tried every 5 s.


## R8. PLA-1 / PLA-7: One instance, slow first start

- **PLA-1 real?** Yes, Windows only. `windows/instance.rs:74` accepts only ERROR_PIPE_CONNECTED; `single_instance.rs:136-142` breaks on any error and drops the listener, freeing the name. Measured with the same flags: client writes `show` and closes before `ConnectNamedPipe`: error 232, again 232 without a disconnect; the 5 bytes are still readable, then 109; the answer's write fails 232; after `DisconnectNamedPipe` the next client connects normally. Meanwhile another client gets 231 (busy), which `connect` already waits on.
- **Why serving is late**: name claimed at `main.rs:94`, `serve` at `:272`, after temps, autostart, `Ui::new`, the event loop (its proxy is needed) and notifications.
- **Linux**: no such stop: the bound socket queues the client, `accept` returns it, the answer's write fails and is only logged (read, not run). But any other `accept` error also ends the loop and frees the name.
- **PLA-7, partly wrong in the row**: the answer comes from the listener thread (`main.rs:275-278` posts an event and returns), not from the UI. Once serving, a busy or hung app answers at once (`raised`, though its window may not come). The wait matters only before `serve`. So with 20 s: a first start hung while loading leaves each later start invisible for up to 20 s, then it logs and exits 0; no second app opens.
- **Source**: `web/ms_connectnamedpipe.md:103` "returns ERROR_NO_DATA if the previous client has closed its handle"; `web/go_winio_pipe.go:474` "If the connection was immediately closed by the client, try again." (it makes a new pipe instance; ours reuses one, so a bare `continue` would spin on 232). 20 s: `web/cr_process_singleton_posix.cc:137-139` `kTimeoutInSeconds = 20`; Windows `web/cr_chrome_process_finder.cc:33` `20 * 1000`.
- **Decision**: (1) ERROR_NO_DATA = connected: `accept` returns the `Connection`; the waiting `show` is read and acted on, and its drop disconnects. (2) An `accept` error no longer ends the loop: log once, wait 1 s, go on; the name is released only by `Serving`'s drop. (3) `Client::show(wait)` with `ANSWER_WAIT` = 20 s for the whole exchange; `TIMEOUT` (1 s) stays for `Serving::drop` and the Linux server side. Linux `connect` sets `wait` as its read timeout.
- **Case the source handles and we would not**: Chromium starts itself if the first one dies during the wait (`NotifyOtherProcessWithTimeoutOrCreate`, `:1037`; "The other process is shutting down, it's safe to start a new process"). Ours would exit with nothing open, and 20 s makes it likelier. Recommended: `show` tells "gone" (refused, not found, closed without an answer) from "no answer in time"; on "gone" `main` claims again, once. Needs the claim before the settings are loaded (PLA-2), else they are stale.
- **Alternatives rejected**: serving right after the claim with a queue until the loop exists (answers sooner, but more parts and not needed with the wait); killing the hung app as Chromium does (it may be recording).
- **Test**: `platform/tests/single_instance.rs`: claim; `show(50 ms)` gives none; serve; a new claim is still `Running`, its `show` gives `Raised`, and the callback ran twice. Fails today on Windows. Second: serve starts 1.5 s after a `show(20 s)`: `Raised`; fails today on both. Third: the listener dropped during the wait gives "gone".
- **Files**: `platform/src/single_instance.rs`, `windows/instance.rs`, `linux/instance.rs`, `app/src/main.rs`, app-shell `contracts/single-instance.md` (1 s, one row).
- **Marks**: 232 and readable bytes measured; 20 s source; 1 s pause assumed.
- **Risk**: several clicks during a hang leave several idle processes for up to 20 s each.


## R9. SCR-4: several streams from the Linux portal (FR-008)

- **Fault real?** The code takes the first: `crates/platform/src/linux/screencast.rs:315` `streams.into_iter().next()`. The portal bug behind it is **old and fixed**.
- **Source**:
  - `REF/obs/plugins/linux-pipewire/screencast-portal.c:228-245`: `if (n_streams != 1)`, warns, skips `n_streams - 1`, uses the last: "only the last one is the one we're looking for. This is the only known buggy implementation". OBS also asks `multiple` = FALSE (`:358`). Added 2021-04 (OBS commit 84b42572).
  - KDE's cause and fix, `xdg-desktop-portal-kde` commit a6ac4394 (2022-05-30): "we had a global m_streams that we filled per request and provided at bulk. If we had a running session and in parallel started another one, we'd get both streams." The old code appends each new stream (`NEW/wi-522.cpp:278`, v5.22), so the last is the newest: the one just chosen.
  - By tag: v5.24.5 still returns the global list; v5.24.6 and v5.25.0 return the session's own.
  - The portal's documentation: "The array will contain a single stream if `multiple` was set to 'false'" (`NEW/kdeportal/ScreenCast.xml:246`). The frontend does not enforce it (`NEW/kdeportal/psc.c`, `process_results`).
- **Is "last" right for every desktop?** We send `multiple=false` (`linux/screencast.rs:368`), so a correct portal gives one, and last = first. With several, last is right for the only known cause. For an unknown portal nothing says which is right, first or last.
- **Decision**: take the last, and log a warning with the count when there is more than one. A pure `chosen(streams)` in `crates/platform/src/screencast.rs`.
- **Alternatives rejected**: refusing several streams (loses a capture that works); matching `source_type` or `size` (we do not know what the user picked); dropping the requirement (one line, and Plasma 5.24.0 to 5.24.5 may still be installed).
- **Test that fails without it**: `crates/platform/src/screencast.rs` tests (run on both systems): two streams give the last, one gives it, none gives None. The two-stream answer is modelled on KDE's 5.24.5 code, not recorded from a real portal; say so in the test.
- **Files**: `crates/platform/src/screencast.rs`, `crates/platform/src/linux/screencast.rs`.
- **Claims**: last, **source**; affected versions, **source** (tags read); which distributions still ship them, **assumed**.
- **Risk**: none with one stream. The trigger was a second cast at once, for example a recording and a live from the portal.


## R10. SCR-7: a capture option Windows refuses (FR-009)

- **Fault real?** Yes, by reading. `crates/platform/src/windows/gpu_capture.rs:497` (`SetIsCursorCaptureEnabled(cursor)?`) and `:500` (`SetMinUpdateInterval(..)?`) end `Capture::start`. A window has no other way (`screen_source/io/sessions.rs:42`); a screen goes to desktop duplication, which keeps the full rate. The watcher (`:552`) already only logs a refused cursor.
- **Source**:
  - `REF/sunshine/src/platform/windows/display_wgc.cpp:164-172`: catches it, "Screen capture may be capped to 60fps on this device".
  - `REF/obs/libobs-winrt/winrt-capture.cpp:337-346`: MinUpdateInterval in its own try, `LOG_WARNING`, goes on.
  - `REF/web/webrtc/wgc_capture_session.cc:304`: the cursor call's result is not read; `:346` warns for the interval.
  - **Correction to the comparison**: OBS does *not* tolerate a refused cursor switch at the start. It only checks that the property exists; an error there ends its init. WebRTC and GStreamer (`gstd3d12graphicscapture.cpp:621-623`) do tolerate it.
- **Decision**:
  1. Cursor refused: warn and go on. The watcher starts from "shown", so it tries again at the next change.
  2. Interval refused, a **window**: warn, go on, and say the rate is limited.
  3. Interval refused, a **screen**: stays an error, so the hub opens duplication at the full rate, as today. Going on would lower a 144 Hz screen to about 48. "MUST NOT end the capture" is still met: the user's capture goes on.
  4. Telling it: `GpuCapture` says whether it is limited; the starter in `sessions.rs` calls a new `Feed` method that sends the existing `ScreenEvent::TurnedToWgc` (rename it `Limited`). `Hub::turned_to_wgc` (`services/screens.rs:550`) must set `capped = true` itself: through `Backend::capped` it stays false on 24H2, because `rate_capped()` is false there.
  5. The notice: `panels/source.rs` `tells_cap` leaves a window out when Start came from the panel, as the panel warned. Here it did not, so the callers pass `unseen || !panel's listed.capped`.
- **Found on the way**: on 24H2, a screen whose duplication GStreamer itself turns to WGC is also limited (R21 of direct-link measured 48 of 144) and gets no notice today, for the reason in 4. The same change fixes it.
- **Alternatives rejected**: `rate_capped()` made true for the rest of the run (hides which capture is limited, and the first notice is still missed).
- **Tests that fail without it**: `services/screens.rs`: a fake backend whose `capped` is false, `turned_to_wgc` -> capped. `capture/src/screen.rs`: the `Feed` call sends the event. `recording/logic.rs` and `live/logic.rs`: StartAsked, a window, panel not warned -> notice. In `gpu_capture.rs`, a small helper that takes the option's result, with an error -> goes on. A real refusal cannot be provoked: list it under FR-026.
- **Files**: `platform/src/{capture.rs,windows/gpu_capture.rs}`, `capture/src/screen.rs`, `screen_source/io/sessions.rs`, `screen_source/{io,logic}.rs`, `source_tabs/logic.rs` (rename), `services/screens.rs`, `panels/source.rs`, `recording/logic.rs`, `live/logic.rs`.
- **Claims**: going on without it, **source**. About 60 or fewer a second without the interval, **measured** (direct-link R21: 48 on 144 Hz). That Windows ever refuses, **assumed** (no report found).
- **Risk**: low. More files than the fault deserves because of the notice; without the notice it is one file.


## R11. SCR-6: the pointer in a window capture before 24H2 (FR-010)

- **Fault real?** Yes, by reading. Before 24H2 a window opens `d3d12screencapturesrc` (`sessions.rs:107`) with `show-cursor=true` set once (`crates/capture/src/screen.rs:707`). Our own capture follows the front app every 250 ms (`gpu_capture.rs:494-497`, `:545-556`).
- **Can `show-cursor` change while playing? No, for a window.** The property has no "mutable while playing" flag, and the setter only stores it: `REF/gst/subprojects/gst-plugins-bad/sys/d3d12/gstd3d12screencapturesrc.cpp:526` `priv->show_cursor = g_value_get_boolean (value);`. WGC gets it once, at start (`:1028`); only duplication reads it per frame (`:1318`). `show-border` just below *does* reach the running capture, `show-cursor` does not. Same lines in 1.28.0, 1.28.1 and 1.28.8 (`REF/web/gst128/`); the d3d11 element also only stores it. **Setting the property on focus changes, the obvious fix, would do nothing.**
- **Source of the rule**: `REF/obs/plugins/win-capture/window-capture.c:650-665`, every 0.2 s: `foreground_pid && target_pid && foreground_pid != target_pid` hides it, by process, on every Windows with the switch.
- **Decision**: open windows with **our own capture on every Windows**; screens stay on duplication before 24H2. `Capture::start` already skips MinUpdateInterval when it is absent (`gpu_capture.rs:498` `if full_rate()`). In `sessions.rs`, the choice becomes a pure function: own capture when `full_rate` or the source is a window. The limit of about 60 and its notice stay (`capped` is unchanged).
- **Comes with it**: capture on the encoder's card and the HDR conversion for windows before 24H2 too; README line 174 ("windows come out too bright") needs the change.
- **Not covered**: before Windows 10 2004 the switch does not exist (Microsoft: `IsCursorCaptureEnabled` "introduced in 10.0.19041.0"). With SCR-7 the capture goes on and the pointer always shows, as in OBS. "Every supported Windows" must read "from Windows 10 2004". **SCR-7 must come first.**
- **Alternatives rejected**: reopening the session at each focus change (a gap each time); the element to READY and back (same gap); `show-cursor=false` always (the pointer never shows); a patched GStreamer (direct-link R21 rejected it).
- **Test that fails without it**: `sessions.rs`: (not full rate, window) -> own capture; (not full rate, screen) -> duplication. By hand on this PC: `crates/platform/examples/full_rate.rs` with a switch that skips the interval, a window with another in front (foreground test: warn first). A real older Windows: FR-026.
- **Files**: `screen_source/io/sessions.rs`, `capture/src/screen.rs` (header; `ScreenSource::Window` stays for `record/examples/screen_record.rs`), `platform/examples/full_rate.rs`, README.
- **Claims**: the rule and the setter, **source**. 250 ms, existing (OBS 0.2 s). `CreateFreeThreaded` from 10.0.17763, **source** (Microsoft). Our capture works on Windows 10 and 11 23H2, **assumed**: if false, windows cannot be recorded there at all, worse than today. Guard, if wanted: GStreamer's way as a window's second way when ours fails to start (the hub's `lost` and `other_way` would allow it for windows).
- **Risk**: medium, the highest here: it changes the main path of an untested system to fix a pointer. I recommend the guard.


## R12. CAP-3: the frame taken before the wait, in Lowest latency (FR-011)

- **Fault real?** The order is real: the frame is taken at `app/src/render/mod.rs:834`, uploaded at `:891`, and `gpu.rs:655` then acquires, with frame latency 1 (`gpu.rs:315`). Its size is a prediction until measured.
- **Source**:
  - `REF/web/cap/ms-waitable.md:17`: "wait until the system is ready to accept a new frame, then render the frame based on current data".
  - `REF/obs/libobs/obs-display.c:184` asks `gs_is_present_ready()` first (a wait of 0, `d3d11-subsystem.cpp:2399`) and skips the draw if not.
  - wgpu 30: "DX12 + Mailbox: Limits framerate to `desired_maximum_frame_latency * Monitor Hz`" (`wgpu-types-surface.rs:962`); the wait is inside acquire (`wgpu-hal-dx12-mod.rs:1737`) and is the default (`wgpu-types-30.0.1/src/backend.rs:867`).
- **When it matters**: only when a present is still queued, so a source at or above the monitor's rate. At 120 on 60, the frame is taken just after one refresh and presented after the next: about 16.7 ms older than needed. 60.00 on 59.94 drifts into the same state and stays there. 59.94 on 60, or 60 on 144: the queue is empty, no wait, no change.
- **Could acquiring first hurt a faster monitor?** Not if the acquire still happens **only once a frame or a UI change is ready**, never in advance: it then returns at once and only the order of upload and acquire swaps. Two traps:
  - An image acquired and not presented uses up the wait's signal, so the next acquire can block up to 1 s (assumed from the timeout, `FRAME_TIMEOUT_MS`, `wgpu-core-30.0.1/src/present.rs:32`). So: read the scene, resize, acquire, take the newest frame, then always present with that same scene. No return to the "hidden/held" checks in between.
  - `render()` drops an acquired image whose size differs (`gpu.rs` `acquired.filter`), hence the resize before.
- **Decision**: measure, then build only if SC-006 is met. The change: in Lowest latency, the locked block decides `present` without taking the frame; after the acquire, a second short lock takes it. Follow the monitor is untouched.
- **Alternatives rejected**: checking for a newer frame after the acquire and uploading twice (double copy, at 4K the larger cost); OBS's skip (a skipped present here would lose the frame until the next one); acquiring right after each present (holds an image while idle, the trap above).
- **Measurement** (`--stats`, no new code):
  1. Windows, the AOC at 60 Hz, the setting Lowest latency (daily use is Follow the monitor: restore it after), a normal window fully on that monitor.
  2. `capturax --test-video 1920x1080@120 --windowed --stats`, 70 s, first 10 s dropped. Check `recv` about 120, `pres` about 60, `mode=mailbox` in `[present]`.
  3. Read per second **`ready_ms` median** (frame ready -> present returned, `stats.rs`): the age of the frame shown, without the capture's estimate. Also `pres`, `repl`, `gap_ms`. `repl` about 60 is normal here.
  4. First on today's build: a median near 17 to 25 ms proves the fault; near 1 ms means it does not exist, and FR-011 is dropped before any code.
  5. Then old/new/old/new. Kept if the median of the medians falls by 1 ms or more, with `pres` and the longest `gap_ms` no worse.
  6. Controls, within 1 ms: 60 fps on 60 Hz (3 minutes, for the drift), 60 fps on 144 Hz, the card at 1080p60, a recording under way. The same pair on CachyOS (120 Hz set to 60).
  - Changes the monitor's mode and opens a window: a foreground test, ask first.
- **Test that fails without it**: the loop needs a GPU; put the second take in a small `Inbox` function and test that a frame sent after the decision is the one taken and the older counts in `repl`. The rest is the measurement.
- **Files**: `app/src/render/{mod,gpu}.rs`.
- **Claims**: order and wait, **source**. About 16.7 ms at 120 on 60, **assumed** (reasoned). Vulkan Mailbox on Linux not blocking, so no gain there, **assumed**.
- **Risk**: medium; it is the preview's hot path (constitution I), hence measured first.

## R13. AUD-3: capture times wrong but not flagged

- **Fault real?** Yes, and worse than "shifted". `crates/platform/src/windows/audio/packet.rs` `packet_time` takes any device time `<= now`. That time goes `stream.rs` `capture` → `Feed`/`CaptureFeed` → `Taps::push` → follower → `Track`. The track already holds silence up to 200 ms behind now, so a block whose time is more than about 200 ms old is **cut whole**: the input is silent in the file and in the live. Under 200 ms it is shifted. The preview's own sound does not use the time (`app/src/services/audio.rs` `on_input`). Future times are already replaced.
- **Source**: Chromium `ref/web/cr_wasapi_in.cc:79` `kMaxAbsTimeDiffBeforeSwithingToFakeTimestamps = base::Milliseconds(500)`. Decided **once, on the stream's first packet**, kept for its life: `:1448` `if (!use_fake_audio_capture_timestamps_.has_value())`, `:1452` `if (delta_time.magnitude() > ...)`, then `:1530` `capture_time = base::TimeTicks::Now();`. OBS `win-wasapi.cpp:1086` ignores device times of inputs by default (`:1403` `OPT_USE_DEVICE_TIMING, false`) and takes the packet's length off the arrival, as ours does.
- **Decision**: `Packets` gets `arrival: Option<bool>`, set by the first packet with a usable time (not flagged, not 0): older than the limit → every packet of this stream takes its arrival; logged once. A reopened stream makes a new `Packets`, so it decides again. Split `time` so the judgement takes `device: Option<Instant>` and `now` (testable).
- **Alternatives rejected**: judging each packet: near the limit it would jump between two clocks, and one packet read after the PC slept is old but right. Arrival for all (OBS): loses the device's steadier times. Chromium's `+1 us` to stay monotonic: our follower already orders and smooths.
- **Test that fails without the fix**: `packet.rs`: first packet 2 s old, unflagged → arrival, and so for later packets, even one 30 ms old; first packet 30 ms old → a later 2 s one keeps the device's time; a flagged first packet decides nothing. Invented times, no real device known.
- **Files**: `crates/platform/src/windows/audio/packet.rs` only. `loopback.rs` uses the same type and gets it too, as in Chromium (one class for both).
- **Marks**: 500 ms: source. The 200 ms cut: source (our code), not measured. That such devices exist: source only through Chromium's comment (crbug 1439283, not opened).
- **Chosen** (maintainer, 2026-12-29): the limit is 200 ms, ours, from `SILENCE_LAG`. With Chromium's 500 ms a device wrong by 200 to 500 ms
  would stay silent, because our track, unlike Chromium, cuts past 200 ms. Cost: a device that truly delivers over 200 ms late is recorded late by
  that much instead of not at all.
- **Risk**: a clock that goes wrong later in the stream is not caught (nor in Chromium). Linux: `captured()` in `pipewire.rs` (`now` minus the stream's delay) has no such check; no source reports the fault there.


## R14. AUD-8: virtual and duplex PipeWire inputs

- **Fault real?** Yes. `pipewire.rs` `State::global`: `Some("Audio/Source") => Flow::Input, Some("Audio/Sink") => Flow::Output, _ => return`. No other path lists them.
- **Source, and a correction to the comparison's row**: obs-pipewire-audio-capture lists `Audio/Source` and `Audio/Source/Virtual` as **inputs**, but `Audio/Duplex` only among **outputs** (`ref/obspwaudio/src/pipewire-audio-capture-device.c:263-266`), captured with `stream.capture.sink`. The source for duplex as an input is PipeWire's own PulseAudio server: `ref/pipewire/src/modules/module-protocol-pulse/manager.c:607-609`, source = `"Audio/Source"`, `"Audio/Duplex"`, `"Audio/Source/Virtual"`.
- **A duplex by name would record the wrong device**: ours targets by `node.name`. WirePlumber 0.5.8 counts Duplex as `"input"` (`new/wp058/src/scripts/lib/common-utils.lua:25-29`) and its name search wants the opposite direction (`linking/find-defined-target.lua:85-87` `target_props ["item.node.direction"] == cutils.getTargetDirection (si_props)`): no match, so it falls back to the **default input**. A numeric target has no such test (`om:lookup { ... target_key, "=", target_value }`, then `canLink`, which takes an "input" node with monitor ports, on by default). OBS targets by serial: `pipewire-audio.c:313` `PW_KEY_TARGET_OBJECT, "%u", target_serial`. Virtual sources count as `"output"`, so the name works for them.
- **Decision**: a pure `flow_of(media_class) -> Option<Flow>`: `Audio/Source`, `Audio/Source/Virtual`, `Audio/Duplex` → Input; `Audio/Sink` → Output; anything else none. `Node` keeps `serial` (global's `object.serial`) and whether it is duplex; `Sessions::stream` targets a duplex by serial, all others by name as today. The endpoint's id stays `node.name` (serials change at each restart). Name, numbering, pairing (`link` None without a device) and defaults: unchanged.
- **Monitors cannot leak in**: a sink's monitor is ports of the sink's node (`port.monitor`), not a node; "Monitor of ..." entries are made up by the Pulse server (`manager.c` `update_stream_props`). Our own sinks (`capturax.system.*`) are `Audio/Sink`, caught before. Exact matching keeps Bluetooth's `Audio/Source/Internal` out (`spa/plugins/bluez5/media-source.c:1315`). A duplex null sink gives what programs play into it: that is its purpose.
- **Alternatives rejected**: `starts_with("Audio/Source")`: lets Internal in. Serial for every node: changes working inputs. `stream.capture.sink` for duplex: on WirePlumber's current branch it asks for the sink side, so a real duplex would give its playback's monitor. `node.dont-fallback`: errors on a node WirePlumber has not seen yet.
- **Test that fails without the fix**: unit test of `flow_of`, with Internal, `Stream/*`, `Video/Source` as none. `crates/platform/tests/pipewire_connection.rs`: nodes with `media.class=Audio/Source/Virtual` and `Audio/Duplex` are `Added` as `Flow::Input`. The link needs WirePlumber, absent in the CI: Linux PC, one null node of each class with a tone, **with another default input**, checking it is that tone.
- **Files**: `crates/platform/src/linux/pipewire.rs`, that test.
- **Marks**: classes, name/serial: source (WirePlumber 0.5.8 `ac69acb3`, current `170695df`). Which version the Linux PC runs, and that a duplex links by serial there: assumed; must be measured. That noise-suppression programs use `Audio/Source/Virtual`: assumed (PipeWire's own example uses it, `pipewire.conf.in:329`).
- **Choice**: a duplex is also an output for the Pulse server; ours would list it only as an input. Recommended: as is (FR-013 is about inputs).
- **Risk**: `NoSound` is false on a system with only a virtual input: correct.


## R15. AUD-9: exclusive mode refused for any reason

- **Fault real?** Yes. `crates/platform/src/windows/audio/stream.rs` `Stream::start` falls back only on `InUse | Format`. Others end it: `Failed` from `Initialize`, `GetDevicePeriod`, `GetBufferSize`, `SetEventHandle`, "the device refused every exclusive period". Also **after** `open_exclusive`: `GetService`, the first silent period and `Start` have no fallback at all. On a first open `Failed` is not tried again (`preview_audio/logic/controller.rs` `reconnects`), so there is no sound until the user acts.
- **Source**: GStreamer `ref/gst/subprojects/gst-plugins-bad/sys/wasapi2/gstwasapi2rbuf.cpp:698` `if (FAILED (hr)) { ctx->is_exclusive = false; ctx->client = nullptr; ...` then a new `Activate` and the shared path, for any code. It does not cover its later `GetService`/`Start`. It frees the client first.
- **Decision**: one small generic function, `exclusive_or_shared(exclusive, shared) -> Result<(T, StreamMode)>`: any error of the exclusive attempt but `Gone` opens shared (`SharedAfterInUse`, the existing notice); when shared fails too, shared's error is reported. The exclusive attempt includes service, first period and `Start`, and is dropped whole before the shared one, or the device would still be held.
- **What must not fall back: `Gone`** (`AUDCLNT_E_DEVICE_INVALIDATED`, `NOT_FOUND`). `refused` then makes it `Gone`, `InUse` or, after a cut, `Reset`, and the tries reopen it **in exclusive mode** (reliability R3). Falling back there could leave it shared until the next open.
  - `Blocked` (privacy): shared is refused the same way and reports the same error; no special case.
  - Service stopped, resources invalidated: shared fails the same and the tries go on. If the service returns between the two attempts, it plays shared with the notice until the next open: accepted.
  - A stream that ran and then stalled or was cut is not a refusal: unchanged.
- **Alternatives rejected**: a list of codes to accept (drivers differ: the comment in `open_exclusive` says so). Trying shared for `Gone` too (GStreamer): it has no reopening of its own to protect.
- **Test that fails without the fix**: `stream.rs`, with closures: each of `Failed(..)`, `InUse`, `Format`, `Blocked` → shared called once, mode `SharedAfterInUse`; `Gone` → shared not called; both fail → shared's error; the exclusive value is dropped before shared starts. Codes through `error()`: `AUDCLNT_E_INVALID_DEVICE_PERIOD`, `AUDCLNT_E_ENDPOINT_CREATE_FAILED`, `E_INVALIDARG`.
- **Files**: `crates/platform/src/windows/audio/stream.rs`; the doc of `StreamMode::SharedAfterInUse` in `crates/platform/src/audio.rs` ("in use, or no format").
- **Marks**: GStreamer's rule and Microsoft's codes: source (`ref/web/ms_audioclient_initialize.md`). That releasing an exclusive client frees the device at once: assumed (GStreamer relies on it). No device refusing so is at hand: simulated only.
- **Note on text**: the notice reads "Device in use / name / Exclusive mode unavailable"; its title will be wrong for the new reasons. FR-014 asks for the existing notice, so it stays unless the maintainer wants another title.
- **Risk**: a passing exclusive error now costs exclusive mode until the next open (the 5-minute quiet reopen asks for it again on the output).


## R16. FR-015: a program's file on Linux without the portal's dialog

- **Fault real?** Yes, twice. `crates/platform/src/linux/files.rs` `pick_executable`: (1) no portal → returns false, `app/src/services/apps.rs` `browse` only stores it: the button does nothing. (2) `portal_present` looks at the bus name only; a portal **without a file backend** (or answering 2) makes `choose` fail, which becomes `None`, taken for a cancel. `ask_folder` handles both.
- **Source**: Chromium `new/cr_dialog_portal.cc:210` `if (version < kXdgPortalRequiredVersion || ...) ShowFallbackDialog()`, and `:497` for any failed request that is not the user's cancel. SDL `new/SDL_zenitydialog.c`: a file is `zenity --file-selection` with **no** `--directory`, and `--filename` only `if (args->filename && *args->filename)`. Chromium's KDE dialog (tag 130.0.6723.58, `new/cr_dialog_kde.cc:417,485`; gone from its main branch): `"--getopenfilename"`, with `// The path should never be empty. If it is, set it to PWD.` and `"."`. The portal's `OpenFile` picks files in every version; only `directory` needs 3.
- **Decision**: one `ask(owner, Pick, programs)` for both, `Pick::Folder(start) | Pick::File`. File: portal without the version check and without `directory`/`current_folder` (as today); else `zenity --file-selection`; else `kdialog --getopenfilename .`. `run_dialog`, exit codes and environment are shared. `FolderAnswer` is renamed `PathAnswer { Path, Cancelled, NoPicker }`; `pick_executable` returns nothing and always answers through `done`; `portal_present` goes.
  - App: `AudioUi::Picked(PathAnswer)`; `NoPicker` → `DialogClosed` and a new `Command::ShowPickerMissing` in recording and live. `AudioSheet` shows "No file picker on this desktop" (`Theme.c.warn`, `Theme.text-m`, as `settings-panel.slint:736`), cleared at the next **Browse…** and when the sheet closes. The path field beside it still works.
- **Alternatives rejected**: a separate copy of the fallback for files. A filter for executables: they have no extension. A start folder such as `/usr/bin`: not what the portal path does.
- **Test that fails without the fix**: `linux/files.rs`, with the existing stand-in programs and bus: no portal, no backend, answer 2 → zenity's file with exactly `zenity --file-selection`; zenity missing → `kdialog --getopenfilename .`; cancel opens no other; none → `NoPicker`; a version 1 portal is used for a file. The stand-in portal reads `options["directory"]` and must accept its absence. App: `Picked(NoPicker)` gives `ShowPickerMissing` in both panels' logic tests.
- **Files**: `crates/platform/src/{files,lib}.rs`, `linux/files.rs`, `windows/files.rs`; `app/src/services/apps.rs`, `app/src/panels/audio.rs`, `features/{recording,live}/{logic,io}.rs` and `logic/panel.rs`, `features/settings_panel/{logic,io}.rs` (rename); `audio-sheets.slint`, `record-panel.slint`, `stream-panel.slint`, `capturax.po`.
- **Marks**: arguments and exit codes: source. That `.` is a sensible start when launched from a menu (the home folder): assumed. zenity and kdialog for a file on a real desktop: to be seen on the Linux PC (KDE).
- **Risk**: kdialog returns an address for a remote file; `run_dialog` already takes it as a cancel.

## R17. REC-7: Raw pictures waiting for the encoder

- **Fault real?** Yes, as computed. `record/src/pipeline.rs:771-787` `source()`: `max-bytes` 0, `max-buffers` 0, `max-time` 1 s, leaky downstream, the same for file and live, video and audio.
- **Every place raw pictures wait**: (a) this video `appsrc`: the only unbounded one; conversion and encoder run on its thread. (b) The tap's queue, by buffers (`capture/src/tap.rs:241-245`): 2 for a live, 100 ms for a file (`sources.rs:449`, 6 at 60 fps, max 32); near empty, since the feeder's push never blocks. (c) Feeder: `last` and `held`, 2 references. (d) Inside the encoder: x264's lookahead (measured with plain `x264enc speed-preset=veryfast`: 65 pictures in before the first out); not the app's settings, and not reachable from here. The `queue`s at `:1354-1356` are audio, `:1628` encoded.
- **Memory**: devices are system memory; Windows screens NV12 D3D12; Linux screens NV12 system. `max-bytes` counts all correctly: `gstapputils.c` uses `gst_buffer_get_size`, and `gstd3d12memory.cpp:1649-1680` gives each memory its `GetCopyableFootprints` size. No D3D11 memory enters this queue (only after it, for AMD).
- **Source**: OBS holds 6 by default (`obs/libobs/obs.c:43`), `MAX_CACHE_SIZE 16` (`media-io/video-io.c:35`), 10 textures (`obs-internal.h:52`). 16 NV12 4K pictures = 199 MB, so 200 MB is OBS's maximum at 4K; 0.25 s at 60 fps = 15 pictures, inside OBS's 6-16.
- **Decision**: the video input gets its own limits from the plan. File: 1 s and 200 MB. Live: 0.25 s and 200 MB. Audio unchanged (1 s). `gst_queue_status_info_is_full` tests `>=` *before* the push, so one more always fits: set `max-bytes = max(1, 200_000_000 - picture)` and, live, `max-time = 250 ms - 1/fps`. **0 means unlimited**, hence the `max(1, ..)`.
- **Effect on a file** (computed): 1080p60 NV12 62 pictures fit, so 1 s as today; 1080p60 YUY2 0.8 s; 1440p60 NV12 0.6 s; 4K60 NV12 16 pictures, 0.27 s; 4K60 YUY2 0.2 s; 4K120 NV12 0.13 s. The spec's "about a quarter of a second at 4K" holds only for NV12 at 60.
- **Two catches**: a repeated picture shares its memory but counts again (safe side: we drop earlier than needed). And the first frame fills every slot from zero (`feeder.rs:242-250`): if it comes later than the limit, the oldest repeats drop, the video starts after zero, and they count as lost. In a live a first frame 0.8 s late gives 33 lost of 600 = 5.5 %, over the 5 % of `overload.rs`: a false "encoder overloaded". Today the same needs over 1.5 s. How late the first frame comes was not measured: check it first; if over 0.25 s occurs, leave the first fill out of the lost count.
- **Encoder start**: measured at 4K60 system memory, `nvh264enc` and `mfh264enc` had 4 pictures in before the first out, so their start fits. With the app's own settings: assumed.
- **Alternatives rejected**: a limit in pictures (same double count, and needs the size anyway); one limit for both (0.25 s would lose pictures at 1080p that wait today).
- **Test**: unit test of the limits function (sizes above, never 0); `record/tests/pipeline.rs`: the video input before a slow element, 4K pictures pushed: `current-level-bytes` never reaches 200 MB, and a live's `current-level-time` never passes 250 ms.
- **Files**: `record/src/pipeline.rs` (`source`, `system_input`, `d3d12_input`; `wait_when_full` must also clear `max-bytes`, or simulated tests change).
- **Marks**: byte count source; 200 MB and 0.25 s ours, consistent with OBS; tables computed.
- **Risk**: at 4K a stall over 0.27 s now loses pictures. SC-004's comparison decides.


## R18. REC-10: Partial copy left by a crash

- **Fault real?** Yes in the default folders. `pipeline.rs:1530` `.<name>.part`, for example `.CapturaX 2026-12-01 15-33-08 (2).mp4.part`, deleted only by the copy's own thread. No crash recovery exists: a crashed recording stays a fragmented MP4 and is not copied later.
- **A worse fault found beside it**: `screenshot/io.rs:146-165` `remove_stale_parts` deletes *any* `.CapturaX *.part` older than 60 s in the screenshots folder. If the user set the same folder for both, it takes the recording's part files too, **also one being written**. Measured on Windows: GStreamer's `filesink` lets another process delete its open file, and the folder entry's time (what `DirEntry::metadata` reads) stays old while the file grows; read through a handle it was 0.0 s old. The recording is safe (the final rename fails, "not copied"), but the plain copy is lost. Not run in the app.
- **Source**: OBS has no second file (`obs/plugins/obs-outputs/mp4-mux.c:3007` "Overwrite file header"). Our own rule for screenshots is the model.
- **Decision**: `clean_parts(folder)` in `record`: delete a regular file whose name is exactly ours (`CapturaX YYYY-MM-DD HH-MM-SS[ (n)].mp4` between `.` and `.part`), whose recording exists beside it, and whose time from `std::fs::metadata(path)` (never `DirEntry`) is over 60 s old. A copy writes all the time, so one rule covers this app, another CapturaX and both systems. Without its recording the part is kept: it may be the only copy left.
- **When and where**: the recording folder in the settings, on a short thread: at start after the instance claim (scenario 4), and at each recording Start (a part younger than 60 s at the first start goes then). Folders used before are not searched.
- **Screenshot cleanup**: only `.png.part`, and `fs::metadata` too.
- **Alternatives rejected**: a try to open it without sharing writes (measured: 32 while written, opens once the writer died; exact, but Windows only); deleting at once with no age (Linux and Windows both allow deleting an open file).
- **Test**: `record`: old part with its recording goes, recording's bytes unchanged; kept: fresh, without recording, other name, a folder with that name. `screenshot/io.rs`: an old `.mp4.part` stays when a screenshot is written (fails today).
- **Files**: `record/src/pipeline.rs`, `record/src/name.rs`, `recording/io.rs`, `app/src/main.rs`, `screenshot/io.rs`.
- **Marks**: Windows deletion and times measured; 60 s from the screenshots' rule, for copies assumed; Linux file times during a write assumed.
- **Risk**: a copy stalled for over 60 s (a slow network folder, the PC asleep) could be taken by another CapturaX; the recording stays.


## R19. LIV-6: SSDP search, whom it asks

- **Fault real? Yes as a difference [S]; no such router or network at hand.** `crates/live/src/upnp.rs:160-165` sends to `ssdp` (multicast) only, twice. The gateway is
  already there: `discover(local, gateway, wait)`, from `platform::net::default_gateway()` (the default route, both systems), through `router.rs:93` (live) and `router.rs:143`
  (Access before a live). Today it only ranks the answers (`upnp.rs:196`).
- **Source [S]:** `ref/web/tailscale/portmapper.go:1023-1029` "we send the unicast query first, to teach the firewall to expect a unicast response from the router, and then
  send our multicast query"; sent at 1052-1054. UDA 1.1, `ref/web/upnp-arch11.txt:761` "devices MUST listen to incoming unicast search messages on port 1900". UPnP 1.0 has no such rule, so multicast
  stays. miniupnpc and libtorrent send multicast only.
- **Decision:** in `search_routers`, each of the two rounds sends both `GATEWAYS` searches to `(gateway, ssdp.port())` first, then to `ssdp`. Same socket, same text, same 2 s.
  - Only when the gateway passes the rule of `target()` (private, link-local, loopback): a PC directly on the internet has a public gateway (constitution V).
  - A failed send no longer ends the search while another one went out: today `send()?` gives up on the first error, for example with no multicast route.
  - Same text, so HOST stays `239.255.255.250:1900` and MX stays. The standard wants HOST with the device's address and shows no MX (1614-1646), but Tailscale sends
    exactly the multicast text to the gateway (1336-1340), and miniupnpd built strict drops a search with no MX: `new/minissdp.c:1153-1155` "ignoring SSDP packet missing MX: header".
- **Do NOT require the reply to come from the asked address.** Both searches share a socket and any LAN router may answer the multicast one. Tailscale accepts and only logs a different sender
  ("UPnP discovery response from %v, but gateway IP is %v", issue 5502) and another port (issue 7377). The guards we have are enough: the ST must be a gateway's, the description's address
  must be local (`target`), and "is the gateway" is read from the address the description is fetched from, not from what the reply says.
- **Alternatives rejected:** a second, connected socket for the gateway (loses replies from another address or port); `ssdp:all` to the gateway as Tailscale (our parser wants a gateway ST; Tailscale's own
  issue 3557: some devices answer it with the wrong service); SEARCHPORT (needs an announcement heard before).
- **Test that fails without the fix:** `crates/live/tests/upnp.rs`: `ssdp` = a silent socket at 127.0.0.1:P, the gateway 127.0.0.2:P answers: found. Plus: gateway asked first; none sent to a
  public gateway (pure check of the target list). `the_search_goes_out_twice` uses gateway None and stays valid.
- **Files:** `crates/live/src/upnp.rs`, `crates/live/tests/upnp.rs`.
- **Constants:** port 1900 **[S]**; 300 ms and 2 s unchanged. That home routers answer it: **[S]** as Tailscale's own remark ("Empirically, many home routers also respond"), **[A]** for the maintainer's router
  (can be measured with one search to it).
- **Risk:** low. Nobody at the gateway's port: Windows reports ConnectionReset on the read, already ignored (`upnp.rs:234`).


## R20. LIV-7: Renewing an IPv6 pinhole

- **Fault real? Yes [S]; not seen on a router.** `app/src/features/live/router.rs:499-507`: only 704 makes a new one; any other refusal becomes the result and the same id is asked again each 60 s. The existing test
  `a_renewal_that_fails_is_told_only_when_the_router_answers` fixes that behavior with 606 (`renew 1` twice), so it must change.
- **Codes [S]:** WANIPv6FirewallControl:1, `ref/web/igd-ip6.txt:941-957`: UpdatePinhole gives 606 not authorized, 702 FirewallDisabled, 703 InboundPinholeNotAllowed, 704 NoSuchEntry. Common ones, `upnp-arch11.txt:4361-4372`:
  401 no such action, 402 arguments, 501 failed, 602 optional action not implemented. miniupnpd, `ref/web/miniupnpd-upnpsoap.c`: 606 when the id is another address's (`PinholeVerification`), 704, 501, 402, and 702 or 703 first.
- **AddPinhole is made for this [S]:** `igd-ip6.txt:846-848` "the device MUST extend the existing pinhole's lease time and return the UniqueID of the existing pinhole"; miniupnpd does it (`new/upnppinhole.c:655-665`). Sunshine always adds.
- **Decision:** when `renew` fails with anything but `NoAnswer`, call `add_pinhole` in the same step (`Network` too: a router without the action may give a bare HTTP 404 or 500, which `accepted` reads as `Network`,
  `upnp.rs:772-779`; adding again is harmless). Then:
  - 704: the old one is gone: `Closed` before adding, as today.
  - Added with the **same id** on the same router: it is the old one, extended. Keep it, send nothing, **never delete it**.
  - Added with **another id**: hold the new one. Old one: after 606 it belongs to somebody else: only `Closed` (forgotten). After any other code: into `self.left`, which already is closed at the port's renewal and at the
    end, and stays recorded for the next start. That is "still close what it opened".
  - Not added: the old one stays held and is closed at the end; the state is told by the add's error, tried again in 60 s, as today.
  - The router asked: `self.router`; with none now, keep the old one and try again.
- **Alternatives rejected:** deleting the old one before adding (closes a working opening if the add then fails, and after 606 asks for another PC's); always adding and never updating, as Sunshine (changes the path that works); a list
  of codes (FR-020 says "any reason").
- **Test that fails without the fix:** `router.rs` tests, `Fake` gains "add gives the same id": 606 then a new id 2, `close 1` never asked; 501 and 602 with a new id: `close 1` and `close 2` asked, nothing left; 501 with the same
  id: one `close`, at the end; add refused too: `renew 1` again 60 s later and closed at the end. Plus `crates/live/tests/upnp.rs`: UpdatePinhole with HTTP 404 gives `Network`. The fault texts are invented from the standard and must say so.
- **Files:** `app/src/features/live/router.rs`, `crates/live/tests/upnp.rs`.
- **Risk:** a router that gives a new id without checking owners could have given our old id to another PC; closing it would close theirs. Needs a restart and an answer that is neither 704 nor 606: **[A]** rare.
- **Seen beside it, not in the spec:** (1) a router that restarts with another control address (some TP-Link paths look random: `/ipc1677027382214178` in our test data) is never searched again in that live: `router` stays set and
  every call fails, for the port as well. (2) A recorded pinhole that the router answers with 606 is never forgotten: 5 tries at every start, though pinholes end by themselves within a day (`igd-ip6.txt:448-450`).
- **Both taken in** (maintainer, 2026-12-29; FR-020):
  - (1) When two asks in a row, port or pinhole, end in `NoAnswer` or `Network`, the router is searched again, at most once each 60 s. Nothing found, or the same address: all stays as it is.
    Another router found while the gateway is away (neither at the same IP nor the gateway) changes nothing either (added in the implementation: it would keep the live on the
    wrong router after the gateway is back).
    Another address: `self.router` changes, the openings are asked for there in the same step, and the old ones go to `self.left`, so they stay recorded. Two asks: **[A]**, so that one lost answer does not search.
    What a real router does at such a restart: **[A]**, no router at hand; the test data is invented and says so.
  - (2) In `clean_up`, a **pinhole** answered with 606 or 704 is told `Closed`. A **port** answered with 606 stays: there the code only says that the action is not authorized.
  - **Tests:** `router.rs`: a `Fake` that stops answering while `find` gives another address: found, both opened again; one lost answer: no search; the same address: nothing changes. A saved pinhole with 606: one try, `Closed`; a port with 606: kept.


## R21. LIV-19: STUN request and retransmission

- **Fault real? Partly [S].** `crates/live/src/stun.rs:24-36,40-69`: one datagram and 1 s for each of two servers. **One** lost message already leads to the second server today, so FR-021's "one lost message" fails only when the
  second server is also lost, slower than 1 s, blocked or without DNS. Repeating is still right, at little cost.
- **Source [S]:** RFC 8489 §6.2.1, `ref/web/rfc/rfc8489.txt:692-725` "starting with an interval of RTO [...] doubling after each retransmission"; "a value of 500 ms is RECOMMENDED"; "Rc [...] default of 7"; "Rm [...] default of 16"; full schedule
  ends at 39.5 s; "also considered failed if there has been a hard ICMP error". WebRTC: 250 ms, doubling, cap 8 s, 9 sends (`new/d_stun_request2.cc:43-54`), the same message and id. pion: 300 ms, growing in steps, not doubling, 7 repeats
  (`ref/web/pion-stun-client.go:131-133,279-281`), the same bytes. Tailscale gives all its STUN 3 s: `new/netcheck.go:66` "stunProbeTimeout = 3 * time.Second".
- **Decision:** `RTO` 500 ms; each server is sent the same 20 bytes at 0 and 500 ms, and waited for until 1500 ms (`WAIT` 1 s → 1.5 s). Two servers: **3 s at most, today 2 s**, DNS apart. Two sends to a server only when it is silent; the second server only
  when the first gives nothing, as today, so constitution V holds.
  - 500 ms and doubling **[S]**. Two sends and 1.5 s are ours **[A]**: the RFC's 39.5 s is for a caller with nothing else to do; here the Link row shows no address while the lookup runs (`access/logic.rs`, `link_row` `pending`). After the last send there is 1 s, as today.
  - Same transaction id, so an answer to either send is accepted, however late, until the server's time ends. After it, the socket is closed and the answer is lost.
  - In the loop: read until min(next send, end); a timeout before the end sends again; `Interrupted` goes on; a failed repeat is only logged; other errors (Windows' ConnectionReset is the ICMP one) end this server, as the RFC says.
- **Alternatives rejected:** Rc 7 and Rm 16 (39.5 s for each server); three sends, 0, 500 and 1500 ms with an end at 2.5 s (5 s with UDP blocked, for a third loss in a row); both servers at once (sends to the second always: changes what is sent);
  one socket for both to take the first's late answer (more state for a rare gain).
- **Test that fails without the fix:** `stun.rs` tests: a fake server that drops the first datagram and answers the second, checking both are byte-equal; one that answers the first only after 700 ms (accepted); a silent one gets exactly 2 sends. The existing
  silent-server test passes 200 ms, before the repeat, and stays valid.
- **Files:** `crates/live/src/stun.rs` only.
- **Risk:** where UDP is blocked, "address unknown" shows up to 1 s later. A socket's read time on Windows may run late by some ms: only delays the repeat **[A]**.

## R22. PLA-8: Linux clipboard at exit

- **Fault real?** Yes by reading. `platform/src/clipboard.rs:33-37` detaches the thread; `main.rs:27` ends with `process::exit`. The app has **two** clipboards: the screenshots' (`screenshot/io.rs:273`, owned by its worker) and the link's (`access/io.rs:66`, dropped with `App` when `start()` returns). Neither is waited for.
- **X11, arboard 3.7.0** `platform/linux/x11.rs:1105-1135`: only the *last* `Clipboard` in the process hands over (`strong_count == MIN_OWNERS`), through `SAVE_TARGETS`, waiting at most 100 ms (`:790`), then joins its thread. So both must be dropped and waited for.
- **Wayland** `wayland.rs`: `struct Clipboard {}` with no `Drop`: **dropping hands over nothing**. `wl-clipboard-rs` 0.9.5 (`copy.rs:1050`) serves from a detached thread that dies with the process. There is no hand-over request there: a manager keeps the content only by reading it while we live, right after the copy. FR-022 on Wayland can only mean "stay alive long enough to be read".
- **Source**: `arboard/src/lib.rs:39` "all `Clipboard`s must be 'dropped' before the program exits ... (for example, `winit`)".
- **Decision**: a process-wide count of live clipboard threads with a condvar in `platform`; `platform::finish_clipboards(1 s)` waits for zero, called in `run()` after `start()` returned, when both owners are dropped. On Linux the thread, once its queue closes, first waits until 500 ms after its last copy (nothing if older), then drops arboard's object. The usual quit adds nothing on Wayland and at most about 100 ms on X11.
- **Alternatives rejected**: joining in `Clipboard::drop` (no limit; blocks the event loop); arboard's `wait_until` (ignored on Wayland, `wayland.rs` `options`); one shared clipboard (larger change).
- **Test**: `clipboard.rs` with the job handler replaced by a fake: a job queued before the drop is done and its owner dropped before `finish` returns (fails today); a stuck one returns at 1 s; two clipboards are both waited for. The real hand-over: `clipboard_probe` on the Linux PC, X11 and Wayland, copy then quit, read from another program.
- **Files**: `platform/src/clipboard.rs`, `platform/src/lib.rs`, `app/src/main.rs`.
- **Marks**: arboard and wl-clipboard-rs behavior source; 100 ms source; 1 s (spec) and 500 ms assumed; that KDE's manager keeps an image assumed.
- **Risk**: if two arboard objects drop at the same instant, both may see the other alive and neither hands over (count checked before its own reference goes). The screenshots' one goes much earlier, in `exiting`. A screenshot quit can wait 3 s (existing) plus 1 s.

## R23. REC-13: the automatic bitrate (FR-018)

- **Source**: YouTube's recommendation for uploads, SDR (`web/rec/yt.txt:122-124`, opened again): 2160p "35–45 Mbps" and "53–68 Mbps"; 1440p "16 Mbps"
  and "24 Mbps"; 1080p "8 Mbps" and "12 Mbps" (up to 30, and up to 60 frames a second).
- **Decision** (maintainer, 2026-12-29: 24, 40, 60), `crates/record/src/bitrate.rs`, `H264_KBPS`: 1440p 14/20/26 → **16/24/31**;
  2160p 25/35/45 → **40/60/77**. 16 is the source's; the column over 60 frames a second has no source and keeps today's proportion to 60 (1.3), **assumed**.
- HEVC × 0.7 and AV1 × 0.6 stay. The live's table and the rows up to 1080p stay. A height between 1080 and 1440 (1920 × 1200) takes the 1440p row, as today.
- **Effect**, video alone: 2160p60 15.8 → 27 GB an hour; 1440p60 9 → 10.8.
- **Test**: the table's test with the new values. SC-005 of the recording (size within 15 % of the estimate) is measured once at 2160p60.

## R24. Dependencies and advisories (FR-023 to FR-025)

- **Measured** (`cargo update` in a copy, then `cargo deny check advisories`): `serde_json` 1.0.157, `url` 2.5.9 and `zbus` 5.19.1 remove every
  vulnerability; the same command brings `serde`, `serde_core`, `serde_derive` 1.0.230, `pin-project-lite` 0.2.19, `field-offset` 0.3.8 and `owned_ttf_parser`
  0.25.3, and no withdrawn version is left. Only the six unmaintained ones remain. Not built yet with them.
- **Who brings the six** (`cargo tree`): `pin-utils` ← `spin_on` ← Slint; `ttf-parser` ← `ab_glyph` ← `sctk-adwaita` ← winit; `proc-macro-error` ← GTK 3's macros ←
  the tray's Linux side, which our Linux build does not compile; `zbus_names`, `zvariant`, `zvariant_derive` ← `zbus` 5 ← Slint's accessibility, Slint's `ksni` 0.3, and
  ourselves. None is chosen by the app alone. **Decision**: all six ignored in `deny.toml`, each with who brings it and what would let it go. Moving our own
  use to `zbus` 6 would not remove them, so it is not done here.
- **The check**: a job `advisories` of its own in `ci.yml`, `cargo-deny-action` with `check advisories`. **Source**: that action's README, "Recommended pipeline if using
  advisories, to avoid sudden breakages", which separates the two and sets `continue-on-error`. **Ours differs**: no `continue-on-error`, which would paint the run green. The rule on
  `main` names the jobs it requires (`checks`, `build-test` and `release-build` of each system; read with `gh api`), and this one is not added, so it is red and does not block.
- **Consequence**: a run of `main` can turn red by an advisory alone. By the working rules that is reported and gets its place, as any red `main`.
- **Test**: a vulnerable version put back in a copy makes the command fail (SC-007); never pushed only to see it.
