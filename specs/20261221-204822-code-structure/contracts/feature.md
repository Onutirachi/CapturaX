# Contract: Feature and Router

**Spec**: [../spec.md](../spec.md) | **Data model**: [../data-model.md](../data-model.md)

The internal contract every feature follows (FR-003, FR-011) and the router's guarantees (FR-008).
The shapes below are the contract; exact generic bounds are the implementation's.

## Feature logic

```rust
// app/src/core/mod.rs
pub trait Logic {
    type Event;
    type Command;
    type Edit;

    /// Decides. Pure: reads only `ctx`, changes only `self`.
    fn handle(&mut self, event: Self::Event, ctx: &Ctx) -> Vec<Out<Self::Command, Self::Edit>>;

    /// The next time this feature needs a `Tick`; `None` when it waits for nothing.
    fn next_wake(&self) -> Option<Instant> { None }

    /// Writes this feature's part of the facts other features may read.
    fn publish(&self, _facts: &mut Facts) {}

    /// Whether the app may exit now (after `Event::Quit` was handled). Default: yes.
    fn quit_ready(&self) -> bool { true }
}

pub enum Out<C, E> {
    Do(C),      // for the feature's executor
    Save(E),    // a settings edit, applied by the router at once
    Tell(Note), // for other features, through the routing table
}

pub struct Ctx<'a> {
    pub now: Instant,
    pub wall: SystemTime,
    pub settings: &'a Settings,
    pub facts: &'a Facts,
    pub os: Os,
}
```

Rules:

1. `handle` takes the event and the context and nothing else. It does not read the clock, the
   settings store, the platform, files, the network or threads, and it does not touch Slint or
   winit (checked, see Checks). It may log.
2. Every `Event` has a `Tick` variant if `next_wake` can return `Some`, and a `Quit` variant if
   `quit_ready` can return `false`.
3. A feature never holds a reference to another feature. It reads others only through `Facts` and
   reaches them only through `Tell(Note)`.
4. `Edit` has a pure `apply(&self, settings: &mut Settings)`, tested in the logic.
5. Naming: `Event`, `Command`, `Edit`, `handle`, `next_wake`, `publish`, `quit_ready`. A pick in a
   menu is an `Event` variant; a view model shown in the interface is a `Command::Show(..)` with a
   plain data payload.

## Executor

```rust
// app/src/features/<name>/io.rs
pub struct Io { /* the feature's handles */ }

impl Io {
    /// Does what the command asks; returns the events it produced at once (synchronous answers,
    /// such as a hub's `Acquired`). Later answers come through the proxy as `Msg`.
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event>;
}
```

`Shared` gives executors the services more than one needs: the Slint window handle, the video
thread's inbox, a `Sender<Msg>` wrapping the winit proxy, the device and screen hubs, the audio
platform monitor and bridge, and the winit window when there is one. The settings store is not in
`Shared`: only the router writes it (FR-006).

Measurements a decision needs (free space, the screen list, uptime, camera and microphone access)
are taken by the executor and sent in as event payloads, as `recording::StartFacts` does today.

## Interface

```rust
// app/src/features/<name>/ui.rs
pub fn bind(ui: &AppWindow, send: Sender<Msg>); // callbacks: build an Event, send it, nothing else
pub fn show(ui: &AppWindow, model: &View);      // view model → Slint globals
```

A callback reads nothing from the system and changes no interface data itself (FR-009). A Slint
callback that must return a value at once (today `public_address_valid`) binds a pure function of
the logic.

## Router

```rust
// app/src/core/router.rs
fn dispatch(&mut self, msg: Msg) {
    self.queue.push_back(msg);
    while let Some(msg) = self.queue.pop_front() {
        let ctx = Ctx { now: Instant::now(), wall: SystemTime::now(), settings, facts, os };
        for out in self.features.handle(msg, &ctx) {
            match out {
                Out::Save(edit) => store.update(|s| edit.apply(s)),  // seen by the next event
                Out::Do(cmd) => queue.extend(executor.run(cmd, shared).map(Msg::from)),
                Out::Tell(note) => queue.extend(route(note)),
            }
        }
        facts = rebuild from every feature's publish();
    }
}
```

Guarantees:

1. **One queue, first in first out, no re-entrancy.** A reaction never runs inside another
   one; it is queued. The order between features is the order of `route(note)` and of the queue,
   the same on every run (Zed GPUI's effect queue, research R7).
2. **Settings in order.** A `Save` is applied before the next `Out` of the same `handle` runs
   and before the next event is handled (FR-006).
3. **Facts after each step.** Facts are rebuilt after each `handle`; every event sees the facts
   left by the one before it.
4. **Wake times.** After the queue drains, the router asks every feature for `next_wake` and
   sets winit's `ControlFlow::WaitUntil` to the earliest; a feature whose time came gets `Tick`
   (FR-007).
5. **Quit.** A quit request sends `Quit` to every feature; the app exits when every
   `quit_ready()` is true (each feature keeps its own limit as a wake time, as today's
   `QUIT_LIMIT`) (FR-010).
6. **Loop guard.** In debug builds, a drain that handles more than 10 000 messages panics,
   naming the last notes, to catch a cycle between features.

`route(note) -> Vec<Msg>` is one pure function in `core/route.rs`, so every cross-feature flow can
be read in one place and is tested.

## Checks

| Check | File | Fails when |
|---|---|---|
| Feature boundary (FR-015) | `app/tests/feature_boundary.rs` | a `features/*/logic.rs` (or `logic/*.rs` outside `tests.rs`) names `slint`, `winit`, `platform::` (other than its data types on the allow list), `std::thread`, `std::fs`, `std::net`, `std::process`, `Instant::now`, `SystemTime::now`, `gstreamer`/`gst::`, a crate's I/O entry points on the deny list (`capture::Monitor`, `record::Recorder`, `live::Server`...), `crate::ui`, `super::io` or `super::ui`; names the file and the line |
| Event coverage (FR-016) | same file | a variant of an `Event` enum in a feature's logic is never written as `Event::<Variant>`, outside a comment, in the tests of its own file (`logic.rs`'s with `logic/tests.rs`) |
| Router has no feature state (SC-003) | same file | `App`'s struct has a field outside the allowed list (window, video thread, shared services, the features, the executors, the queue, the facts, the store) |
| Glow values (FR-012) | `crates/live/tests` or `app/tests` | a constant of `viewer/src/glow.ts` differs from `app/src/render/glow.rs` |
| Dead code and lints (FR-014) | CI `clippy -D warnings`, `unreachable_pub` on the library crates | an unused item, a `pub` used only inside its crate, an `allow` without a `reason` |
