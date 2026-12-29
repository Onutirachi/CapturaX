# Review of the whole diff (T052)

2026-12-28, on the branch up to T051. Six reviewers that did not write the code, one per area, reading only; each finding followed again in the code by
the main session unless marked *reported*. "Commit" is where the correction was folded.

## To correct

| ID | Requirement | Fault | Correction | Commit | State |
|---|---|---|---|---|---|
| R1 | FR-011 | A live of an older interface's camera that is not the preview's opens at the largest listed size, which the camera refuses: `open_mode` (`live/logic.rs`), used by `live_device` and the panel, does not read `device.signal` | the current format first, in the live and in the panel | `3cd474c4` | done |
| R2 | FR-011, edge case | **Try again** after such a camera changed size asks for the old one: `Again.mode` is kept while listed, and all sizes are | in Auto source the mode is read again | `9ad15d3b` | done |
| R3 | FR-012 | The live's largest mode ignores `manual_only` | left out while there is another | `3cd474c4` | done |
| R4 | FR-029 | Wayland's idle inhibitor only while a device plays in sight, not for a recording or live of a screen (`power/logic.rs`, `want`): nothing else holds the screens on Sway | also while recording or live, window in sight. In the tray nothing is possible there: goes to the measurements | `3675ca60` | done |
| R5 | FR-019 | A network change that Access sees outside its 30 s tick and that is undone before it: Access forgets the router, the keeper sees no change and tells nothing again | the addresses go to the keeper with every gathering of a live | `17c3c92b` | done |
| R6 | FR-020 | After a change of address the first removal does not ask whose the port is; miniupnpd in secure mode without IGD v2 refuses with 714, taken as closed (`upnpsoap.c`, `DeletePortMapping`) | `remove_ours` from the first try; 714 after a mapping that was there is not closed | `17c3c92b` | done |
| R7 | FR-026 | With no PipeWire at all, Record and Stream show empty lists: only `no_sound`, which needs its answer, turns System and the apps off | also while not connected | `bdd8b6d0` | done |
| R8 | FR-011 | `video_link` (`container.rs`) does not find the hardware of `mf:@device:pnp:\\?\…`; only `@device:sw:` has none. Research R7 and `device.rs` say no older camera has one | strip `@device:pnp:` too. That Windows takes the path is assumed: no such card here | `9ad15d3b` | done |
| R9 | FR-023 | Linux: a surround app's channels are linked into a stereo sink at full level and may distort (`apps.rs`) | capture sink with the positions, `Matrix` mixes down | `7b79f98f` | done |
| R10 | FR-002a | A start from the panel tells nothing, also when the panel's warning was out of date (a live ended, a window grew): *reported*; the condition is only `unseen` | told when it differs from what the panel shows | `0ebc8dcc` | done |
| R11 | FR-005 | A screen capture that starts but gives no picture for 5 s fails without trying the other way (`screen_source`, `tick`) | the time out counts as a failed start | `e2b07b24` | done |
| R12 | FR-007 | OpenH264 is left out of the peak test with no reason; it says itself that it needs frame skip to hold a maximum (`encoder_ext.cpp`): *reported* | measure, then decide | `fb9a4390` | measured; kept as an exception in FR-003 and FR-007 (maintainer, 2026-12-28) |

Tests that were missing (FR-032), added: the start that waits for the panel (`app.rs`); X11's hold (its test is ignored: no Xvfb in CI); `capped` and
`has_fallback` of the real backend (`sessions.rs`); the threads of the conversions (*reported*).

## For the maintainer

| ID | What | Decision |
|---|---|---|
| D1 | `follower.rs`: a rounding makes the resampler read one frame past the end and panic; that source's track stops. Older than this spec. Reproduced: 3 ms packets, after about 1 h 20 of simulated sound | here (maintainer, 2026-12-28) |
| D2 | FR-010 before Windows 11 24H2: a screen's highlights are cut, and a window is too bright too (SCR-5). FR-010 names no version | FR-010 holds from 24H2 on; the limit is told in the measurements and the pull request (maintainer, 2026-12-28) |
| D3 | FR-007 with Intel on Windows: no buffer is set and Intel's runtime then takes 2 s (*reported*, `mfx_h264_enc_common_hw.cpp`), so 1 s may pass 1.5 times. No such hardware here | a limit on each frame's size; listed as not tried (maintainer, 2026-12-28) |

## Small, left as they are unless asked

- A camera that moves to the newer interface while the app runs stays **Disconnected** until picked (*reported*).
- **Auto max FPS** takes 2560 × 1080 before 1920 × 1080 on a device with a range (*reported*).
- On 24H2, both our capture and duplication failing leads to GStreamer's own capture, at about 60 without a word (*reported*).

Checked and right, by the reviewers: the viewer page (`dist` equal to its sources, 104 tests), the texts of FR-030 in both languages, the
resampler's filter and the channel matrix.
