# Contract: Changed Interfaces Between Crates

Names are indicative; behavior is what counts. Platform code stays in `crates/platform`
(constitution IV), and feature logic stays pure (`app/tests/feature_boundary.rs`).

| Crate | Interface | Behavior |
|---|---|---|
| `platform` | `suspended() -> Duration` | time the PC spent suspended since the first call, made at start; only grows; a paused app does not change it. Reaches the logic as data, like `uptime` today |
| `platform` | `blocked_cameras() -> Vec<{node, id, name}>` | Linux: capture nodes that exist but refuse this user; `id` is the one the capture gives the device, to know the wanted one. Windows: empty (its Blocked comes from the privacy switch) |
| `platform` | tray | same functions and events as today; on Windows the icon and menu run on a thread of their own. Dropping it removes the icon before returning |
| `platform` | audio events | new `Connected(bool)` (Linux) |
| `platform` | audio errors | new `Reset` ([data-model](../data-model.md)) |
| `capture` | session error | carries the moment of the failure and whether a first frame had come |
| `capture` | tap depth | given by the consumer: 2 for the live, 100 ms of frames (2 to 32) for a file, at the open session's rate (twice it for a screen) |
| `record` | encoder failure | says whether it repeats |
| `record` | start of a recording or a live | takes an encoder to skip, or none |
| `record` | `test-support` feature | simulated time for the feeder and non-live, blocking sources; dev-dependencies only |
| `live` | `Server::start` | returns `Result` |
| `app` | notices' **Try again** for an encoder failure | an event of its own, not Start's or Go live's |

## Log lines

One line each, in the log file: a panic (thread, message, place, backtrace); a skipped property (element,
property, value); an encoder failure (encoder, repeats or passing, GStreamer's debug text); each
reconnection's start, tries and end (device id as today's lines give it).
