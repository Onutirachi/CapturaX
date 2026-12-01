# Contract: Stats (additions)

With `--stats`, while recording, one `[record]` line every 5 s beside the existing lines
(device preview contracts/stats.md); nothing changes in the others.

```text
[record] t=00:05:00 src=device enc=nvh264enc 1920x1080@60 kbps=12000 pushed=300 repeated=0 tapdrop=0 queue=1 size=451MB audio=mix,system:1.000021,card:0.999987
```

| Field | Meaning |
|---|---|
| `t` | Elapsed recording time |
| `src` | `device`, `screen`, `window` or `portal` |
| `enc` | The encoder element |
| `pushed` | Frames pushed into the recording in the last 5 s (expected: fps × 5) |
| `repeated` | Of those, repeats of the last frame (research R8) |
| `tapdrop` | Frames the tap's leaky queue dropped (should be 0; SC-002) |
| `queue` | Buffers waiting before the encoder at the time of the line |
| `size` | File size |
| `audio` | Each track's title, and each source's follower ratio (research R2) |

The `[loop]` line is unchanged; SC-001 compares it with and without a recording.
