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
