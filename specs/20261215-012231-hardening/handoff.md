# Handoff: Hardening

**Updated**: 2026-12-15 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261215-012231-hardening`

## State

T001–T020 are done and committed locally (not pushed). The maintainer's validation
([measurements.md](measurements.md)) accepted US2, US4 and US6, and US1 by the simulated card. It
found faults in window capture, fixed in T019 (a still window started recording late and left
**View in preview** empty, research R15) and T020 (a minimized window got the wrong size or a
blown-up corner, research R16), both checked in the app on Windows. US3 and US5 are left, and the
build and tests of T019 and T020 on CachyOS.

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
- This branch starts from `feat/20261210-141616-direct-link` and merges after it.
- No GPU sync fence was added: the probe showed no torn frames (R3). Revisit only if a tear is seen.
- A real GPU device loss could not be forced without admin tools. The recovery path is covered by
  code review and the driver-restart run (R4).

## Open questions

- None.

## Next step

The maintainer's acceptance, in this order (one sitting on Windows with the ezcap, then CachyOS):

1. Run the build and tests on CachyOS with T019 and T020.
2. **US3, display awake**: set the screen-off timer to 1 min (it was 15 min on the maintainer's
   PC; put it back), then leave a preview, a recording and a live running untouched for 2 min
   each. The screen stays on, and the timer works again once they end.
3. **US5 (CachyOS)**: pick a window in the portal, close that window, and record again. The
   picker opens once instead of failing.

Then merge direct-link first and this branch after it. Direct-link's T052 and US3–US5 are still
pending.
