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

- **RUSTSEC-2026-0740**, published the same day while the last checks ran, made the check fail: `zbus` 5.19.1 to 5.19.2 and 6.9.0 to 6.10.0, its fixed
  versions, and what they bring. The check caught a new advisory by itself; the tests are the same on both systems.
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

## The preview against `main` on Windows (T035; FR-011, SC-006)

2026-12-29, release builds, `--test-video 1920x1080@<fps> --windowed --stats --no-audio`, Lowest latency, the AOC, the first 5 s dropped, the two
builds alternated. Median of the `ready_ms` medians:

| Run | This | `main` |
|---|---|---|
| 120 FPS on 60 Hz, 36 s, first pair | **5.2 ms** | 18.7 ms |
| 120 FPS on 60 Hz, 36 s, second pair | **2.5 ms** | 22.4 ms |
| 60 FPS on 60 Hz, 62 s | 0.7 ms | 0.7 ms |
| 60 FPS on 144 Hz, 28 s | 0.6 ms | 0.6 ms |
| 60 FPS on 144 Hz while recording that screen, 25 s | 0.6 ms | 0.6 ms |

`pres` is 60 in every run and `repl` 60 at 120 FPS on both builds: no more lost frames. The longest gap between frames is the same (17.3 and 19.2 ms
against 17.1 and 19.2). The gain is over 1 ms, so FR-011 stays. Both recordings lost 0 of 3577 frames. A 60 FPS source on 60 Hz gains nothing here.

**The card at 1080p60 with its sound** (muted, the default output, Voicemeeter's), 22 s, twice each, alternated:

| | This | `main` |
|---|---|---|
| `ready_ms` | 0.7 / 0.7 ms | 0.7 / 0.7 ms |
| Sound's `wait_ms` | 11.0 / 10.6 ms | 10.9 / 10.4 ms |

One run of this build had one gap of 92 ms: 5 frames did not arrive (`recv` 55) and the card's sound had a gap of 80 ms in the same moment, so it came
before the preview; the other 15 seconds of that run and the other run had none.

**4K at 144 FPS** could not be tried: the test source gives 45 a second at that size. There `ready_ms`, copy and drawing included, is 1.2 to 1.3 ms on both
builds, of the 6.9 ms between two refreshes at 144 Hz; that the copy after the wait fits at such a rate is reasoned, not measured.

## A covered window without the interval (T035; FR-010)

`full_rate -- window <title> 144 <s> no-interval` on a window of another program, the mouse moving over it all the time. A still window gives a
picture only when the pointer in it moves:

| | Pictures a second |
|---|---|
| Still window, its program in front | 50 |
| The same, another program's window covering it | **0**: the pointer is not captured |
| Window that changes, covered | 48 |

This Windows has the interval; leaving it out is the nearest to an older one.

## The page when the live is full (T035; FR-003, FR-004)

The real server fed the tests' stream, its times growing, behind a proxy that cuts the page's connections; then 128 connections with a valid key take
every place for 13 s. Real Chrome and Firefox, headless, new profiles (`scratch/sf/full.mjs`, not in git).

| | Refused (`503`): stream, updates | Playing again after the places were freed |
|---|---|---|
| Chrome | 4, 4 | 8.2 s, updates 5.8 s |
| Firefox | 4, 4 | 7.7 s, updates 6.3 s |

No reload; the video's time grows again in both. The waits grow from about 2 s, as the server asks.

## Never tried on a real system or device (FR-026)

Tested only by simulation or read from the sources:

- Windows before 11 24H2: our own capture of a window there, and its pointer (FR-010). Only the capture without the interval was tried.
- A capture option that Windows refuses (FR-009).
- A Linux portal that answers with several streams (FR-008).
- A sound device with a wrong clock (FR-012), and one that refuses exclusive mode (FR-014).
- A router that answers only when asked directly, one that refuses a renewal, and one that changes its address during a live (FR-019, FR-020).
- A capture device that fails with another error after No signal (FR-001).
- A real X11 desktop with its own clipboard manager (FR-022); Xwayland with a small manager was.
- **Browse…** clicked on Linux without the portal's dialog (FR-015); the programs' dialogs were opened with the app's arguments.

## The preview against `main` on Linux (T036; SC-006)

2026-12-29, the Linux PC (RTX 3050, Vulkan, `mailbox`, KDE Wayland), release builds, `--test-video 1920x1080@<fps> --windowed --stats --no-audio`,
the first 5 s dropped, the builds alternated, the monitor back at 120 Hz after.

| Run | `ready_ms` this / `main` | Longest gap this / `main` | `repl` |
|---|---|---|---|
| 120 FPS on 60 Hz, 24 s, twice | 0.7 / 0.8 ms | 8.6 / 8.8 ms | 0 / 0 |
| 60 FPS on 60 Hz, 24 s | 0.8 / 0.8 ms | 17.1 / 17.0 ms | 0 / 0 |
| 60 FPS on 120 Hz, 20 s | 0.8 / 0.8 ms | 17.9 / 17.3 ms | 0 / 0 |

Mailbox does not wait there (120 presents a second on 60 Hz), so FR-011 has nothing to gain: research R12's assumption holds on this card. The
Linux preview's sound code is the same as `main`'s; its waiting time was not measured again.

## The comparison with the sources (T037)

Two agents that did not write the code read it against the sources, with no conclusions given. Corrected, each in its own commit, with a test
unless said:

- FR-005: a settings file left in a read-only application folder that cannot be read (root's, say) kept the user's own from loading and saving.
- FR-007: a start while a quit waits for the recording or the live (up to 5 s) was told that the window was shown. No test: it is in the app's loop.
- FR-007: a running instance that may not be asked (run as administrator) was tried again for 20 s; now once.
- FR-010: a window whose capture ended before its first picture went to GStreamer's capture for the rest of the recording; now only one that
  does not start.
- FR-020: an opening left to close was still closed when the router gave its number again to the PC's new address.

Looked at and left:

- FR-013, a duplex node that cannot be linked recording the default microphone: not so. A duplex made without the adapter gives our own format
  error. `node.dont-fallback`, tried for it, broke a virtual input that works ("defined target not found"), so it is not used.
- FR-012: a sound input always a little under 200 ms late counts as good and has no margin before silence fills it. As FR-012 asks; no such device seen.
- FR-016: the 200 MB are counted on the picture's size without the graphics card's row padding, about 0.2 MB at 1080p.

Now known from the sources: KDE's portal with the fault of FR-008 is still in Ubuntu 22.04's release; an image acquired and not presented makes the
next one wait up to 1 s on DX12, and no path does so.
