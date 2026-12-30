# Research: Crash in the Recording Tests

States: **source** (opened in this work), **measured**, **assumed**. Opened on 2026-12-30.

## R1. What the failed run shows

**Measured**, from the logs of the 50 runs GitHub lists (73 Windows logs, every try):

- 36 tries ran `crates/record/tests/pipeline.rs`; one holds a crash code: run 52679958176, try 1, job 163031382520, `0xc0000005`.
- Its tests started at 04:44:31.799. `a_full_range_input_is_recorded_in_limited_range` ended at 32.932,
  `a_flash_and_a_beep_stay_together_in_a_live_stream` at 33.994, and cargo reported the crash at 34.012.
- With 4 processors the harness runs 4 tests at a time, by name. At work at the end, most likely: `a_dropped_copy…`,
  `a_flash_and_a_beep_pushed_together…`, `a_jittered_59_94_capture…` and `a_killed_recording…`, the last just starting. **Assumed**:
  the harness does not print the start of a test.
- The whole file takes 34 to 50 s there (49.5, 41.7, 44.1 and 34.5 s in four runs; mean 42 s).

Not a cause, only where to look first: one pipeline had just closed and another was opening while others ran.

## R2. Keeping a record of a crash on Windows

**Decision**: Windows Error Reporting's `LocalDumps`, set for the whole machine before the tests.

