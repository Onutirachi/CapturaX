# Contract: Stats (additions)

With `--stats`, while recording, one `[record]` line every 5 s beside the existing lines
(device preview contracts/stats.md); nothing changes in the others.

```text
[record] t=00:05:00 src=device enc=nvh264enc 1920x1080@60 kbps=12000 pushed=300 repeated=0 tapdrop=0 queue=1 size=451MB audio=mix,"System":1.000021,"HDMI (ezcap Live GAMER ULTRA)":0.999987
```

| Field | Meaning |
|---|---|
| `t` | Elapsed recording time (`HH:MM:SS`, as the footer) |
| `src` | `device`, `screen`, `window` or `portal` |
| `enc` | The encoder element |
| `pushed` | Frames pushed into the recording in the last 5 s, repeats included (expected: fps × 5) |
| `repeated` | Of those, repeats of the last frame (research R8) |
| `tapdrop` | Frames the tap's leaky queue dropped in the last 5 s (should be 0; SC-002) |
| `queue` | Buffers waiting before the encoder at the time of the line |
| `size` | File size in MB (10^6 bytes) |
| `audio` | `mix` then each source's track title in quotes with its follower ratio (research R2), `-` for a source with no tap; `audio=-` without audio tracks |

The `[loop]` line is unchanged; SC-001 compares it with and without a recording.
