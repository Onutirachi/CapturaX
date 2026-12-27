# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T006 are done (phase 2 complete).

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T005: Windows 1660, Linux 1635.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Done in the last session

- T003: `mockups/compatibility.html` (ignored by git).
- T004, T005: `open_fed` prepares the capture on the session's worker and gives its Direct3D 11 context to the pipeline
  before it plays (`FedSource`, `GpuDevice`). 0 of 50 before, 50 of 50 after; the test had a race of its own, fixed:
  [measurements.md](measurements.md).
- T006: 100 real recordings on a loaded PC. First frame black in 2 of 50 on `main`, 0 of 50 with T005.

## Decisions

- In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
  distorting, HDR white at 240 of 255, Color standard shared by preview and Record.
- The comparison of the two graphics cards moved from the plan's step 4 to after step 5, to share one foreground
  session with HDR (T021).

## Open questions

From T003's mockup; T013 and T030 wait for the answers:

1. Size warning: **1A** an amber line under the row's name (recommended) or 1B an amber card across the row.
2. **Color standard** in the toolbar: **2A** a second group in the Color range menu (recommended) or 2B a menu of its
   own (the bar then needs 1440 px instead of 1154 to show names). In Record it is a row under Color range either way.

## Next step

T007 (`Encoder.element` owns its name), then T008 to T010; none needs the maintainer. T013 and T030 wait for the open
questions. Test builds of one crate: `--target-dir target/k`, load runs: `scratch/k-load.sh`, Linux:
`scratch/k-linux.sh`; real recordings under load: `scratch/t006/run.py`.
