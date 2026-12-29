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

## Linux checks (T031; SC-001, FR-013, FR-015, FR-022)

2026-12-29, CachyOS, PipeWire 1.6.12, Plasma 6.8.4 on Wayland, the release build of this branch.

**PipeWire restarted 10 times in one recording** (`systemctl --user restart pipewire pipewire-pulse wireplumber`, every 5 s; a virtual camera,
System with a 500 Hz tone, `paplay` as an app with 1000 Hz, the analog input). Silence in each track of the file, from the restart on:

| Track | Back | Silence |
|---|---|---|
| Mix, System, app | 10 of 10 | 1.0 to 1.1 s |
| input | 10 of 10 | 0.25 to 0.35 s |

No video frame lost, all tracks as long as the video. A first run, 7 s apart, gave the same for the app and the input.

**Inputs without a card** (null nodes made with `pactl`, a tone of 700 Hz into `Audio/Source/Virtual`, 1300 Hz into `Audio/Duplex`): each track has
its own tone at −34.6 dB and the other's at −62 dB or less. The system had made the virtual one its default, so the duplex was
recorded while another input was the default; the virtual one was not tried that way.

**Clipboard after quitting**, read by another program:

| | With the wait | Without it |
|---|---|---|
| Wayland, text | 6 of 6 | lost |
| Wayland, image, KDE's "Save images" on | 3 of 3 | lost |
| Wayland, image, "Save images" off (KDE's default) | not kept: KDE's choice | — |
| X11 (Xwayland), a small manager by the freedesktop protocol, text and image | both handed over | never asked |

A real X11 desktop with its own manager was not tried. The wait was 0.5 s.

**File dialog**: the real `kdialog --getopenfilename .` and `zenity --file-selection` open with the app's arguments; the order between the portal and
them, a cancel and none at all are tested against dialogs of the test's own. **Browse…** itself was not clicked.

## The pictures waiting for the encoder (T032; FR-016, FR-018, SC-004)

2026-12-29, Windows, 60 fps pushed in real time from system memory (`scratch/sf/sf_soak.rs`, not in git), against `main`.

| Run | Build | Lost | Most waiting |
|---|---|---|---|
| file, 1080p60, NVENC, 60 s | this / `main` | 0 / 0 of 3599 | 15 MB / 15 MB |
| file, 2160p60, NVENC, 60 s | this / `main` | 0 / 0 of 3599 | 74 MB / 74 MB |
| file, 2160p60, x264 held to 2 processor threads, 14 s | this | 549 of 839 | **199 MB** |
| the same | `main` | 392 of 839 | 746 MB |
| live, the same | this | 380 of 839 | 186 MB |

- **The encoder's start** loses nothing in a live: at most 6 pictures waited with NVENC and 2 with AMD's, at 1080p60 and 2160p60 (limit 15).
- **Size** at 2160p60 with NVENC, 25 s: 60.2 Mbps, for a target of 60.
- How late a device's first frame comes was not measured: the slots before it do not count as lost (T019), so it cannot give a false notice.

## The frame shown at 60 Hz in Lowest latency (T033; FR-011, SC-006)

2026-12-29, Windows, the AOC set to 60 Hz (temporarily), `main`'s build with settings of its own, `--test-video 1920x1080@120 --windowed --stats
--no-audio`, 70 s, the first 10 s dropped. `recv` 120, `pres` 60, `mode=mailbox`.

| | Median of the medians | Lowest and highest median |
|---|---|---|
| `ready_ms` (frame ready to present returned) | **20.8 ms** | 20.2 to 21.4 ms |

Inside the 17 to 25 ms that prove the fault (research R12): the frame is taken, then waits for the monitor. FR-011 is built (T034).
