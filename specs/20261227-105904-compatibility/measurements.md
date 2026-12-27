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
- Not yet known: whether real recordings start black (T006).
