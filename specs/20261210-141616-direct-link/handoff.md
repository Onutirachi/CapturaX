# Handoff: Direct Link Live

**Updated**: 2026-12-10 19:20 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261210-141616-direct-link`

## State

The spec is written, validated and committed, with no open marker; its checklist passes. Also
committed on this branch: the constitution amendment 1.3.0 and the recording's wasapi2sink note.
Nothing is pushed.

## Done in the last session

- Stream panel mockup, decisions D1–D14:
  https://claude.ai/artifact/BLhH4GPkJmY7DbyKs1SspR (local copy only in the session's scratchpad).
- `/speckit-specify`: spec.md and checklists/requirements.md.
- Constitution 1.2.0 → 1.3.0 (principle V): a STUN lookup of the PC's public address is allowed,
  only when neither the settings' Public address nor the router (UPnP) give it.
- Roadmap: #6 done with T029 pending, #10 in progress; #17 UI review gained the item on less
  colloquial UI texts. Product: F28, F32, F34 and a DuckDNS updater in Future ideas.
- Delay spike on the branch `spike/live-delay` (worktree `D:\Arquivos\Projetos\CapturaX-spike`,
  folder `spike/live-delay/`, uncommitted): continuous fMP4 about 0.5 s, HLS about 4 s, on an
  iPhone 12 over Wi-Fi and 5G ([measurements/live-delay.md](measurements/live-delay.md)). SC-004
  and FR-024b written from it.

## Decisions

- All recorded in spec.md's Clarifications (Session 2026-12-10) and FR/SC.
- For the plan, from the spike: `hlscmafsink` truncates segment files on Windows; cut the fallback's
  HLS segments in the server from the muxer's chunks, so every path carries the same muxed data.

## Open questions

- Whether to commit the spike's code on `spike/live-delay` (reference only, never merged) or drop
  the worktree once the plan has taken what it needs.

## Next step

`/speckit-plan` (or `/speckit-clarify` first if the maintainer wants).
