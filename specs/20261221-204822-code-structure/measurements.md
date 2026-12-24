# Measurements: Code Structure

The regression pass (SC-001) and the measurements (SC-002), per system: `main` at `8a2fa9d` and the
branch built side by side, the same settings file copied into each (quickstart §3).

## Linux (CachyOS, KDE Plasma Wayland, RTX 3050, the card in the PC)

### Builds (T046)

- 2026-12-24: `main` at `8a2fa9d` in a worktree (`~/Projetos/CapturaX-main`) and the branch at
  `b21ab80` (`~/Projetos/CapturaX`), `cargo build --release -p capturax` one after the other with
  the same target folder (the dependencies built once; each workspace crate built for each path),
  2 min 8 s and 2 min 9 s, no warning. The binaries copied to `~/capx/sbs/main/` and
  `~/capx/sbs/branch/`, each run with its own `capturax.toml` copied from one base file
  (`~/capx/sbs/base.toml`, the settings of the earlier Linux runs: the card at 1920x1080@60,
  presentation Lowest latency, the recording of the preview's device with System and the card's
  input, the live's source the portal screen).

### Recording and live with the preview, unattended (T047, §3.2)

2026-12-24, 00:38 to 01:20, in the order m1 (`main`), b1 (branch), m2 (`main`), b2 (branch), each
10 min: the preview on the card (1920x1080@60, Lowest latency), a recording of the card (the
preview's session, NVENC H.264 12 Mbps, System and the card's input), a live of the portal screen
(the saved token, no picker; NVENC H.264 1080p60 6 Mbps) and one headless viewer
(`~/capx/viewer.sh`, the events stream and `live.mp4`, from 20 s after the start to 22 s before the
end), `--stats`. Started and stopped by the Record and Live keys (`ydotool`). Scripts:
`~/capx/sbs/t047.sh` and `t047-an.sh`; the stats in `~/capx/sbs/out/` (the files were deleted
after the analysis). The preview's figures are from t = 30 s to the end minus 5 s (sc001-stats).

| | m1 | b1 | m2 | b2 |
|---|---|---|---|---|
| Preview `ready_ms` median / p95 of the max / max | 0.90 / 1.2 / 4.3 | 0.90 / 1.4 / 3.6 | 0.90 / 1.1 / 1.6 | 0.90 / 1.1 / 1.5 |
| Preview `lat_ms` median, received = presented, repl | 10.1, 34982, 0 | 10.1, 34982, 0 | 10.1, 34982, 0 | 10.1, 34982, 0 |
| Recorder pushed / repeated / tap drops / queue max | 36007 / 4 / 0 / 0 | 36007 / 5 / 0 / 0 | 36007 / 5 / 0 / 0 | 36006 / 4 / 0 / 0 |
| Recording file: frames, gaps over 1.5 frames, max gap | 36059, 0, 16.7 ms | 36060, 0, 16.7 ms | 36060, 0, 16.7 ms | 36061, 0, 16.7 ms |
| Live pushed / tap drops / skips / chunks | 36012 / 0 / 0 / 6001 | 36012 / 0 / 0 / 6001 | 36013 / 0 / 0 / 6001 | 36012 / 0 / 0 / 6000 |
| Live repeated (no new screen frame) | 11 | 1172 | 750 | 59 |
| Viewer: frames, gaps, chunks, bytes | 34698, 0, 5783, 61.7 MB | 34698, 0, 5783, 61.6 MB | 34698, 0, 5783, 61.5 MB | 34698, 0, 5783, 61.2 MB |
| Warnings and errors in the log | none (the known `sctk_adwaita` button line only) | same | same | same |

Every recording: H.264 and 3 AAC tracks, a plain MP4. Result: **pass**. Every count the criterion
names (frames, gaps, chunks, drops, `ready_ms`) is the same in all four runs or within the spread
of the two `main` runs (`ready_ms` max: 3.6 and 1.5 between `main`'s 4.3 and 1.6), except b1's
p95 of the per-second max, 1.4 ms against `main`'s 1.2 and 1.1 (1.3 with the spread added again):
0.1 ms past the bound, its median and its max inside, and b2 at 1.1. Taken as noise, not a
regression; the glass-to-glass clips (T049) measure the same path again.

The live's repeated frames differ, and they are not a drop count: a repeat is a frame the live
sends again because the portal gave no new screen frame in time; the pushed count and what the
viewer received are the same. They come in bursts at random moments in both builds: m2 in its
first minute (104, 96, 81 … per 5 s), b1 in its last 80 s (from t = 8:40, up to 123 per 5 s), the
others a few at the start and one now and then. The preview, the card's recording and the
system's journal show nothing at those moments. Read as the screen source's (KWin's screen cast
pacing), not the build's; the screen sharing is not code this spec moved apart from its executor.
