# Quickstart: Code Structure

**Spec**: [spec.md](spec.md) | **Plan**: [plan.md](plan.md)

How to check this spec. Each code step is checked by the automated part; the regression pass and
the measurements run once, at the end, Linux half first (the card is there), then Windows after
the card moves once.

## 1. Automated (agent, every step)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings  > scratch/clippy.log 2>&1
cargo test --workspace                                 > scratch/test.log 2>&1
cargo build --workspace --release
```

Read only the end of each log and its `error`/`warning`/`FAILED`/`panicked` lines. On the Linux PC
the same commands run over SSH after a bundle pull (setup in the app-shell handoff).

Expected:

- Every test passes; none removed or weakened except moved with its code (SC-001 scenario 1). The
  test count never drops between steps; the handoff records it per step.
- `app/tests/feature_boundary.rs` passes: feature logic free of I/O, every `Event` variant used in
  its feature's tests, `App` with only allowed fields ([contracts/feature.md](contracts/feature.md),
  Checks).
- Record sync and tap gap tests may fail now and then under load (#10c): rerun, note in the handoff.

## 2. The boundary check fails when it should (SC-006, once)

In a scratch change (not committed), add `let _ = std::time::Instant::now();` to one feature's
`logic.rs`, and separately `use slint::ComponentHandle;`, and an `Event` variant with no test. Each
must fail `cargo test -p capturax --test feature_boundary` with a message that names the file and
the line. Discard the scratch change with the maintainer's ok (working rules: no discarding
command without asking) or by editing it back.

## 3. Measurements (end, per system; `main` and the branch back to back)

Build `main` at `8a2fa9d` and the branch's last commit side by side (two folders, the same
settings file copied into each).

### 3.1 Glass-to-glass latency (SC-002; maintainer films)

The method in [tools/latency/README.md](../../tools/latency/README.md): the card at 1080p60, the
PS5 or `flash.html` on the passthrough display, the preview fullscreen beside it, 25 s at 240 fps,
one clip per build. Analyze with `--path main` and `--path branch` into this spec's
`measurements/`. Pass: the branch's median is at most 2 ms above `main`'s.

The agent also logs `--stats` for each build during the clips (`ready_ms` per second) as a second
view of the same runs.

### 3.2 Recording and live with the preview (SC-001 scenario 4; agent, unattended)

For each build, twice: preview on the card, a recording of the card and a live of a screen (Windows)
or the portal screen (Linux) running together for 10 minutes, one local viewer page open, with
`--stats`. Compare the files' frame counts and gaps (ffprobe), the viewer's received chunks, the
recorder's and the live's drop counts and the preview's `ready_ms`. Pass: the branch's numbers lie
within the spread of the two `main` runs, or within it plus the same spread again when the two
`main` runs barely differ. The script cues the maintainer with a sound only if a step needs them.

## 4. Regression pass (SC-001; one complete pass per system)

Replay the acceptance steps of each earlier spec on the branch build, in this order, and write
each result (same as `main`, or the difference) in `measurements.md`:

| Spec | Steps |
|---|---|
| App shell | [quickstart](../20261104-112852-app-shell/quickstart.md) "Manual acceptance" |
| Device preview | [quickstart](../20261106-170507-device-preview/quickstart.md) "First checks", "Manual acceptance" |
| Preview audio | [quickstart](../20261113-103922-preview-audio/quickstart.md) "States and closing", "Acceptance" |
| Screenshot | [quickstart](../20261121-134830-screenshot/quickstart.md) "Manual checks" |
| Preview extras | [quickstart](../20261123-213544-preview-extras/quickstart.md) "Manual checks" |
| Recording | [quickstart](../20261126-171330-recording/quickstart.md) "Manual checks" |
| Direct link | [quickstart](../20261210-141616-direct-link/quickstart.md) "Network", "Manual acceptance" |
| Hardening | [quickstart](../20261215-012231-hardening/quickstart.md) "Manual" |

Who does what:

- **Agent**: everything that can be driven and checked without a person. On Linux, over SSH
  (`ydotool`, `spectacle`, KWin scripts, null sinks, ffprobe, the logs). On Windows, what runs
  unattended on the agent's own PC (logs, files, the viewer page in a headless browser).
- **Maintainer**: what needs eyes, ears or hands, grouped into one sitting per system and
  announced before it starts: the picture and sound, the tray, global hotkeys on Windows, the
  phone for the latency clips, unplugging the C920.

Where a step's result differs from `main`, check `main` again on the same PC before calling it a
regression (a device or the system may have changed since).

## 5. Done

- Linux half: §3 and §4 pass on CachyOS with the card.
- The card moves to the Windows PC (once).
- Windows half: §3 and §4 pass on Windows 11 with the card.
- CI is green on the branch (SC-007).
