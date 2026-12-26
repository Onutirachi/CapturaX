# Handoff: Reliability

**Updated**: 2026-12-25 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

The spec is written and waits for the maintainer's approval. No plan and no code yet.

## Done in the last session

- Spec and its checklist, from the roadmap's #10c and the code structure spec's diagnosis.
- T056 marked done in the code structure spec (PR #17 merged on 2026-12-25).

## Decisions

- The maintainer's decisions (2026-12-21 and 25) are in the spec's Clarifications.
- The agent, open to the maintainer's correction: the audio follows the same 60 s as the picture; a
  device found in use while reconnecting stops the preview's retries, not a recording's or a live's;
  a third stream of one key closes the oldest; a device prepared again takes its real state, for a
  recording and a live alike.
- The uncommitted `docs/roadmap.md` hunks (UI review: #10e's mockup, #18, #19) are not part of this
  spec: never stage them here.

## Open questions

1. FR-014: after a passing encoder failure, **Try again** uses the next encoder for that attempt
   (recommended, written in the spec), or the same one again, or Start changes encoder by itself.
2. FR-025: the Linux text with no sound service: "Audio unavailable / Waiting for PipeWire"
   (recommended, written in the spec), or without naming PipeWire.

## Next step

The maintainer answers the two questions and approves the spec; then `/speckit-plan`. The plan opens
the sources marked `[?]` in the code structure's research.md R6 before relying on them.
