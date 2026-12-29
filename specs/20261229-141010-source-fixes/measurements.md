# Measurements: Source Fixes

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## Baseline (T001, T002)

2026-12-29, the code of `main` (`57a14817`). These numbers never drop.

| Tests | Passed | Failed | Ignored |
|---|---|---|---|
| `cargo test --workspace`, Windows | 1814 | 0 | 18 |
| `cargo test --workspace`, Linux (CachyOS) | 1793 | 0 | 17 |
| `node --test` in `viewer/` | 111 | 0 | 0 |

Release builds of `main` to compare with: `../CapturaX-main/target/release/` beside the repository, on both PCs (a git
worktree, removed after the merge).

## Dependencies and the advisories check (T003 to T005; FR-023 to FR-025, SC-007)

2026-12-29. `cargo update -p` of the vulnerable and withdrawn ones only: `serde_json` 1.0.157, `url` 2.5.9, `zbus` 5.19.1, `serde` 1.0.230,
`pin-project-lite` 0.2.19, `field-offset` 0.3.8, `owned_ttf_parser` 0.25.3 and what they bring. Tests as in the baseline on both systems.

- **One more was needed**: `owned_ttf_parser` 0.25.3 made a field private that `ab_glyph` 0.2.32 reads, so the Linux build failed
  ("field `face` of struct `PreParsedSubtables` is private"). `ab_glyph` 0.2.33 asks for 0.25.3 and builds.

| `cargo deny check advisories` | Windows, 0.20.2 | Linux, 0.22.2 (the action's version) |
|---|---|---|
| this branch | ok, exit 0 | ok, exit 0 |
| a copy with `url` 2.5.8 back | RUSTSEC-2026-0592, exit 1 | the same, exit 1 |

The rule on `main` requires `checks`, `build-test` and `release-build` of each system (read with `gh api`): `advisories` is not among them.
The job itself first runs in the pull request.
