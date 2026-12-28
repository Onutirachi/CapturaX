# Quickstart: Compatibility

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

How to check this spec. Part 1 runs at every step; the rest at the end, into `measurements.md`. The card stays on
the Windows PC. Whatever opens a window, plays sound, captures the screen or changes a display setting is grouped
and announced to the maintainer first.

## 1. Automated (agent, every step)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings  > scratch/clippy.log 2>&1
cargo test --workspace                                 > scratch/test.log 2>&1
cargo build --workspace --release
npm --prefix viewer test
```

The same on the Linux PC. Each fix's test is run once without it and must fail (FR-032).

| Covers | Tests |
|---|---|
| SC-001 | a 5120 × 1440 and a 7680 × 2160 source in every codec offered, 5 times each; `fit` over a table of sizes |
| FR-003 | the order from simulated registries: only low-power, a second card, two makers |
| FR-007 | noise encoded at each live setting: no 1 s window over 1.5 times |
| SC-004, first part | the roadmap's test, 50 runs, 8 at once |
| SC-005, SC-006 | caps with ranges; color bars through preview, still, recording and live with each standard |
| SC-007 | [viewer-delay](contracts/viewer-delay.md) |
| SC-008 | [router](contracts/router.md) |
| SC-009 | a tone per channel for 5.1, 7.1 and four channels; 15 kHz and ultrasound between 44.1, 48, 96 and 192 kHz |
| SC-010 | a session bus with each service missing |
| FR-010 | the curve's values: grays to 224 exact, white 240, rising to the end, hues kept |

## 2. Latency (SC-003; both systems)

`main` at `f1b4f1d` and the branch, back to back, 60 s, three runs each, with `--stats`: preview alone, and with a
recording. Limit: within 1 ms on the median of frame ready → presented and of the sound's waiting time. Windows:
the card, sound on `Voicemeeter VAIO3 Input`. Linux: a virtual camera and input.

## 3. By hand

| # | System | Check | Expected | Who |
|---|---|---|---|---|
| 1 | Windows | **before the fix**, 50 recordings of a screen on a loaded PC, first frames read | how many are black: whether it reaches users | agent |
| 2 | Windows | the same, after | 50 of 50 with the picture (SC-004) | agent |
| 3 | Windows | 60 s of a 1080p60 screen of each card, with each card's encoder, 4 runs | 0 lost (SC-002) | agent |
| 4 | Windows | HDR on for a virtual screen (no monitor has HDR; measurements.md, T021): record a page with grays, white and highlights; preview window on it | as FR-010 | agent |
| 5 | Windows | Camera (NVIDIA Broadcast) and a softcam: list, preview, record, live | SC-005 | agent |
| 6 | Windows | Color standard on the card, each value, all four outputs | follow at once; kept after a restart | agent; maintainer looks |
| 7 | Windows | a 1080p60 screen recorded while the encoder is overloaded | one notice | agent |
| 8 | Linux | `vivid` with HDMI inputs | sizes listed, picture | agent |
| 9 | Linux | app started with no panel, then the panel | no window; the icon comes | agent |
| 10 | Linux | portal's picker hidden, `zenity`, `kdialog`, none | next picker; the text | agent |
| 11 | Linux | PipeWire with sound turned off | "PipeWire required" | agent |
| 12 | both | a live through a slowed network, in Chrome and Firefox; the maintainer's phone | as SC-007; plays | agent; maintainer for the phone |
| 13 | both | new texts, both languages and themes | as FR-030 | agent |
| 14 | both | earlier specs' manual checks of the changed parts | the same (SC-011) | agent |

**Not tried on real hardware**, to be listed in the measurements: Intel encoders, a laptop, a real ultrawide
screen, a real HDR monitor, another capture card, surround from a console, two routers, CGNAT, Windows before 24H2, GNOME, Sway,
Hyprland and X11 window managers, unless the maintainer allows installing one on the Linux PC.

After a test: HDR off, softcam unregistered, `vivid` unloaded, PipeWire as before.
