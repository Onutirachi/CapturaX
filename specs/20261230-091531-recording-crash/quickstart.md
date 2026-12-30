# Quickstart: Checking This Spec

Everything runs on GitHub's machines. Nothing here opens a window or plays a sound on the maintainer's PC.

## 1. The record works (temporary repository)

1. A test that crashes on purpose, inside a running pipeline, three times, and one that aborts. Expected: red, one artifact each time, and `cdb` shows the
   line that crashed (SC-003).
2. Two variables with known texts in the test's environment, one of them first by name. Expected: neither they nor the machine's own
   variables are in any dump, as ASCII or UTF-16 (FR-011).
3. A test that only fails its check. Expected: red, no artifact.
4. A run with no failure. Expected: no artifact; the new steps take under 1 minute (SC-004).

## 2. The search

1. A trial: 2 machines, 3 runs each. Expected: a table with 6 results, and the time of each.
2. The whole: 10 machines, 150 runs each, and one with page heap (research R6). Expected: 1,500 results counted, every crash with its dump.

## 3. The end

- Crash found: the diagnosis in `research.md`, then the plan's gate.
- Not found: the count written in `research.md`, and the roadmap says what to do when a record appears (FR-004).
- `cargo test --workspace` passes on Windows and Linux in the pull request (SC-005).
