# Handoff: Recording

**Updated**: 2026-12-01 19:40 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done: the crate and dependencies are committed (T001, T002) and every probe (T003–T008)
is recorded in [measurements/probes.md](measurements/probes.md), with the spec, research, plan,
data model, contracts and tasks updated where a probe changed a decision. Next: Phase 2
(Foundational), starting with the pure tasks.

## Done in the last session

- T001, T002: `crates/record` (`capturax-record`) with empty modules `bitrate`, `encoders`,
  `feeder`, `name`, `pipeline`; in the workspace and the app; the boundary test scans it;
  `gst-audio` workspace dependency; `crates/platform` gains the R20 `windows` features and, on
  Linux, `libc`. Checks green on Windows and CachyOS. Commit `a4dbdb6`.
- T007 (P5, CachyOS): passes. The System sink needs `node.virtual=true` (else it is listed as a
  hardware output); the app's process keys are read from the node, else its client (R11, T047,
  T050).
- T003–T006, T008 (Windows, with the maintainer):
  - P1: no yellow border. Settings' screen numbers are not available to apps → screens are
    named by model, "Screen N" (N by desktop position) only for a missing or shared model
    (maintainer; spec Clarifications and FR-008, R7, data model, contract, T034, T039,
    product.md F5). `window-capture-mode=client` keeps the title bar apps draw themselves.
  - P2: NVENC (H.264, HEVC, AV1) and `d3d12h264enc` take D3D12 directly; AMF needs
    `d3d12download`. P3: minimized → the element repeats the last frame itself; closed → EOS.
  - P4: process loopback per app passes (non-default output, 0.17 % CPU for 30 streams, a new
    session heard 66 ms after `OnSessionCreated`, Chrome through its main process tree).
  - P6: `first-moov-then-finalise` killed files fail in VLC and the Windows player → record in
    the default fragment mode and copy into a plain MP4 after Stop (maintainer; spec
    Clarifications, FR-028, SC-004, R3, data model `Copy`/`Copied`, contract `copy_to_plain`,
    T014, T015, T020). No `hdlr` rewrite: no editor at hand shows track names.
- Probe tools (throwaway, not committed): the Rust program `winprobe` (displays, sessions,
  process-loopback capture, 30 streams, new-session watch) and the session script live in the
  session's scratchpad and may be gone; the P5 scripts were deleted from the CachyOS PC.

## Decisions

All written into the spec, research and measurements (see above).

## Open questions

None.

## Next step

Phase 2: the pure tasks T009–T013 in parallel (settings, bitrate and names, encoder table,
feeder, follower), committed after the checks pass (no manual test); then T014–T015 (the
pipeline with `copy_to_plain`), T016, T017.
