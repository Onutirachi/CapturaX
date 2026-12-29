# Contract: Changed Interfaces Between Crates

Names are indicative; behavior is what counts. OS calls stay in `crates/platform` (constitution IV); feature logic
stays pure (`app/tests/feature_boundary.rs`).

| Crate | Interface | Behavior |
|---|---|---|
| `record` | `Encoder` | owns its name; carries `card`, `limit`, `low_power` |
| `record` | `fit(size, limit, live)` | the one place that reduces a size |
| `record` | statistics | frames pushed and lost at the encoder |
| `record` | `set_input_color(matrix, range)` | from the next frame on; the encoder is not restarted |
| `capture` | `open_fed` | what prepares the capture, on the session's worker, gives the Direct3D 11 context the pipeline gets before it plays |
| `capture` | `ColorChoice`, `Session::set_color` | range and standard; frames carry the result, `SessionEvent::Matrix` tells a change |
| `capture` | `modes_from_caps` | expands size ranges |
| `platform` | GPU capture | takes a card (LUID) or none for the default; gives its context; HDR handled inside, always 8-bit pictures out |
| `platform` | `cards()` | Windows: LUID, maker, name, for the log and the choice |
| `platform` | `app_sound() -> bool` | Windows build and last activation; true on Linux |
| `platform` | audio formats | carry the channel positions |
| `platform` | audio events | `NoSound(bool)`: connected with no input and no output (Linux) |
| `platform` | hold on the screens | same calls; tries every way (research R10) |
| `platform` | `pick_folder` | returns at once; the answer is a folder, cancelled, or no picker on this desktop |
| `platform` | tray on Linux | made with no panel; tells when one comes or goes |
| `platform` | hotkeys | window-only state says whether the desktop is the reason |
| `platform` | `default_gateway()` | IPv4 of the default route |
| `audio` | `Format` | with its layout; `Resampler` replaces `interpolate` for the bridge, the follower and the event sounds |

## Log lines

One line each: every card with its maker; each encoder candidate, kept or left out and why, with its card and
limit; a size reduced, from and to; the capture's card and the encoder's; the other way of capture tried, with the
first's error; HDR on or off with the white level; lost frames at the end; the router chosen and why; each try.
