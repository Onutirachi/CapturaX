# Handoff: Recording

**Updated**: 2026-12-01 23:30 | **Spec**: [spec.md](spec.md) | **Branch**: `feat/20261126-171330-recording`

## State

Phase 1 done; Phase 2's pure tasks T009–T013 are committed (one commit each), with fmt, clippy,
tests and `cargo deny` green on Windows and CachyOS. Next: T014–T015 (the pipeline with
`copy_to_plain` and its tests), then T016, T017.

## Done in the last session

- T009 (`1746ece`): `Recording` (`[recording]`), `AudioSource`, `KnownApp`, `record_mode` and
  `record_range` per device, with the contract's rules 1–6. `resolution`, `fps`, `bitrate` are
  `Option<u32>` (none = native/automatic), written as integers or `"native"`/`"auto"`; a number
  as text is read too. `[[recording.sources]]` and `[[recording.apps]]` entries are rebuilt on
  write (keys unknown inside an entry are not kept; the table's are).
- T010 (`ac8c392`): `auto_bitrate_kbps`, `gb_per_hour`, `file_name`. `crates/record::name` has
  its own `LocalTime` (fields only); app's `screenshot::LocalTime` makes the time, T017/T020
  convert.
- T011 (`895645c`): one candidate list for both systems (R4's two columns; each system registers
  only its own, so the boundary test needs no `cfg`). `probe_encoders` gives the validated list;
  `order` makes the table and `mark_failed` works on the validated list, so a failed encoder's
  next one takes its place (R4); contracts/record.md updated. The check runs
  `videotestsrc ! NV12 ! videoconvert ! enc` (`openh264enc` takes only I420). Real tables:
  Windows NVIDIA for H.264/HEVC/AV1 (AMF and `d3d12h264enc` also validate), 1.4 s in debug;
  CachyOS NVIDIA H.264 and HEVC, no AV1, 0.6 s. `cargo test -p capturax-record -- --ignored
  --nocapture` prints them. `va*` vendor: long name, else the presenting GPU's (untested: no VA
  encoder on either PC).
- T012 (`7783d34`): `Pacer` repeats after 1.5 intervals measured by **arrival** time, not pts (a
  card's frames reach the tap tens of ms after capture; by pts every frame would look late);
  repeats then keep the rate. `Feeder` pushes under its lock so repeats keep their order.
- T013 (`0503dc9`): `crates/audio::follower` (PI loop, ω = 0.015 rad/s critically damped, error
  low-passed over 10 s; restart past 100 ms off). Margins: 20 ppm for an hour peaks at 0.57 ms
  (limit 1 ms); ±2 ms jitter moves the ratio 2.8 ppm (limit 5). `Samples::on_input` gains
  `captured: Instant` (Windows `GetBuffer`'s QPC position; Linux `pw_stream_get_time` `now`
  minus delay), unused by the preview.

## Decisions

All in the code, the contract and the notes above.

## Open questions

None.

## Next step

T014 (pipeline): mind that the video convert must let `openh264enc` negotiate I420 (not force
NV12 when the encoder is Software openh264). The CachyOS clone has T009–T013 as uncommitted
files on `3c64d75`: send a new bundle and `git checkout -f -B` the branch before testing there.
