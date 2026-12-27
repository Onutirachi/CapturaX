# Measurements: Compatibility

**Spec**: [spec.md](spec.md) | **How**: [quickstart.md](quickstart.md)

## The black first frame, in the test (T004, T005; FR-009, SC-004 first part)

2026-12-27, Windows, RTX 5070 Ti, GStreamer 1.28.8. The test
`fed_pictures_are_scaled_with_bars_and_follow_a_new_size` as T004 leaves it, 50 runs, 8 at once:

| Code | Passed |
|---|---|
| without the fix (the pipeline on a Direct3D 11 device of its own) | 0 of 50 |
| with the fix (the pipeline on the capture's device) | 50 of 50 |
| without the fix, pictures in system memory as the old test had them (the slow path) | 100 of 100 |

- **The slow path gives no black frame.** The test had a fault of its own: it pushed 30 pictures of the first size
  and went on to the second. On a busy PC the pipeline took its first picture after that, so the first frame was
  already the second size: x = 170 fell on its side bar and read as black, with the picture white in the middle (25
  of 240 diagnosed runs, 12 at once). The test now changes size only after it saw the first. No fallback is at risk.
- Real recordings: next section.

## The black first frame, in real recordings (T006; SC-004)

2026-12-27, Windows, RTX 5070 Ti, the AOC screen (1920 × 1080 at 144 Hz), H.264 on `nvh264enc`, no sound, the app in
the tray. 32 busy processes on 32 threads from 0.3 s before Start until the recording ran; the builds alternated, 25 at
a time. A frame is black when its brightest point is under 10 of 255. Script: `scratch/t006/run.py`.

| | `main` (`f1b4f1d`) | T005 |
|---|---|---|
| recorded | 50 | 50 |
| first frame black | **2** (147 and 6 black frames) | **0** |
| starts given up ("no frame within 5 s"), not among the 50 | 2 | 0 |
| capture playing → its first frame, median / worst | 22 ms / 1.80 s | 6 ms / 0.13 s |

- **It reaches users, by another way than the test's.** Both black recordings are the app's own black frame: the
  capture gave nothing within `FRAME_WAIT` (1 s), so the recording started without it. The test's fault (a black
  background in place of the picture) was seen in none of the 50.
- With T005 the first frame came at once every time, so that wait never ran out. The rule itself is unchanged: a
  screen that gives nothing for 1 s still starts black.
- One start given up followed the same late first frame; the other's log was not looked into. An earlier run, stopped
  by the script at its fourth `main` recording, had one more: 7.1 s between the first frame and the pipeline built,
  cause not known. T005 had none in 50 starts; so few cases do not prove that it cannot happen.
