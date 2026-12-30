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

After T036 the recording's **REC** tag became red, as FR-003 asks (it had stayed orange). The tests ran again on both systems with the
same numbers.

## The app in use, Windows (T036)

2026-12-30, release builds, `f449f26f` ("before") against this branch ("after"), window of 1100 × 700.

| Check | Result |
|---|---|
| Order of Tab | the same number of stops in the same order: the window, the 8 settings categories, Record's 3 and Stream's 4 |
| Mouse and keyboard | menus, segmented control, switch, port field, corner grid, popovers, wheel on the volume, notices, **Choose apps**, tabs; each change kept in the settings file |
| Theme changed with a panel, a menu and a notice open | everything follows at once |
| During a recording | **Quality**, **Source**, **Audio** and **Choose apps** locked, the volumes free, as before; the file is complete (5.3 MB) |
| During a live | the panel stays open to changes, the port in the settings is locked |
| A port out of range | the error border while typing, the last valid value after Enter, as before |
| 640 × 360, maximized, Portuguese | nothing cut that was not before |
| Settings saved by the build before | open the same, and the file stays identical |
| 125, 150 and 200 % | not on Windows, whose scale is the maintainer's; on Linux, below |
| Viewer page, a real live, Chrome and Firefox (headless) | password, a wrong password, video running, light, volume, settings, menu, light theme, 1000 × 600 and 390 × 700 |

Seen and not from this work, the same in the build before: the ring and tooltip of a toolbar select left behind a panel (now in #17). With
`--test-video` a recording of a screen stays empty and says the encoder is overloaded; with a real device it does not happen. **Assumed**:
because that option opens no sound, and the file waits for its sources.

## The preview, Windows (T038)

2026-12-30, `--test-video 1920x1080@<fps> --windowed --stats --no-audio`, **Lowest latency**, monitor of 144 Hz, runs in the order before,
before, after, before, after, after; 10 to 12 s each. "Open" is the settings panel with **Video background** changed every 0.8 s or so.

| Panel, FPS | `ready_ms` before | after | longest gap before | after | `repl` |
|---|---|---|---|---|---|
| Closed, 60 | 0.8, 0.7, 0.8 | 0.8, 0.8, 0.8 | 19.5, 18.7, 18.9 | 18.6, 18.9, 18.7 | 0 |
| Open, 60 | 0.8, 0.7, 0.8 | 0.8, 0.8, 0.8 | 18.8, 18.9, 19.1 | 18.6, 19.6, 18.4 | 0 |
| Closed, 144 | 0.7, 0.6, 0.6 | 0.7, 0.7, 0.6 | 10.4, 10.9, 10.6 | 10.0, 10.4, 10.1 | 0 |
| Open, 144 | 0.7, 0.6, 0.7 | 0.7, 0.6, 0.6 | 10.0, 10.3, 10.1 | 10.8, 10.5, 10.0 | 0 |

No worse than the build before (SC-007). Drawing the interface itself peaks higher with the panel open (3.4 to 4.3 ms against 1.8 to 2.2, the
median 0.8 against 0.7); no video frame was late or lost for it.

## Linux (T037, T039)

2026-12-30, CachyOS, KDE Plasma on Wayland, NVIDIA, monitor of 120 Hz, driven over SSH; window of 1100 × 700.

| Check | Result |
|---|---|
| Order of Tab | the same as the build before: the window, the 7 settings categories, Record's 3 and Stream's 4 |
| 125, 150 and 200 % (the desktop's scale) | the window, the docks and the settings panel sharp and whole, in English and Portuguese |
| The desktop's theme changed with the settings and a menu open | everything follows |
| A recording of a virtual camera | settings and audio locked, volumes free, **REC** and **Stop** red, file saved |
| Switch, port out of range, a live's start | as on Windows |

The preview, the same runs as on Windows (10 s each):

| Panel, FPS | `ready_ms` before | after | longest gap before | after | `repl` |
|---|---|---|---|---|---|
| Closed, 60 | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | 17.2, 17.5, 19.6 | 17.4, 17.6, 17.3 | 0 |
| Open, 60 | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | 17.1, 17.5, 17.4 | 17.2, 17.5, 17.3 | 0 |
| Closed, 120 | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | 9.0, 9.3, 8.8 | 8.8, 8.9, 9.0 | 0 |
| Open, 120 | 0.8, 0.8, 0.8 | 0.8, 0.8, 0.8 | 8.7, 8.8, 8.9 | 8.8, 8.7, 10.1 | 0 |

The medians are equal. One run of the six with the panel open and this build had a longest gap of 10.1 ms at 120 FPS, 1.2 ms above the
build before's; the other two are inside its range, and the build before had one of 19.6 at 60 FPS. No frame was replaced. The interface's
own drawing peaks at 4.9 to 7.9 ms with the panel open, against 2.2 to 3.5.
