# Handoff: Crash in the Recording Tests

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261230-091531-recording-crash` (local)

## State

T001 to T007 and T013 are done: the record of a crash works on GitHub (research R2, R3) and is in `ci.yml`. The search (T008) was started
on 2026-12-30 at 12:52 UTC in https://github.com/Onutirachi/capturax-crash-search, run 52753951368: 10 machines, 150 runs each, and 100
runs with page heap on one more. It takes about 2 h 45.

## Decisions

- By the maintainer: 1,500 runs without a crash end the search; they run in a temporary public repository in their GitHub account.
- By the agent, open to correction: mini records in the project's checks and full ones in the temporary repository (research R3);
  one extra machine with page heap (R6); a gate after the diagnosis, before any change in the app; GStreamer is not updated blindly (R7).

## Open questions

None.

## Next step

Read run 52753951368: the table of its `count` job, then the `runs-*` artifacts, where each crash has its `.dmp` and a `.txt` with the
stacks. The count goes to research R5; then the diagnosis (T009) and the gate (T010).
