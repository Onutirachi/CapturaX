# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T010 are done (phases 2 and 3 complete).

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T010: Windows 1667, Linux 1643.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Done in the last session

- T007: `Encoder` owns its name; built with `Encoder::new`.
- T008, T009: candidates from the registry (`Name::parse`, `candidates`), each with `card`, `limit` and `low_power`;
  `platform::card_vendor` tells a Linux card's maker. On this PC the table is as before.
- T010: a live's peaks within 1.5 times the bitrate over any 1 s, on every encoder of both PCs:
  [measurements.md](measurements.md). Script: `scratch/k-noise.sh <log>`.

## Decisions

- In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
  distorting, HDR white at 240 of 255, Color standard shared by preview and Record.
- The comparison of the two graphics cards moved from the plan's step 4 to after step 5, to share one foreground
  session with HDR (T021).

- Taken by the agent in T010, open to correction: a live's peak is 4/3 of the bitrate (the bitrate itself on VA), so
  that peak and buffer together hold 1.5 (research R5); NVIDIA's `d3d12h264enc` is left out, also for recordings: it
  passes 3 times its bitrate. NVENC, first on that card, does not change.
- VA's bitrate was taken for the peak and is the target: its files were 1.5 times too big. Fixed, but neither VA nor
  QSV can be tried here (FR-032).

## Open questions

From T003's mockup; T013 and T030 wait for the answers:

1. Size warning: **1A** an amber line under the row's name (recommended) or 1B an amber card across the row.
2. **Color standard** in the toolbar: **2A** a second group in the Color range menu (recommended) or 2B a menu of its
   own (the bar then needs 1440 px instead of 1154 to show names). In Record it is a row under Color range either way.

## Next step

T011 (`fit` in `crates/record/src/fit.rs`), T012, then T013, which waits for open question 1 (T030 for question 2).
Checks: `scratch/k-check.sh <name>` (Windows, whole), `scratch/k-linux.sh <log>` (Linux, committed code only); one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
