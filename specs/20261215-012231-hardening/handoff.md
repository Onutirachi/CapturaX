# Handoff: Hardening

**Updated**: 2026-12-21 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261215-012231-hardening`

## State

T001–T020 are done. The branch was rebased on `main` after direct-link (#14) and the working rules (#15) merged; its pull request is open. The maintainer's validation
([measurements.md](measurements.md)) accepted US2, US4 and US6, and US1 by the simulated card. It
found faults in window capture, fixed in T019 (a still window started recording late and left
**View in preview** empty, research R15) and T020 (a minimized window got the wrong size or a
blown-up corner, research R16), both checked in the app on Windows. On CachyOS the build and tests
are green with them, and US5 passed. US3 passed on Windows. The validation is complete.

## Done in the last session

- T002–T004: a 3 s mid-stream watchdog on capture devices. The preview and the shared source hub
  (recording, live) reopen on No signal and resume by themselves.
- T005: a torn-frame probe found 0 mixed frames, so no GPU sync change was needed (R3).
- T006: a window minimized at Start is ready at once and captures once restored.
- T007: a watcher on the GPU capture reports device loss, puts the cursor in a window capture
  only while that app is in front, and asks once for borderless access.
- T008: a lost window is reopened every second while it exists. A monitor that fails before
  its first frame falls back to desktop duplication.
- T010–T011: the display is kept on during preview, recording and live, through a power request
  on Windows and the ScreenSaver Inhibit call on Linux.
- T012: WASAPI timestamp-error and discontinuity flags are handled.
- T013: a failed per-app sound capture is tried again every 3 s, up to 5 times.
- T014: real sound cut behind a silence fill is logged.
- T015: on Linux, a saved portal token that gives no stream opens the picker once.
- T016: NVENC recordings get spatial and temporal AQ (the live is unchanged).

## Decisions

- The maintainer: "faz tudo que eles fazem pra ter algo robusto, confiável e funcional … separar
  pra outras specs se achar que faz sentido" (2026-12-15). The split is the spec's Out of Scope.
- US1 is accepted by the simulated card on CachyOS: the ezcap sends its own "no signal" picture as
  video, so its frames never stop (the maintainer, 2026-12-15).
- Rebased on `main` (2026-12-21). Direct-link had brought its own fix for a still source (a tap begins with the last frame), so T019's code was dropped for the one in `main`; its unit test passes, and the agent checked it in the app after the rebase (measurements.md, 2026-12-21). T020 applied as is.
- No GPU sync fence was added: the probe showed no torn frames (R3). Revisit only if a tear is seen.
- A real GPU device loss could not be forced without admin tools. The recovery path is covered by
  code review and the driver-restart run (R4).

## Open questions

- A stream error on a device that stays listed leaves the preview on **Could not open** until **Try again** (measurements.md, 2026-12-21): where it belongs is for the maintainer to decide.

## Next step

Merge the pull request when CI is green. Then spec 10b, Code structure (`docs/roadmap.md`).
