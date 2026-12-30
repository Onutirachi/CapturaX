# Measurements: Design System

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## Baseline (T001, T002)

2026-12-29, the code of `main` (`f449f26f`). These numbers never drop.

| Tests | Passed | Failed | Ignored |
|---|---|---|---|
| `cargo test --workspace`, Windows | 1865 | 0 | 18 |
| `cargo test --workspace`, Linux (CachyOS) | 1839 | 0 | 17 |
| `node --test` in `viewer/` | 130 | 0 | 0 |

Written by hand in the interface, counted on the syntax tree (research R3): 37 corners, 134 spacings, 5 text sizes, 19 opacities, 102 heights,
8 colors; 50 `TouchArea`, 16 `FocusScope`, 4 `TextInput`.

T002: `f449f26f` built in release from a worktree beside the repository (`CapturaX-before`) on both PCs, 2026-12-29:
`target/release/capturax.exe` on Windows, `target/release/capturax` on Linux. T036 starts it once and copies the settings it saves.
