# Contract: Stats (additions)

With `--stats`, during a live, one `[live]` line every 5 s beside the existing lines (the
recording's contracts/stats.md); nothing changes in the others.

```text
[live] t=00:05:00 src=device enc=nvh264enc 1920x1080@60 kbps=6000 pushed=300 repeated=0 tapdrop=0 queue=1 chunks=50 out=12.4Mbps viewers=2 skips=0 audio=mix,"HDMI (ezcap Live GAMER ULTRA)":0.999987
```

| Field | Meaning |
|---|---|
| `t` | Elapsed live time (`HH:MM:SS`, as the footer) |
| `src`, `enc`, `pushed`, `repeated`, `tapdrop`, `queue`, `audio` | as the `[record]` line |
| `chunks` | Chunks out of the muxer in the last 5 s (expected about 50 at 100 ms) |
| `out` | Bytes sent to all viewers in the last 5 s, as Mbps |
| `viewers` | The count at the time of the line |
| `skips` | Times a slow viewer skipped to the next key chunk in the last 5 s (research R6) |

SC-001 compares the `[loop]` lines with and without a live; SC-002's frame counts come from the
page's `getVideoPlaybackQuality` (quickstart).
