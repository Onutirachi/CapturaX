# Handoff: Compatibility

**Updated**: 2026-12-27 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Spec approved. The plan is written and waits for the maintainer's approval and four answers
([plan.md](plan.md), "Questions for the maintainer"). No tasks, no code.

## Done in the last session

- Every `[?]` source opened; the diagnosis's wrong claims are in [research.md](research.md) R12.
- Cause of the black first frame found and its fix proven outside the app (R1).
- Measured: encoder sizes, AMD without a processor copy, sound gaps on Linux. The ARZOPA monitor (AMD) does HDR.

## Decisions

In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
distorting, HDR white at 240 of 255, Color standard shared by preview and Record.

## Open questions

The four of the plan: FR-011, FR-028, FR-027, FR-002.

## Next step

With the answers: update the spec (FR-002, FR-011, FR-027, FR-028, their scenarios and SC-005), set the plan to
Approved, then `/speckit-tasks`. Step 1 begins with a foreground test (it captures the screen): ask first.
