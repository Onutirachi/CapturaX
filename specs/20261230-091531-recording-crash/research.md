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

**Decision**: stacks, threads and unloaded modules (`CustomDumpFlags` 0x1020) in the project's checks; the full type in the temporary
repository.

**Measured** on the maintainer's PC with a small Rust program that crashes in a thread, dumps made and read by `cdbX64` of WinDbg:

| Dump | Size | Environment inside |
|---|---|---|
| mini (`/m`) | 52 KB | no |
| with data, handles, threads (`/mdhpt`) | 384 KB | yes |
| full (`/ma`) | 16.7 MB | yes |

The mini one gave the function and line of the fault and the stack of every thread, with their names. A test variable put in the
environment was the thing searched for.

WER's own mini type (`DumpType` 1) is not that mini one. **Measured** in the records of run 52753150930: its flags are 0x121, and part of
the environment is inside (`GITHUB_REPOSITORY`, `CARGO_MANIFEST_DIR`…). The environment is sorted by name and the record cuts it, so a
search for one known text, `KNOWN_TEXT`, missed it; the independent review (T014) found it. **Source**, Microsoft's LocalDumps page (R2):
the custom flags are used when `DumpType` is 0.

**Measured** with 0x1020 on GitHub's machine (run 52778444287): 82 to 117 KB; the line of the crash in 3 of 3, and in an abort
(`0xc0000409`); 14 threads, each read to its start; no variable of the environment, as ASCII or UTF-16, with one known text named to come
first. A failed check left no artifact, nor did a pass. In the first proof the new steps added about 10 s, most of it in the test
step's shell. The threads' stacks are always inside, so a secret a test held in a local variable would be too: the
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

**The search, measured** (run 52753951368, 2026-12-30, image `windows-2025-vs2026` 20261213.340.1, the same as the crashed run's):

| Machines | Runs | Passed | A check failed | Crashed | Mean |
|---|---|---|---|---|---|
| 10, normal | 1,500 | 1,493 | 7 | **0** | 42.6 s |
| 1, page heap | 100 | 99 | 1 | **0** | 78 s |

Each machine first proved its own record with a crash on purpose (11 of 11), so a crash would have been kept.

The checks that failed, all by time (`crates/record/tests/pipeline.rs`; not this crash, spec's Out of Scope):

| Test | Times | Message |
|---|---|---|
| `a_jittered_59_94_capture_copies_with_one_sample_description` | 4 | the video ends at 10.183 (twice), 10.200 and 10.317 s, recorded 10 s; 0.1 s allowed |
| `a_dropped_copy_leaves_the_recording` | 2, and 1 with page heap | the video ends at 2.100 s, recorded 2 s; 0.1 s allowed |
| `parts_join_and_leave_while_recording` | 1 | no `Finished` within 2 s |

About 1 run in 200 goes red by them. Their cause was not looked for; their place is the roadmap's #20.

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

## R8. Diagnosis

**Not found** (FR-004). The crash did not come back in 1,500 runs, nor in 100 with page heap. There is no stack, so neither the fault nor
whose it is can be told, and whether the app can reach it stays unknown (FR-003).

What the count says, calculated: with no crash in 1,500 runs, a rate above 1 in 500 is ruled out with 95% confidence, and above 1 in 300
with 99.3%, **for runs like these**. What it does not say:

- The project's checks crashed once in 36 tries. At 1 in 300, one or more in 36 has a chance of 11%; at 1 in 500, 7%. Bad luck is
  possible, but so is a condition the search did not have.
- Known differences: in the checks the file runs once on a new machine, just after the other crates' tests, while here only 11 of the
  1,600 runs were a machine's first; GStreamer was installed with its symbols here; and full dumps were on. Nothing shows that
  one of them matters.
- Every run of the project's checks from now on has the original conditions, with the record on (R2).

When a record appears: read it as the README says, install that GStreamer version's symbols (R4), look for the names in GStreamer's
reports (R7), and open a spec by the roadmap's #23.

### Had it been found

The rule was in the plan: diagnosis, then the plan's update and the maintainer's approval, then the fix.

SC-002 needs about 4.6 runs for each run the crash takes to appear. On 10 machines: 460 runs for 1 in 100 (32 min), 1,380 for 1 in 300
(1 h 40), 6,900 for 1 in 1,500 (8 h). A test that makes the fault happen every time (FR-008) shortens this.
