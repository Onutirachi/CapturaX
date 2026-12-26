//! The router (FR-008, contracts/feature.md "Router", research R7): one queue of messages, first
//! in first out, drained after each input. Each message goes to its feature; what the feature
//! returns is carried out in order: a settings edit at once, a command through the feature's
//! executor (whose answers are queued), a note through the routing table (whose messages are
//! queued). A reaction never runs inside another one.

use std::collections::VecDeque;
use std::fmt::Debug;
use std::time::{Instant, SystemTime};

use settings::Store;

use super::{Apply, Ctx, Facts, Logic, Note, Os, Out};

/// In debug builds, a drain that handles more messages than this panics: a cycle between features.
pub const LOOP_LIMIT: usize = 10_000;
/// How many of the last notes the loop guard's message names.
const NOTES_KEPT: usize = 8;

/// Every feature with its executor, as the router drives them. The app has one; the router's tests
/// have fakes.
pub trait Features {
    type Msg: Debug;

    /// The messages one message for every feature stands for, in their fixed order: a `Tick`
    /// becomes each due feature's tick (`now` past its [`Logic::next_wake`]), a `Quit` every
    /// feature's quit. `None` for a message to one feature.
    fn spread(&self, msg: &Self::Msg, now: Instant) -> Option<Vec<Self::Msg>>;

    /// Hands `msg` to its feature and carries out what the feature returns through `turn`
    /// ([`Turn::step`]).
    fn handle(&mut self, msg: Self::Msg, ctx: &Ctx, turn: &mut Turn<'_, Self::Msg>);

    /// Every feature's part of the facts.
    fn publish(&self, facts: &mut Facts);

    /// The earliest [`Logic::next_wake`] of every feature.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the app reads its features' wakes and quit itself (`features::All`); the router's tests through this"
        )
    )]
    fn next_wake(&self) -> Option<Instant>;

    /// Whether every feature lets the app exit ([`Logic::quit_ready`]).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the app reads its features' wakes and quit itself (`features::All`); the router's tests through this"
        )
    )]
    fn quit_ready(&self) -> bool;
}

pub struct Router<M> {
    queue: VecDeque<M>,
    facts: Facts,
    route: fn(Note) -> Vec<M>,
    /// Messages taken in the current drain, for the loop guard.
    taken: usize,
    /// The last notes told, for the loop guard's message.
    notes: VecDeque<Note>,
}

impl<M: Debug> Router<M> {
    /// A router whose notes reach the features through `route` (the app's [`super::route::route`]).
    pub fn new(route: fn(Note) -> Vec<M>) -> Self {
        Self {
            queue: VecDeque::new(),
            facts: Facts::default(),
            route,
            taken: 0,
            notes: VecDeque::new(),
        }
    }

    /// Queues an input, behind every message already queued.
    pub fn queue(&mut self, msg: M) {
        self.queue.push_back(msg);
    }

    /// The next message of the drain; `None` once the queue is empty, which ends the drain.
    ///
    /// # Panics
    ///
    /// In debug builds, past [`LOOP_LIMIT`] messages in one drain, naming the last notes.
    pub fn pop(&mut self) -> Option<M> {
        let Some(msg) = self.queue.pop_front() else {
            self.taken = 0;
            return None;
        };
        self.taken += 1;
        if cfg!(debug_assertions) && self.taken > LOOP_LIMIT {
            panic!(
                "router: more than {LOOP_LIMIT} messages in one drain, a cycle between features; \
                 last notes: {:?}; next message: {msg:?}",
                self.notes
            );
        }
        Some(msg)
    }

    /// Hands `msg` to `features` now: settings from `store`, the time from the clocks.
    pub fn handle<F: Features<Msg = M>>(&mut self, msg: M, features: &mut F, store: &Store) {
        self.handle_at(msg, features, store, Instant::now(), SystemTime::now());
    }

    /// [`Router::handle`] at a given time.
    pub fn handle_at<F: Features<Msg = M>>(
        &mut self,
        msg: M,
        features: &mut F,
        store: &Store,
        now: Instant,
        wall: SystemTime,
    ) {
        if let Some(spread) = features.spread(&msg, now) {
            self.queue.extend(spread);
            return;
        }
        let settings = store.get();
        let ctx = Ctx {
            now,
            wall,
            settings: &settings,
            facts: &self.facts,
            os: Os::CURRENT,
        };
        let mut turn = Turn {
            store,
            queue: &mut self.queue,
            route: self.route,
            notes: &mut self.notes,
        };
        features.handle(msg, &ctx, &mut turn);
        let mut facts = Facts::default();
        features.publish(&mut facts);
        self.facts = facts;
    }

    /// Handles every queued message, and every message they lead to, until the queue is empty.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the app drains itself, to do the router's own work (`Shell`)")
    )]
    pub fn drain<F: Features<Msg = M>>(&mut self, features: &mut F, store: &Store) {
        while let Some(msg) = self.pop() {
            self.handle(msg, features, store);
        }
    }

    /// [`Router::drain`] at a given time.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the app drains itself, to do the router's own work (`Shell`)")
    )]
    pub fn drain_at<F: Features<Msg = M>>(&mut self, features: &mut F, store: &Store, now: Instant) {
        while let Some(msg) = self.pop() {
            self.handle_at(msg, features, store, now, SystemTime::now());
        }
    }

    /// The facts the last `handle` left.
    pub fn facts(&self) -> &Facts {
        &self.facts
    }
}

/// One `handle`'s way to carry out what a feature returned.
pub struct Turn<'a, M> {
    store: &'a Store,
    queue: &'a mut VecDeque<M>,
    route: fn(Note) -> Vec<M>,
    notes: &'a mut VecDeque<Note>,
}

impl<M> Turn<'_, M> {
    /// Gives `event` to `logic` and carries out what it returns: `run` is the feature's executor,
    /// `wrap` makes its events messages.
    pub fn step<L: Logic>(
        &mut self,
        logic: &mut L,
        event: L::Event,
        ctx: &Ctx,
        run: impl FnMut(L::Command) -> Vec<L::Event>,
        wrap: impl Fn(L::Event) -> M,
    ) {
        let outs = logic.handle(event, ctx);
        self.perform(outs, run, wrap);
    }

    /// Carries out `outs` in order: a `Save` at once, so the next `Out` and the next event see it;
    /// a `Do` through `run`, its answers queued; a `Tell` through the routing table, queued.
    pub fn perform<C, E: Apply, V>(
        &mut self,
        outs: Vec<Out<C, E>>,
        mut run: impl FnMut(C) -> Vec<V>,
        wrap: impl Fn(V) -> M,
    ) {
        for out in outs {
            match out {
                Out::Save(edit) => self.store.update(|settings| edit.apply(settings)),
                Out::Do(command) => {
                    let answers = run(command);
                    self.queue.extend(answers.into_iter().map(&wrap));
                }
                Out::Tell(note) => {
                    if self.notes.len() == NOTES_KEPT {
                        self.notes.pop_front();
                    }
                    self.notes.push_back(note.clone());
                    self.queue.extend((self.route)(note));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
