# Handoff: Reliability

**Updated**: 2026-12-26 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261225-232827-reliability`

## State

Phases 1 to 3 are done (T001 to T011), and T012 and T013 of phase 4. Tests now: Windows 1525 passed,
Linux 1506, none failed; fmt, clippy (both systems) and the release build (Windows) are clean.

## Baseline (T001, code of `566cb89`)

`cargo test --workspace`: Windows 1512 passed, 11 ignored; Linux 1493 passed, 10 ignored; none failed.
The number passed never drops.

## Done in the last session

- T013: `Pacer::new` and `Feeder::new` take a `tolerance`; `Output::tolerance` (`pipeline.rs`) gives
  `FILE_TOLERANCE` (100 ms) to a file and zero to the live, whose deadlines are today's.
- Five new tests. Without the tolerance in the deadline three fail; the other two hold the choice
  between file and live, and that a frame on time is sent at once.
- Until T016, Stop loses up to about 100 ms at the end when the source is still or stalled: those
  repeats wait for their deadline and `Recorder::stop` halts the feeder at once. Do not leave T016 out.

Before that:

- T012, the gate, passed: `mp4mux` waits for late video and loses nothing, whatever latency the inputs
  declare (research R4). T014 (the added `min-latency`) is dropped as not needed.
- The test, `a_file_keeps_everything_when_the_video_is_late`, is a unit test in
  `crates/record/src/pipeline.rs`: it pushes past the feeder, which would repeat the late frames
  today. It failed when the loss was forced (3 s bursts).

Before that:

- T008: `log::log_panics` (`app/src/log.rs`): thread, place, message and backtrace in one log line, then
  the default hook. The log writes to stderr without `eprint!`, whose panic would lock the hook.
- T009: `Server::start` returns `io::Result`; `Event::Bound` carries a `Refusal`, so a server that does
  not start shows "Live not started: <reason>". `examples/probe.rs` never started a server: no change.
- T010: `capture::set_option`, also for the screen capture's two options (research R8). It covers a
  value out of range and a property that cannot be written.
- T011: the parts' lock is taken as it is after a panic.
- Each of the five new tests was run once without its fix and failed (FR-027).

Before that:

- Phase 2: `Recorder::start_simulated` (`crates/record/src/pipeline.rs`) and `feeder::Time`, behind the
  feature `test-support`; a tap has its own in `tap.rs`. 50 of 50 under load:
  [measurements.md](measurements.md).
- The plan was approved, with the delay (not a refusal) past 20 wrong passwords a minute (FR-020).
- Both open questions answered (option A each) and recorded in the spec's Clarifications.
- [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
  [contracts/](contracts/) and [quickstart.md](quickstart.md). The sources the diagnosis cited from
  memory were opened, except the ones no decision here uses.
- Checked on the Linux PC: a blocked camera's name stays readable (research R10). Cleaned up after.

## Decisions

- The maintainer's decisions are in the spec's Clarifications.
- The agent's, open to correction, are in the plan's "Design decisions". The ones a user could notice:
  the audio follows the same 60 s as the picture; a device found in use stops the preview's tries, not
  a recording's.
- The maintainer asked about the third stream of one key: tab handover does not change. The limit is
  the server's, against programs that reuse a key; 2 because a handover overlaps for a moment.
- The uncommitted `docs/roadmap.md` hunks (UI review: #10e's mockup, #18, #19) are not part of this
  spec: never stage them here.

## Open questions

None. Not proven yet: modern standby, which no PC here has (plan step 10).

## Next step

T015 (the tap's depth given by the consumer), then T016 and T017. For T017, frames held back by
different times need more than `Time::Simulated`'s fixed delay: give each push its own arrival.

Local scripts, in `scratch/` (not in git): `r-check.sh` (quickstart part 1 on Windows, the test groups
side by side), `r-linux.sh <log>` (sends the branch's commits, tests and clippy on the Linux PC),
`r-load.sh` (the runs under load). Run the first two together, in the background: the release build
is the long part (about 2.5 min).
