# Quickstart: Reliability

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

How to check this spec. Part 1 runs at every step. Parts 2 to 4 run at the end, and results go to
`measurements.md`. The capture card stays on the Windows PC; Linux uses a virtual camera. Anything that
opens a window, plays sound or uses the mouse is grouped and announced to the maintainer first.

## 1. Automated (agent, every step)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings  > scratch/clippy.log 2>&1
cargo test --workspace                                 > scratch/test.log 2>&1
cargo build --workspace --release
```

The same on the Linux PC over SSH. Expected: all pass, none removed or weakened. Each fault's test is
run once without its fix and must fail (FR-027); the task's result line says so.

| Covers | Tests |
|---|---|
| SC-001, FR-001 to FR-007 | the rules of [contracts/reconnection.md](contracts/reconnection.md), with a simulated device and simulated time (10 minutes take no real time) |
| SC-003, FR-008 | 60 s at 60 fps with frames held back up to 90 ms at random: 0 repeated, 0 lost; a frame 150 ms late is repeated once and the file goes on; Stop during a wait |
| SC-005, US3 | a panic in a named thread reaches the log; a server with no threads; an unknown property; a poisoned lock; each kind of encoder failure; an encoder that opens in 3 s |
| SC-006, US4 | the rules of [contracts/server-limits.md](contracts/server-limits.md), against the running server where addresses can be real, on the pure limits where they are simulated |
| FR-023, FR-024 | blocked nodes from a folder of sample files; the Auto row; a paused app is not a sleep; missing and present for both consumers |

## 2. Tests under load (agent, unattended; SC-008)

On both PCs, one busy process per logical processor, then the four tests of FR-026 run 50 times.
Expected: 50 of 50. Then sound is moved 50 ms against picture in a scratch edit: they must fail.

## 3. Latency (SC-004; both systems)

`main` at `566cb89` and the branch, back to back, same settings, 60 s each, three runs each, with
`--stats`: preview alone, preview with a recording, preview with a live.

| Number | Limit |
|---|---|
| median of frame ready → presented | within 1 ms of `main` |
| median of the sound's waiting time | within 1 ms of `main` |
| median of the live's encoded frame delay | within 1 ms of `main` |

Windows: the card, with sound on `Voicemeeter VAIO3 Input` (check first that the strip is routed to B3).
Linux: a virtual camera and a virtual input.

## 4. By hand

| # | System | Check | Expected | Who |
|---|---|---|---|---|
| 1 | Windows | during a preview, change the output's sample rate, 5 times | sound back within 6 s of the device being usable, no click (SC-002) | agent |
| 2 | Windows | the same, restarting Voicemeeter's audio engine, 5 times | as 1 | agent |
| 3 | Windows | another app takes the output for itself, then frees it | **Device in use**, **Try again** works | agent |
| 4 | Windows | exclusive output for 10 min under load | no failed state, no new noise | agent; maintainer listens |
| 5 | Windows | tray menu open for 30 s, with a preview and a recording | nothing reopens, the file has no gap (SC-007) | agent |
| 6 | Windows | sleep and wake, with a preview, then with a live | preview reopens; the live ends with its notice | maintainer |
| 7 | Windows | unplug and replug the C920 while it plays, 3 times | **disconnected**, then plays | maintainer |
| 8 | Windows | file recording of the card at 1080p60 under a heavy synthetic load (no 4K60 source here: the card gives 4K30, the monitors 1440p; the maintainer, 2026-12-26) | no more repeated frames than `main` | agent |
| 9 | Linux | virtual camera with `chmod 000`, then restored | **Blocked** naming it, then plays | agent |
| 10 | Linux | app started with PipeWire stopped, then started | **Unavailable**, then the devices and sound, no restart | agent |
| 11 | Linux | PipeWire restarted during a preview | sound returns | agent |
| 12 | Linux | sleep and wake with a preview | preview reopens | agent sleeps it; maintainer wakes it |
| 13 | both | the texts of FR-025 in both languages and themes | as the spec's table | agent |
| 14 | both | earlier specs' manual checks of the changed parts (audio states, tray, encoders, viewer page, tab handover) | same as before (SC-009) | agent |

**Cannot be forced**: a real camera that breaks while listed (simulated in part 1), a PC with modern
standby (none here), an encoder with all its sessions in use (forced by a test).

After a test on the Linux PC: unload `v4l2loopback`, restore permissions, PipeWire running.
