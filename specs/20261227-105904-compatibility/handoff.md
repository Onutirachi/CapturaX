# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T021 are done (phases 2 to 5), with two faults found by T021 open
(Open questions).

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T020: Windows 1709, Linux 1676.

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
- T016: `capture_card` in `app/src/panels/source.rs` is the one place that chooses the capture's card: the encoder's,
  the one a **Try again** will use included. The hub keeps it for the session's life, also when it opens again. T021
  changes only that function if the screen's card proves better. Log: `screens: … opened … on card …` (the encoder's)
  and `screens: session N captures on card …` (the real one); not seen in a running app yet: T021.
- T017: an encoder that takes Direct3D 11 and not 12 (AMD's) gets the screen's frames copied on the graphics card
  (`d3d12_input`), and the recording's screenshot reads them with `d3d11download`. Research R3, "As built (T017)". Its
  gain in a real recording was not measured: T021's session, with `CAPTURAX_ENCODER=amd`.
- T018: a screen whose capture fails to start opens the other way, once, in both directions (`other_way` in
  `app/src/features/screen_source/io/sessions.rs`; the hub's `lost`). Research R4, "As built": not seen with a real
  failure, and this PC (24H2 or later) cannot take the older Windows' path by itself.
- T019: `crates/platform/src/windows/hdr.rs` (the screen's HDR state and the shader) and the pool's format in
  `gpu_capture.rs`. Research R6, "As built": not seen on a real HDR screen. T021 must look, with HDR switched on **and**
  off during a recording of a still screen, the white level moved, and a window taken from one screen to the other; the
  log says `capture: the screen's HDR is on, SDR white at N nits`, and warns once if a picture cannot be converted.
- T019a, asked by the maintainer after T018 (FR-005a): before Windows 11 24H2 a window, or a screen duplication
  failed on, gives about 60 frames a second. `platform::capture::rate_capped`, the hub's `Seen::capped`, `Hold::capped`;
  the card under FPS (`QualityRows::with_cap`) and the notice (`tells_cap` in `app/src/panels/source.rs`). Tested with
  simulated sessions only: this PC is not capped, so neither the card nor the notice was seen in the running app.
- T020: `surface_format` in `app/src/render/gpu.rs`: the first of `Bgra8Unorm` and `Rgba8Unorm` in the surface's list;
  without one, the first that is not sRGB, as before. Tested on lists only; the window on an HDR screen: T021.
- T021: results in `measurements.md` (the two graphics cards, HDR). The encoder's card is kept. HDR is right, on a virtual
  screen, removed after. The notes "not seen" and "T021 must look" above are settled, but for T018's fallback and
  T019a's card and notice.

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

## Open questions

For the maintainer, both found by T021:

1. AMD's encoder sometimes loses 19 to 25 % of a 1080p60 recording (SC-002 not met), at other times none. Recommended:
   `preset=balanced` for AMD's recordings (2.4 times faster), once its quality is measured on a hard picture.
2. A window that leaves an HDR screen is recorded dark for about 0.4 s. Recommended: read the screen again as soon as the
   window's monitor changes, not only every 250 ms.

## Next step

The answers above (each a small task after T021, before the checkpoint of US1), then phase 6 (T022 on).
Checks: `scratch/k-check2.sh <name>` (Windows, whole), `scratch/k-linux.sh <log>` (Linux, committed code only); one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
