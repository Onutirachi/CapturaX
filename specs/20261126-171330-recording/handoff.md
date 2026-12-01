# Handoff: Recording

**Updated**: 2026-11-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Spec written, no clarification marker left; waiting for the maintainer's review and approval. No
plan, no code. Nothing committed yet: the spec, its checklist, this handoff and the docs/product.md
and docs/roadmap.md changes are uncommitted on this branch.

## Done in the last session

- Specs #7 (screen and window capture) and #8 (output audio) merged into #9 (recording): roadmap and
  product.md updated (F5, F15–F17, F21, F25, F50; "To reconsider" emptied).
- Record panel designed from five drawings by the maintainer and the mockup page
  https://claude.ai/artifact/NdevepDg2WBkKjucFG5stX (settings panel skeleton; Source, Audio,
  Quality).
- Spec written with every decision in its Clarifications section.

## Decisions

All recorded in spec.md (Clarifications) and product.md. Small visual issues found later go to
roadmap #17 (UI review), not back to the mockup (maintainer, 2026-11-26).

## Open questions

- None in the spec. The plan's first research item: how System leaves out several apps on Windows
  (process loopback excludes one process tree per stream).

## Next step

Maintainer reviews spec.md; then `/speckit-clarify` (optional) or `/speckit-plan`. Commit the spec
and docs only after the maintainer validates them.
