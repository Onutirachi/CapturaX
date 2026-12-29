# Contract: Reconnection

How a lost device comes back, for every consumer. Fields and transitions:
[data-model.md](../data-model.md). Feature rules (events, notes, `next_wake`) are the code structure
spec's [feature contract](../../20261221-204822-code-structure/contracts/feature.md).

## Who does what

| Part | Does | Does not |
|---|---|---|
| Hub (`services/sources.rs`) | one session per device; reopens a lost one with all its taps; says if a device is lost | decide when |
| `device_source` logic | owns the Reconnection records and their timer | open devices |
| `preview` logic | shows the state; opens through the hub when told | keep a timer for tries |
| `recording`, `live` | hold the last frame; the recording counts source missing from the failure, not from its report | ask for a reopening |

## Order of one try

1. The timer in `device_source`'s `next_wake` is due, or the user pressed **Try again**.
2. A note goes to the preview. If it waits for this device, it opens it through the hub.
3. The note then goes to `device_source`, which asks the hub to reopen the device **only if it is
   still lost**.
4. The result comes back as today's session event: recording, live, then preview.

The preview takes a try only while it shows **Reconnecting**. Once it stopped waiting, a try is the
hub's alone; the first frame of a device that comes back that way is told to the preview, which joins
the session.

Step 3 after step 2 is what guarantees a single reopening (FR-007).

## Rules to test

1. An error from a session with no first frame starts nothing, unless the device was already lost without
   a record: after No signal (the preview still shows it, or a recording or a live misses the device) or
   after it left and was listed again. The first such error starts a **new** record, with its own 60 s for
   the preview, which shows **Reconnecting** (source fixes FR-001). No signal itself keeps its own loop.
2. Tries at 1, 3, 8, 13 s… after the failure (steps of 1, 2, 5, 5), when each try fails at once.
3. The preview gives up at 60 s; with a recording the tries go on, and a later success returns to both.
4. `Removed` ends the record at any moment, before or after 1 s.
5. In use: the preview stops, a recording goes on.
6. Another device, another mode or Hide ends the preview's part only.
7. For any sequence of the events above, the hub never has two openings of one device at once.
8. A device that plays one frame and fails, again and again, is never tried more than once a second.
9. A failure from before a wake, told after it, counts from the wake: tries and the preview's 60 s.

## Audio (Windows)

The same backoff per side, inside `preview_audio`, with `ReopenInput` and `ReopenOutput`. Inputs held by
a recording or a live use it in `inputs`, with no limit. Input and output never wait for each other.

On both systems a System or app capture that fails is opened again on the same tap at the same steps,
without limit, by `inputs` (source fixes FR-002); silence fills the gap. `Unsupported` is never tried again.