- **Source**, [Collecting User-Mode Dumps](https://learn.microsoft.com/en-us/windows/win32/wer/collecting-user-mode-dumps): the key is
  `HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps`; "Enabling the feature requires administrator privileges";
  `DumpType` 1 is mini, 2 full; `DumpCount` is 10 by default; the crashing process must be able to write in `DumpFolder`.
- **Source**, [GitHub-hosted runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners): "Windows virtual
  machines are configured to run as administrators with User Account Control (UAC) disabled."
- Other projects do the same in their GitHub checks (**source**, each at its `HEAD` of today):

| Project | File | What it does |
|---|---|---|
| Ruby `ff149dd412` | `.github/workflows/windows.yml:275` | `LocalDumps`, custom flags `0x1925`; "A dump carries part of the environment", so a token is taken from the tests' environment; uploads the dumps with the `.exe` and `.dll` |
| Ice `9edffec6b9` | `.github/workflows/ci.yml:340` | full dumps, read on the machine with `cdb.exe`, reports uploaded |
| TileDB `60e96ce32e` | `.github/workflows/build-windows.yml:80` | full dumps, kept 10 days |
| pnpm `0aa131242f` | `.github/workflows/pacquet-ci.yml:299` | Rust tests; `DumpType` 1, `DumpCount` 10, uploaded with the binary on failure |

- **Source**, pnpm's comment there: "WER writes no dump for a process whose error mode has SEM_NOGPFAULTERRORBOX", which a child
  inherits. Theirs came from Node. Our code does not set it (searched in `crates/` and `app/src`).
- **Measured** on GitHub's machine: `LocalDumps` alone kept nothing (run 52751959064, three crashes, no dump). A program started there
  has the error mode `0x8003`, which holds that flag (2). With it, no dump in 15 s, started directly or by cargo; with the mode cleared,
  a dump at once, in 3 of 3 (run 52752889014). Starting the Windows Error Reporting service changed nothing.
- So the test step takes that one flag away in its own shell before `cargo test`, and the tests inherit it. The other flags stay:
  they keep Windows from opening a dialog that nobody would close. pnpm does it with a small program between cargo and the tests.

**Alternatives**: ProcDump (one more program to download and to put around every test); our own handler inside the tests (runs in a
process already damaged, and WER does not support programs with their own crash reporting).

## R3. What the record holds

**Decision**: the mini type in the project's checks; the full type in the temporary repository.

**Measured** on the maintainer's PC with a small Rust program that crashes in a thread, dumps made and read by `cdbX64` of WinDbg:

| Dump | Size | Environment inside |
|---|---|---|
| mini (`/m`) | 52 KB | no |
| with data, handles, threads (`/mdhpt`) | 384 KB | yes |
| full (`/ma`) | 16.7 MB | yes |

The mini one gave the function and line of the fault and the stack of every thread, with their names. A test variable put in the
environment was the thing searched for. WER's own mini type, **measured** on GitHub's machine (run 52753150930): 1.9 to 2.0 MB, the
line of the crash in 3 of 3, 14 threads, and the known text of the environment in none. A failed check left no artifact, nor did a
pass. The new steps add up to about 10 s, most of it in the test step's shell. The threads' stacks are always inside, so a secret a test held in a local variable would be too: the
project's tests get none (`ci.yml` passes no secret to any step, read today).

The full type also shows the memory a pointer led to, which a fault of the "used after freed" kind needs. The temporary
repository has no secrets.

## R4. Reading it

- Our code: the test's `.exe` and `.pdb` are kept beside the dump (as Ruby and pnpm keep the binary). Without them only
  addresses are left.
- GStreamer: the installation here and in the CI has no `.pdb` (**measured**: 0 files). **Source**,
  [its download page](https://gstreamer.freedesktop.org/download/): `/TYPE=debug` installs "Runtime, development headers and debug
  symbols". The temporary repository uses it. For a dump of the project's checks, the same version's symbols are installed when it is read.
- **Measured**: that installation has 584 `.pdb` files (run 52752115522). That every plugin in the way has them is **assumed**: an [old message](https://lists.freedesktop.org/archives/gstreamer-devel/2019-September/072694.html)
  says some modules had none. Without them, the exported names and the caller's stack are left.

## R5. Running it 1,500 times

**Decision**: one job builds the tests once; 10 jobs run that same binary 150 times each and go on after any failure.

- **Source**, [limits](https://docs.github.com/en/actions/reference/limits): 20 jobs at the same time on the Free plan, 6 hours per
  job. The trial (run 52752115522) took 49.6 to 66.1 s a run, mean 55.8: 150 runs take about 2 h 20, 2 h 45 at the slowest.
- **Source**, runners page above: "free and unlimited on public repositories"; `windows-latest` there has 4 processors and 16 GB,
  while a private repository's has 2. So the repository must be public.
- One binary for all: every dump matches the same `.pdb`, and one compilation is enough.
- A run is counted by its exit code: passed, a check failed (101), or crashed (any other). A failed check is written down and
  counts as a run without a crash.

With `n` runs and none crashed, a crash of rate `p` would have shown with probability `1 − (1 − p)^n`: for 1,500 and 1 in 300, 99.3%.

**Alternatives**: a virtual machine on the maintainer's PC (occupies it for a day); repeating only the first tests (faster, but a
guess about which ones matter, and 27 such runs here showed nothing).

## R6. Making a hidden fault show

**Decision**: one extra machine runs the file with full page heap on, beside the 1,500 and not counted in them.

- **Source**, [GFlags and PageHeap](https://learn.microsoft.com/en-us/windows-hardware/drivers/debugger/gflags-and-pageheap): it "places
  an inaccessible page at the end of each allocation so that the program stops immediately if it accesses memory beyond the
  allocation", and "its widespread use can cause system memory shortages".
- A fault it shows is a real one, but may not be *this* crash: the two stacks are compared before saying so.
- **Measured** in the trial: `gflags /p` shows "page heap enabled with flags (full traces )", and the whole file passed with it in 92.5 s.
- **Assumed**: that GStreamer's memory comes from the system's heap. If not, this part shows only our own faults and other libraries'.

## R7. Known reports in GStreamer

- The app and the CI use 1.28.8; 1.28.9 and 1.28.10 exist. **Source**, the [release notes](https://gstreamer.freedesktop.org/releases/1.28/):
  read by the words crash, race, thread and use-after-free. Nothing names what these tests do. The nearest,
  `audioconvert: Fix crash when setting mix-matrix property`, is about a property our code does not set (searched in `crates/`).
- Titles of the issues opened since June 2025, searched for crashes in the muxer, mixer and encoder used here: none that fits.
- This is a search without a stack, so it proves little. It is done again with the names the dump gives.
- An update of GStreamer is not tried blindly: a crash this rare would seem fixed by any change.

## R8. After the cause is found

The fix cannot be designed now. The rule is in the plan: diagnosis, then the plan's update and the maintainer's approval, then the fix.

SC-002 needs about 4.6 runs for each run the crash takes to appear. On 10 machines: 460 runs for 1 in 100 (32 min), 1,380 for 1 in 300
(1 h 40), 6,900 for 1 in 1,500 (8 h). A test that makes the fault happen every time (FR-008) shortens this.
