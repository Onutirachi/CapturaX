# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T015 are done (phases 2 to 4 complete, phase 5 started).

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T015: Windows 1686, Linux 1659.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Done in the last session

- T011: `record::fit::fit`, the one place that reduces a size.
- T012: `plan` of the recording and of the live make the fitted size (`Reduced::of` in `app/src/panels/quality.rs`),
  scaled in the pipeline; the automatic bitrate is the made size's.
- T013: the amber card in both Quality lists (`QualityRow`'s `warning`), and the notice once it runs.
- T014: `record::overload` (the window) and `RecordEvent::Overloaded`; the notice, and the total in the log at the end.
- Found by SC-001's test: AV1 from 3840 × 2160 up never recorded. Fixed (`no_guessed_tier`, research R2).
- T015: `platform::cards()` (LUID, maker, name; empty on Linux). The log at start lists every card, on a thread of its
  own; the preview's line names its card (`presentation: on graphics card …`), without the LUID, which wgpu gives only
  through a Windows call (constitution IV). On this PC: the RTX 5070 Ti first, then the AMD Radeon. The log lines
  themselves were not seen in a running app: look at them in T021's session.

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

## Open questions

None.

## Next step

Phase 5: T016 (the capture on the encoder's card, chosen in one place), then T017 on.
Checks: `scratch/k-check.sh <name>` (Windows, whole), `scratch/k-linux.sh <log>` (Linux, committed code only); one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
