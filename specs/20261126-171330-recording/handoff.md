# Handoff: Recording

**Updated**: 2026-12-01 23:59 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's pure tasks T009–T015 are committed (one commit each), with fmt, clippy
and tests green on Windows and CachyOS (the CachyOS clone is now clean on the branch). `cargo
deny` fails on a new advisory unrelated to this work: RUSTSEC-2026-0543, `chrono` unmaintained,
through `i-slint-core` (no fix upstream; the maintainer decides whether to ignore it in
`deny.toml`). Next: T016, T017.

## Done in the last session

- T014 (`582cbc6`): `crates/record::pipeline` as research R3 draws it. `Plan` gains
  `input_format` (`system_parts` waits for T051); `Recorder::zero()` is the pipeline's base time
  (set by hand on the system clock), every pts is ns since it; `audio(i)` is an `Option`;
  `Started` = the first buffer out of the video parser (an encoder failing on its first frame
  gives `Failed(EncoderFailed)` first); `Failed` stops the pipeline and no `Finished` follows.
  Live `appsrc`s (leaky past 1 s, never block a tap; `min-latency` 0, `max-latency` 10 s, else
  `mp4mux`'s latency query fails), `audiomixer latency` 200 ms. Titles through `taginject`
  (escaped). `copy_to_plain(path, free_bytes, on_done)`: free space comes in from the app (no OS
  calls here); needs a `queue` per stream (the demuxer gives one track's fragment at a time and
  the mux deadlocks without). `Feeder::halt` before EOS. **x264 now uses
  `sliced-threads=true`** (research R4 updated): its frame threads held 47 frames on 32 threads,
  and a killed recording lost about 2 s (FR-029).
- T015 (`cb1943a`): `crates/record/tests/pipeline.rs`, 6 tests, about 30 s (the 1080p30 run is
  real time): tracks, order, titles, durations, limited range (BT.709 and BT.601), `Finished`
  28 ms after `stop()`, copy without `moof`, dropped copy, refused copy, killed file (≥ 3.9 s of
  5 s: the last fragment is lost by design), mute (track silent, mix = the loud source),
  openh264 (I420), unwritable folder.

## Decisions

All in the code, the contract and the notes above.

## Open questions

None.

## Next step

T016 (folder and free space in `crates/platform`), then T017 (the recording state machine; map
`Failed` while recording to `Finishing` and treat it as finished, since no `Finished` follows).
