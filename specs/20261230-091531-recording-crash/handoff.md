# Handoff: Crash in the Recording Tests

**Updated**: 2026-12-30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261230-091531-recording-crash` (local)

## State

T001 to T016 are done. The crash did not come back in 1,500 runs, nor in 100 with page heap: the cause is **not found** (research R5, R8),
and nothing in `crates/` or `app/` changed. A test that crashes on Windows now leaves its record in `ci.yml`'s run (contract, README).
The independent review found that the record held part of the environment and that the README's command did not read every thread;
both corrected and proven again (run 52778444287 of the temporary repository, research R3).

## Decisions

- By the maintainer: 1,500 runs without a crash end the search; they ran in a temporary public repository in their GitHub account.
- By the agent, open to correction: records without the environment in the project's checks (R3); no self-check of the record in every
  run (contract, Known limit); the three tests that fail by time went to the roadmap's #20 (R5).

## Open questions

None.

## Next step

T017, after the merge: `main`'s run to its end; the temporary repository, https://github.com/Onutirachi/capturax-crash-search, deleted by
the maintainer (the token here cannot); the build folders. The next spec is in the roadmap.
