# Measurements: Reliability

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## Tests on simulated time (T007, FR-026, SC-008; 2026-12-26, code of T006)

The four tests are the two flash and beep ones, the thirty seconds of 1080p30, and the audio gap one.

| Check | Windows (32 logical processors) |
|---|---|
| 50 runs of the four, one busy process per logical processor | 50 of 50 (200 tests passed, 0 failed), 147 s; the runs went in 5 series side by side, so the load was above the one asked |
| Sound moved 50 ms (scratch edit in `push_samples`) | the four fail: beep at +50.0 ms with the flash at +0.0 ms, in the file and in the live; the thirty seconds' sound ends at 30.050 s; the gap starts at 1060 ms |
| Time of the record crate's three, alone | 5.5 s (the thirty seconds alone took over 30 s before) |

Two checks got stricter, as their old margins (100 and 250 ms) let a 50 ms shift through: on simulated
time every track of the thirty seconds ends within one AAC packet (21 ms) of 30 s, with 900 frames, 0
repeated and 0 dropped; and the gap's edges are at their own times (1000 to 1030 ms, 1970 to 2010 ms).

The Linux half (T049, 2026-12-26, code of T048, 8 logical processors), run the same way:

| Check | Linux |
|---|---|
| 50 runs of the four, one busy process per logical processor | 50 of 50 (200 tests passed, 0 failed), 319 s, also in 5 series side by side |
| Sound moved 50 ms (the same scratch edit) | the four fail, with the same numbers as on Windows |

## Tray menu open (SC-007)

Quickstart step 5, Windows, 2026-12-26, T048's release build, the C920 at 1080p (15 fps in the room's
light), a preview and a 30 fps recording of it, the real tray menu open.

| Check | Result |
|---|---|
| Menu open for 30.0 s | open all the time; the main window's slowest answer 1 ms; the preview never left Playing |
| The file, 34.1 s | video step 33.3 ms, sound step 21.3 ms, first to last: no gap |
| Record key with the menu still open | the recording stopped and was saved at once; the menu kept **Parar gravação**, and showed **Gravar** when opened again |
| `WM_CANCELMODE` on the open menu | closed |
| **Sair** clicked in the menu | the app quit, exit code 0, in 1.2 s |

A first run did not count for the 30 s: a click of the maintainer closed the menu.

## Latency (SC-004)

### Linux half (T050, quickstart step 3, 2026-12-26)

RTX 3050, CachyOS, release builds of `566cb89` (`main`) and `2cde289` (the branch), interleaved, 60 s
counted per run, three runs each. A virtual camera at 1920x1080 YUY2, a virtual input playing a tone,
a null sink as the output, presentation Lowest latency. Each cell: the medians of the three runs, in ms.

| Number | Scenario | `main` | Branch | Result |
|---|---|---|---|---|
| Frame ready → presented (`ready_ms`) | preview alone | 1.0, 1.0, 1.0 | 1.0, 1.0, 1.0 | pass |
| | with a recording | 1.3, 1.3, 1.3 | 1.2, 1.3, 1.3 | pass |
| | with a live | 1.1, 1.1, 1.1 | 1.1, 1.1, 1.1 | pass |
| The sound's waiting time (`wait_ms`) | all three | 4.8 in all 9 | 4.8 in all 9 | pass |
| The live's encoded frame delay | with a live | 112.0, 112.2, 112.5 | 112.1, 111.9, 112.6 | pass |

Every frame received was presented, with no sound gap, in all 18 runs.

- The app logs no encoded frame delay, so it is measured from outside: the virtual camera writes the PC's
  time into each frame, a headless viewer on the same PC notes when each part of `/live.mp4` arrives, and
  the delay is that time minus the one in the part's last frame (521 parts per run). It includes the
  virtual camera, the 100 ms parts and the wait for their sound, the same in both builds; it is not the
  delay a viewer sees. Over every frame of each part: 154.3 to 154.5 on `main`, 154.2 to 154.8 on the branch.
- The camera runs at 59.9 fps against the live's 60, so each run meets every phase between the two.
- Both builds share one `target/` on that PC, and cargo then reused `main`'s crates in the branch (it did
  not compile): touch the sources of each before its build. The measured builds were made so.

Scripts and logs: `scratch/t050/` (`run.sh`, `cam.py`, `viewer.py`, `analyze.py`), not in git.
