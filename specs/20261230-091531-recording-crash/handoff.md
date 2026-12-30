# Handoff: Crash in the Recording Tests

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261230-091531-recording-crash` (local)

## State

The spec and [plan.md](plan.md) are approved (2026-12-30). [tasks.md](tasks.md): T001, T002, T003, T005 and T006 are done. The temporary
repository is https://github.com/Onutirachi/capturax-crash-search. Two runs were started there and their results are not read yet:

- 52751959064, **Prove the record** (T004): five jobs; the three `crash` and the `fail` ones are meant to be red.
- 52752115522, **Search**, the trial (T007): 2 machines, 3 runs each, and 1 with page heap.

## Decisions

- By the maintainer: 1,500 runs without a crash end the search; they run in a temporary public repository in their GitHub account.
- By the agent, open to correction: mini records in the project's checks and full ones in the temporary repository (research R3);
  one extra machine with page heap (R6); a gate after the diagnosis, before any change in the app; GStreamer is not updated blindly (R7).

## Open questions

None.

## Next step

Read both runs (T004, T007), write the results where the tasks say, then start the 1,500 runs (T008): `search.yml` with
machines `[1,2,3,4,5,6,7,8,9,10]` and 150 runs.
