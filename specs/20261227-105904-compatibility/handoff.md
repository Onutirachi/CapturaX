# Handoff: Compatibility

**Updated**: 2026-12-29 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261227-105904-compatibility`

## State

Implementation approved and started: T001 to T054 are done (T041a, T051a and T051b included).
T055: the agent's part is done, all passed; the maintainer's part is left.

## Baseline (T001, code of `f1b4f1d`)

`cargo test --workspace`: Windows 1659 passed, 11 ignored; Linux 1635 passed, 10 ignored; viewer 72; none failed. The
numbers never drop. After T020: Windows 1709, Linux 1676. After T024: Windows 1720, Linux 1685. After T025: Windows 1722, Linux 1687. After T026: Windows 1725, Linux 1690.
After T027: Windows 1726, Linux 1691. After T028: Windows 1729, Linux 1694. After T029: Windows 1730, Linux 1695.
After T030: Windows 1734, Linux 1699. After T031: Windows 1737, Linux 1702. After T032: Windows 1740, Linux 1705. After T033: Windows 1747, Linux 1712.
After T034: Windows 1753, Linux 1718. After T035: Windows 1755, Linux 1718. After T036: Windows 1756, Linux 1719. After T037: viewer 88. After T038: viewer 95. After T039: viewer 104. After T040: Windows 1757, Linux 1720. After T041: Windows 1764, Linux 1727. After T042: Windows 1768, Linux 1731. After T041a: Windows 1769, Linux 1732. After T051b: Windows 1777, Linux 1740. After T043: Windows 1782, Linux 1745. After T044: Windows 1788, Linux 1751. After T045: Windows 1794, Linux 1757. After T046: Windows 1796, Linux 1763. After T047: Windows 1799, Linux 1766. After T048: Windows 1799, Linux 1772. After T049: Windows 1799, Linux 1776. After T050: Windows 1800, Linux 1778. After T051: the same. After T052: Windows 1812, Linux 1792. After T053b: Windows 1813, Linux 1793 (1792 without Xvfb, as on that PC), viewer 109.

Binaries of `main` at `f1b4f1d` (T002), for T006 and the latency comparison:

- Windows: `D:\Arquivos\Projetos\CapturaX-main\target\release\capturax.exe`. Built in this repository's folder while
  its code was the same as `f1b4f1d`'s, then copied to the worktree.
- Linux: `~/Projetos/CapturaX-main/target/release/capturax`, built there.
- T005's Windows release, for T006: `scratch/bin/capturax-t005.exe`.

## Done in the last session

T055, the agent's part, with the maintainer away (their go for every foreground test, 2026-12-29): latency, 50 recordings under load, colors, cameras,
overload, uneven network, wide source, texts, locks and the earlier checks; all passed, no code changed. [measurements.md](measurements.md), "The
Windows half in the foreground".
Every finished task in [handoff-history.md](handoff-history.md).

## Decisions

- In the plan's "Design decisions". Taken by the agent, open to correction: surround quieter in stereo instead of
  distorting, HDR white at 240 of 255, Color standard shared by preview and Record.
- The comparison of the two graphics cards moved from the plan's step 4 to after step 5, to share one foreground
  session with HDR (T021).

- Taken by the agent in T010, open to correction: a live's peak is 4/3 of the bitrate (the bitrate itself on VA), so
  that peak and buffer together hold 1.5 (research R5); NVIDIA's `d3d12h264enc` is left out, also for recordings: it
  passes 3 times its bitrate. NVENC, first on that card, does not change.
- VA's bitrate was taken for the peak and is the target: its files were 1.5 times too big. Fixed, but neither VA nor
  QSV can be tried here (FR-032).

- Taken by the agent in T012, open to correction: the notice also comes for a start by a notice's **Try again** and by
  the toolbar's **Go live**, where the panel's warning is not seen either (FR-002a).
- Taken by the agent in T014, open to correction: an **Apply** is the same live, so the notice does not come again;
  a disk too slow to write also fills the encoder's queue and is told as an overload.
- Maintainer, from the mockups: the warning is an amber card (approved on `mockups/compatibility-card.html`); **Color
  standard** is a second group in the Color range menu (2A), a row under Color range in Record. That menu goes away
  in the UI review (roadmap #17).
- Taken by the agent in T016, open to correction: a live whose encoder changes at an **Apply** keeps its session's card.
- Maintainer, 2026-12-28 (FR-011): older interface's cameras open at their current size by themselves (T023); no In use and
  no Disconnected for them, accepted.

- Taken by the agent in T023, open to correction: the current size of those cameras is the existing **Auto source** mode; a
  saved device moves by name only from the older interface to the newer, never back (an unplugged camera must not become
  a program's camera), and not when two devices have its name.

- Taken by the agent in T024, open to correction: the input's own size, which V4L2 names beside the range, is offered
  too, common or not.

- Taken by the agent in T025, open to correction: `rayon` is a direct dependency now (it was already compiled for Slint).

- Maintainer, 2026-12-28 (FR-012): the automatic modes take no range's largest above 4096 × 2160 (`Mode::manual_only`); it stays
  in the list for a choice by hand. A size the device names has no limit.

- Taken by the agent in T030, open to correction: the Color range button names only the range, also with a standard chosen.
- Maintainer, 2026-12-28 (FR-013): Record's Color standard row is locked while a live uses the device ("In use by the live"),
  since a change there would change the live unseen. Its Color range row stays free: it is the recording's own.
- Taken by the agent in T032, open to correction: between two rates everything above half of the slower one is cut whole
  (FR-024 as written), which dulls the last treble (18 kHz about 5 dB down between 44.1 and 48 kHz); a longer filter would
  keep it, for more delay. At the same rate nothing is cut.

- Taken by the agent in T033, open to correction: without positions, 3 and 5 channels are taken as having no low-frequency one.
- Taken by the agent in T034, open to correction: a channel with no known place is left out when the layouts differ; mono in a
  surround output plays in the front pair only (it played in every speaker).
- Taken by the agent in T035, open to correction: a saved System or app that is unavailable keeps its track, silent, and its
  switch as saved; the volume and **Choose apps** leave the row, for the reason to fit.
- Maintainer, 2026-12-28 (FR-026), from `mockups/pipewire-title.html`: the panels show only the reason, **PipeWire required**, on
  System and the apps, without the title **Audio unavailable**, which stays in the toolbar's menu.
- Taken by the agent in T036, open to correction: the Record panel's Audio list now also follows inputs that come and go while
  it is open (Stream's did).

- Taken by the agent in T037, open to correction (FR-016 and contract rules 4 and 6 changed; the first ones failed the
  simulation): after a stall the page plays at 0.92 until the target is buffered, or jumps back once where the rate has no
  effect (iOS); the target goes down only when the last 30 s had data to spare for it.
- Taken by the agent in T038, open to correction (contract rules 8 to 10): a stop that ends in a slow viewer's skip or in a new
  load does not raise the target; a new load and a skip fill up to a raised target.

- Taken by the agent in T039, open to correction (contract, "Appending", rule 3): with nothing more than 1 s behind to remove, a
  full memory loads the live again at once.

- Taken by the agent in T041, open to correction: when the gateway does not answer and only one other router does, it is used
  without being asked its state.

- Taken by the agent in T042, open to correction (contract "Keeping"): this PC's own mapping answered with 718 is asked again
  every 60 s; a router with no IPv6 firewall service is not asked again; a renewal with no answer changes nothing on screen.

- Taken by the agent in T043, open to correction (contract "Keeping"): a new IPv4 searches for the router again, as Tailscale does; a
  live started with no IPv4 is told as no router and opens its port when there is one; an old opening not closed is tried again.

- Taken by the agent in T044, open to correction (contract "Lookup"): after a change of network during a live the lookup is made at
  once only while Access shows, else at the next showing or Copy link (constitution V); a failed lookup keeps the address known
  before; none is made when the router's own address is already a shared one.

- Maintainer, 2026-12-28 (FR-021, FR-030): the amber tag reads **VPN/CGNAT**, not **CGNAT**: a VPN gives the same sign, and the red
  **CGNAT** stays for the sure case.
- Taken by the agent in T045, open to correction: with the two addresses different, the IPv4 link keeps the router's; a refused
  IPv6 opening is still asked for every 60 s with the router's firewall off, since it may be turned on.

- Taken by the agent in T046, open to correction: while the panel is gone (it restarts), closing the window quits, since no
  icon would bring it back; a window already hidden stays so and the icon returns with the panel.
- Taken by the agent in T047, open to correction: a panel that comes within the 10 s ends the wait, also if it goes again; after
  the wait the window opens as by hand, Start in fullscreen included.

- Taken by the agent in T048, open to correction: PowerManagement joins the chain, since Xfce offers no other of its own that also
  stops its sleep; the portal is asked last, since its yes proves nothing.

- Taken by the agent in T049, open to correction: a portal whose backend failed (response 2) also leads to the next picker, as in
  Chromium; `pick_folder` answers "no picker" later instead of returning false, so the window never waits for the portal.

- Taken by the agent in T050, open to correction: a desktop with no portal at all is also told as having no global shortcuts.

- Maintainer, 2026-12-28: no other external port when the router's is taken (LIV-8): rare, left out, also of roadmap #10f. A new
  IPv4 on a router in secure mode may stay closed up to an hour (research R11, T043).

- Maintainer, 2026-12-28: T051a, before T052: the techniques approved only on earlier notes are compared again, our code
  against the sources. A sample of 21 claims of the last specs was checked that day: 20 hold; how Tailscale prefers the
  default gateway was confirmed only in part (it was not disproved). It found T041a.

- Maintainer, 2026-12-28 (T051b): what the comparison found goes here when it belongs to this spec, folded into its commits; the
  rest into a short spec right after this one (roadmap #10f).

- Maintainer, 2026-12-28: picking a program's file for its sound where the Linux portal has no file dialog (found in T049) goes to
  roadmap #10f.
- Taken by the agent in T051, open to correction: the new line is added under the estimated one, which stays, and is left out of the
  **Measured** display, which shows no estimate.

- Maintainer, 2026-12-28 (T052): the resampler's fault is fixed here though older; FR-010 holds from Windows 11 24H2 on, the limit told in the
  measurements and the pull request; Intel's live gets a limit for each frame, told as not tried.
- Taken by the agent in T052, open to correction: a reduced size is told also after a start from the panel when it is not the one the
  panel warned of; a screen that gives no picture for 4 s is opened the other way; the X11 hold's test runs in CI, which installs `xvfb`.
- Maintainer, 2026-12-28: OpenH264 stays though it passes FR-007's limit, as an exception written in FR-003 and FR-007; the pull request
  tells it.

- Maintainer, 2026-12-29: T053a through 16 bits, with the test's limit at 3; T053b's cause found and corrected in this spec.
- Taken by the agent in T053b, open to correction (contract rules 4, 11 and 12): a raised delay goes up another step when little is left ahead,
  before a stop; on an uneven network the page is a little further behind than before (Firefox about 0.25 s, simulated).

## Open questions

- Windows' UI Automation sees no control of the app (T055; older than this spec): where does it go? Recommended: its own roadmap entry, before
  the UI review (#17).
- The wide live's rough start in the browsers with no window (T055): look at it with the maintainer's part, in a normal Chrome window, before deciding.

## Next step

T055, the maintainer's part, about 5 minutes, the PS5 on and in a game: `python scratch/f55/voce.py` opens the app with the card and starts a live on
the local network, and prints the phone's link. To look at: the phone plays, with sound; Color standard's three values on the card (**Auto** and **BT.709**
should look the same); the preview's sound and an event sound (T032, T034). Closing the app ends it. Then T055 is marked and T056 follows.
The scripts of T055, each alone: `scratch/f55/` (`lat.py 60 3`, `color.py`, `netrun.py 180`, `wide.py <lang> <theme> [watch]`, `locks.py`, `load50.py 50`,
`overload2.py 1`, `nvcam.py`, `ck14.py <live|rate|sound|tray>`, `auto.py`). They run the app from `target/sbs/`, which the firewall already allows.
The release build of this code is `E:/capturax-target/release/capturax.exe`. The hardware tests again: `scratch/t054-hw.sh` (2 minutes; it names
the capture tests' program, whose hash changes with the code).
The page in real browsers with no window and drawn delays, side by side: `bash scratch/t053b/bench/many.sh <name> <dist folder in scratch/t053b>
<chrome|firefox> <vary|harsh|steps> <seconds> <seed>...`; simulated as Chrome behaves: `node scratch/t053b/sim2.mjs`.
The Linux checks are repeated with `bash scratch/l53/go.sh <script>` (`LG=en TH=light` for the other look): `color`, `conv`, `net
branch-both-vary-180`, `texts`, `lock`, `picker`, `cgnat`, `nosound`, `vivid`, `panel2`, `kde`; `net` and `lat` first need the builds in
`/tmp/cx-l53/main` and `/tmp/cx-l53/branch` there.
For T056's "not tried": Intel's limit for each frame, a card with a `@device:pnp:` path, HDR before 24H2, and Sway, where the screens stay on
only with the window in sight.
The whole working tree there, tests and clippy, with uncommitted code: `scratch/t052/linall.sh`; faults put in: `scratch/t052/mut.sh`.
The shortcuts there, with uncommitted code, faults put in and the app against the real portal: `scratch/t050/linux.sh`.
The folder dialog there, with uncommitted code, repeated and with faults put in: `scratch/t049/linux.sh` (quick); the real programs: `scratch/t049/real.sh`.
The display hold there, with uncommitted code, repeated and with faults put in: `scratch/t048/linux.sh`.
The app on private buses there: `scratch/t047-app.sh` (four starts side by side, about 25 s; run it through `timeout`, output to
a file). Each leaves an `xdg-desktop-portal-kde` behind, with a KDE shortcuts window: end those by their process id.
Watch: with all 32 threads kept busy, two NVENC tests (ignored ones, GPU) once had no `Finished` in 10 s, in the first run after
the build; not again in 13 runs. One of the two had not been changed. Cause not known.
The build folders in `target/` were deleted on 2026-12-28 (disk full); the app's settings and logs are in `target/kept/`.
Disk D: is a hard disk that nearly stops after much writing (5 MB/s, a build held for 15 minutes on 2026-12-28): build on the SSD
with `CARGO_TARGET_DIR=E:/capturax-target` (11 GB, already built; delete it when the spec is merged).
Simulation of the delay: `node scratch/t037-sim.mjs`; against the earlier code: `node scratch/t037-old.mjs`.
The page in Chrome or Firefox with no window and late pieces: `bash scratch/t038n/run.sh <chrome|firefox> <steady|late|gap|short|reload> 22
<dist> <log>`, both paths absolute (`D:/...`); many at once make Firefox stall at its start. The same with a full memory: `scratch/k39n/run.sh`, `<steady|late|full|twice|other>`.
Tools: `scratch/t022/feed.py` (feeds OBS's camera), `alias.ps1` (a second entry, removable).
Checks: `scratch/k-check3.sh <name>` (Windows, whole, clippy on E: too; with `CARGO_TARGET_DIR` set, about 3 minutes), `scratch/k-linux.sh <log>` (Linux, committed code only); both can run side by side; one
crate: `--target-dir target/k`; load runs: `scratch/k-load.sh`; real recordings under load: `scratch/t006/run.py`;
the app on the Linux PC with no sound: `scratch/t036-app.sh "<steps>"`.
Python: `C:/Users/clandini/AppData/Local/Python/bin/python`.
