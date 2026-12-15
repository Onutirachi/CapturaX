# Handoff: Hardening

**Updated**: 2026-12-15 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261215-012231-hardening`

## State

All tasks T001–T018 are done and committed locally (unattended batch, not pushed). Checks are
green on Windows and CachyOS at `bd6ba4c`. What is left is the maintainer's acceptance: the
checks below need a person, a real card or a real window. Results of the batch are in
[measurements.md](measurements.md).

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
- This branch starts from `feat/20261210-141616-direct-link` and merges after it.
- No GPU sync fence was added: the probe showed no torn frames (R3). Revisit only if a tear is seen.
- A real GPU device loss could not be forced without admin tools. The recovery path is covered by
  code review and the driver-restart run (R4).

## Open questions

- None.

## Next step

The maintainer's acceptance, in this order (one sitting on Windows with the ezcap, then CachyOS):

1. **US1, card loses signal**: with the preview open, pull the ezcap's HDMI for 10 s and plug it
   back in. The preview shows No signal and comes back by itself. Do the same during a
   recording: the file plays through, with the gap filled. Turning the console off and on
   behaves the same way.
2. **US2, window capture**:
   - Record a window: the cursor appears only while that app is in front.
   - Minimize a window, start recording it, then restore it: the recording picks up.
3. **US3, display awake**: set the screen-off timer to 1 min, then leave a preview, a recording
   and a live running untouched for 2 min each. The screen stays on, and the timer works again
   once they end.
4. **US4, sound**: in a normal 5 min recording with System and per-app tracks, the log has no
   `cut` lines.
5. **US5 (CachyOS)**: pick a window in the portal, close that window, and record again. The
   picker opens once instead of failing.
6. **US6, recording quality**: a 2160p NVENC recording of fast motion looks at least as good as
   before.

Then merge direct-link first and this branch after it. Direct-link's T052 and US3–US5 are still
pending.
