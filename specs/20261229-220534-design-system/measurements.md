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

## After the change (T035)

2026-12-29, Windows, the commit "refactor: remove what the design system replaced":

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy -D warnings` | clean |
| `cargo test --workspace` | 1875 passed, 0 failed, 18 ignored (baseline 1865) |
| `node --test` in `viewer/` | 130 passed |

Written by hand outside `theme.slint` and `elements/`: the exceptions of `app/tests/design_system.rs` only, and in the viewer page one, the delay
measurement aid. The pictures, both themes: the panels at 760 × 520 and 640 × 360 in English and Portuguese, the window at 1400 × 700,
1000 × 600 and 640 × 360, the viewer page at 1000 × 600 and 390 × 700. No control or text is cut that was not before; at 640 × 360 the
audio list shows as many sources as before.

Linux (CachyOS), 2026-12-30: format and clippy clean, `cargo test --workspace` 1849 passed, 0 failed, 17 ignored (baseline 1839).

T041, the independent review: it found a tooltip shown by itself when a dock's popover closed, a long source name wrapping in **Quality**,
switches faded twice in **Choose apps** during a recording, four pairs below the contrast minimum, and roles that had changed for screen readers.
All fixed in the commits that brought them, and the check now also reads `max-height`, `preferred-height` and declared durations.
