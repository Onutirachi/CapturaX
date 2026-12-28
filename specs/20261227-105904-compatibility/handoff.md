# Handoff: Compatibility

**Updated**: 2026-12-28 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T023 are done.

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T020: Windows 1709, Linux 1676. After T023: Windows 1716.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Done in the last session

T021, T021a and T021b: the two graphics cards, HDR on a virtual screen, AMD's `balanced` preset, and a window that crosses
to or from an HDR screen. Results in `measurements.md`; every finished task in [handoff-history.md](handoff-history.md).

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

- Taken by the agent in T012, open to correction: the notice also comes for a start by a notice's **Try again** and by
  the toolbar's **Go live**, where the panel's warning is not seen either (FR-002a).
- Taken by the agent in T014, open to correction: an **Apply** is the same live, so the notice does not come again;
  a disk too slow to write also fills the encoder's queue and is told as an overload.
- Maintainer, from the mockups: the warning is an amber card (approved on `mockups/compatibility-card.html`); **Color
  standard** is a second group in the Color range menu (2A), a row under Color range in Record. That menu goes away
  in the UI review (roadmap #17).
- Taken by the agent in T016, open to correction: a live whose encoder changes at an **Apply** keeps its session's card.
- Maintainer, 2026-12-28 (FR-011): older interface's cameras open at their current size by themselves (T023); no In use and
  no Disconnected for them, accepted.

- Taken by the agent in T023, open to correction: the current size of those cameras is the existing **Auto source** mode; a
  saved device moves by name only from the older interface to the newer, never back (an unplugged camera must not become
  a program's camera), and not when two devices have its name.

## Open questions

None.

## Next step

T024. T022 and T023 are done (`measurements.md`, last section); T023 is not checked on Linux yet (`k-linux.sh`).
`d3d12_frames_are_downloaded_for_a_software_encoder` (`crates/record/tests/pipeline.rs`) runs in real time and lost 2 of 90
frames once on a loaded PC (alone it passes): move it to simulated time before the pull request.
The build folders in `target/` were deleted on 2026-12-28 (disk full); the app's settings and logs are in `target/kept/`.
Tools: `scratch/t022/feed.py` (feeds OBS's camera), `alias.ps1` (a second entry, removable).
Checks: `scratch/k-check2.sh <name>` (Windows, whole), `scratch/k-linux.sh <log>` (Linux, committed code only); one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
