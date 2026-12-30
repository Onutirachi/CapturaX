# Handoff: Crash in the Recording Tests

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261230-091531-recording-crash` (local)

## State

The spec is approved. [plan.md](plan.md) is written and waits for the maintainer's approval. No code, and the temporary repository
does not exist yet.

## Decisions

- By the maintainer: 1,500 runs without a crash end the search; they run in a temporary public repository in their GitHub account.
- By the agent, open to correction: mini records in the project's checks and full ones in the temporary repository (research R3);
  one extra machine with page heap (R6); a gate after the diagnosis, before any change in the app; GStreamer is not updated blindly (R7).

## Open questions

None.

## Next step

After the approval, `/speckit-tasks`, then the record of a crash proven in the temporary repository (quickstart 1).
