# Handoff: Compatibility

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

T001 to T057 are done (T021a, T041a, T051a, T051b, T053a and T053b included). Only T058, the pull request, is left.
Nothing is pushed. Last whole checks: Windows 1814 tests, Linux 1794, viewer 111, none failed.

## Done in the last session

T057: the guide, README, product and roadmap describe what was built; T002's worktrees removed on both PCs.

T058, before the push: what was built after T052's review was compared with its sources by an agent that did not write it. Three faults of the
viewer page's delay corrected (maintainer, 2026-12-29), a fourth proven to be none: research R11, "After an independent reading";
results in [measurements.md](measurements.md), "After the last independent reading".

## Decisions

All in [handoff-history.md](handoff-history.md), "Decisions": those marked "Taken by the agent" are open to correction in the
pull request's review.

## Open questions

None.

## Next step

T058, with the maintainer's go for the push (given 2026-12-29, pull request #20 open): push, open the pull request, CI green, squash merge when asked, then `main`'s own run followed to its end.
The pull request's text tells:

- surround is quieter in stereo than before, instead of distorting (FR-023);
- OpenH264 passes a live's bitrate limit, an accepted exception (FR-007);
- HDR before Windows 11 24H2: highlights cut, windows too bright (FR-010);
- Safari not tried (SC-001), and what stays assumed or only simulated: [measurements.md](measurements.md), "Not tried on real hardware";
- AMD's lost frames may come back, cause not proven (SC-002).

After the merge: delete `E:/capturax-target` and the spec's build folders in `target/` (AGENTS.md, "Disk space"; `target/kept/` and
`target/capturax.bundle` stay), then build the current version again. The next spec is roadmap #10f.
The test scripts are in the history, "Tools and scripts".
