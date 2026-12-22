//! The router's guarantees (contracts/feature.md "Router"), with two fake features: `Speaker`
//! says numbers (saves each, tells it, asks its executor to echo it), `Listener` hears them.

use std::time::Duration;

use super::*;
use crate::core::NoEdit;

#[derive(Debug, Clone, PartialEq)]
enum M {
    Tick,
    Quit,
    Speaker(SpeakerEvent),
    Listener(ListenerEvent),
}

#[derive(Debug, Clone, PartialEq)]
enum SpeakerEvent {
    Say(u32),
    Echoed(u32),
    /// Asks for a `Tick` at `now` + this many seconds.
    WakeIn(u64),
    Tick,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
enum ListenerEvent {
    Heard(u32),
    WakeIn(u64),
    Tick,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
enum Echo {
    Echo(u32),
}

/// Writes the number into a setting the test can read.
#[derive(Debug, Clone, PartialEq)]
struct Remember(u32);

impl Apply for Remember {
    fn apply(&self, settings: &mut settings::Settings) {
        settings.screenshot.folder = self.0.to_string();
    }
}

#[derive(Default)]
struct Speaker {
    last: u32,
    wake: Option<Instant>,
    quitting: bool,
    echoes: u32,
}

impl Logic for Speaker {
    type Event = SpeakerEvent;
    type Command = Echo;
    type Edit = Remember;

    fn handle(&mut self, event: SpeakerEvent, ctx: &Ctx) -> Vec<Out<Echo, Remember>> {
        match event {
            SpeakerEvent::Say(n) => {
                self.last = n;
                vec![
                    Out::Save(Remember(n)),
                    Out::Tell(Note::Probe(n)),
                    Out::Do(Echo::Echo(n)),
                ]
            }
            SpeakerEvent::Echoed(_) => {
                self.echoes += 1;
                Vec::new()
            }
            SpeakerEvent::WakeIn(secs) => {
                self.wake = Some(ctx.now + Duration::from_secs(secs));
                Vec::new()
            }
            SpeakerEvent::Tick => {
                self.wake = None;
                Vec::new()
            }
            SpeakerEvent::Quit => {
                self.quitting = true;
                vec![Out::Do(Echo::Echo(0))]
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        self.wake
    }

    fn publish(&self, facts: &mut Facts) {
        facts.probe = self.last;
    }

    /// Quits once its last echo came back.
    fn quit_ready(&self) -> bool {
        !self.quitting || self.echoes > 0
    }
}

/// What the listener saw when it heard a number.
#[derive(Debug, Clone, PartialEq)]
struct Heard {
    number: u32,
    setting: String,
    fact: u32,
}

#[derive(Default)]
struct Listener {
    heard: Vec<Heard>,
    wake: Option<Instant>,
}

impl Logic for Listener {
    type Event = ListenerEvent;
    type Command = ();
    type Edit = NoEdit;

    fn handle(&mut self, event: ListenerEvent, ctx: &Ctx) -> Vec<Out<(), NoEdit>> {
        match event {
            ListenerEvent::Heard(number) => self.heard.push(Heard {
                number,
                setting: ctx.settings.screenshot.folder.clone(),
                fact: ctx.facts.probe,
            }),
            ListenerEvent::WakeIn(secs) => self.wake = Some(ctx.now + Duration::from_secs(secs)),
            ListenerEvent::Tick => self.wake = None,
            ListenerEvent::Quit => {}
        }
        Vec::new()
    }

    fn next_wake(&self) -> Option<Instant> {
        self.wake
    }
}

/// The fake app: both features, the speaker's executor and the order messages were handled in.
struct Fakes<'a> {
    speaker: Speaker,
    listener: Listener,
    store: &'a Store,
    /// Each message handled, in order.
    log: Vec<M>,
    /// The setting the executor saw when it ran each echo.
    echo_saw: Vec<String>,
}

impl<'a> Fakes<'a> {
    fn new(store: &'a Store) -> Self {
        Self {
            speaker: Speaker::default(),
            listener: Listener::default(),
            store,
            log: Vec::new(),
            echo_saw: Vec::new(),
        }
    }
}

impl Features for Fakes<'_> {
    type Msg = M;

    fn spread(&self, msg: &M, now: Instant) -> Option<Vec<M>> {
        let due = |wake: Option<Instant>| wake.is_some_and(|at| at <= now);
        match msg {
            M::Tick => Some(
                [
                    due(self.speaker.next_wake()).then_some(M::Speaker(SpeakerEvent::Tick)),
                    due(self.listener.next_wake()).then_some(M::Listener(ListenerEvent::Tick)),
                ]
                .into_iter()
                .flatten()
                .collect(),
            ),
            M::Quit => Some(vec![M::Speaker(SpeakerEvent::Quit), M::Listener(ListenerEvent::Quit)]),
            _ => None,
        }
    }

    fn handle(&mut self, msg: M, ctx: &Ctx, turn: &mut Turn<'_, M>) {
        self.log.push(msg.clone());
        match msg {
            M::Speaker(event) => {
                let (store, echo_saw) = (self.store, &mut self.echo_saw);
                turn.step(
                    &mut self.speaker,
                    event,
                    ctx,
                    |Echo::Echo(n)| {
                        echo_saw.push(store.get().screenshot.folder);
                        vec![SpeakerEvent::Echoed(n)]
                    },
                    M::Speaker,
                );
            }
            M::Listener(event) => turn.step(&mut self.listener, event, ctx, |()| Vec::new(), M::Listener),
            M::Tick | M::Quit => unreachable!("spread"),
        }
    }

    fn publish(&self, facts: &mut Facts) {
        self.speaker.publish(facts);
        self.listener.publish(facts);
    }

    fn next_wake(&self) -> Option<Instant> {
        [self.speaker.next_wake(), self.listener.next_wake()]
            .into_iter()
            .flatten()
            .min()
    }

    fn quit_ready(&self) -> bool {
        self.speaker.quit_ready() && self.listener.quit_ready()
    }
}

/// The fakes' routing table: the listener hears what the speaker says.
fn route(note: Note) -> Vec<M> {
    match note {
        Note::Probe(n) => vec![M::Listener(ListenerEvent::Heard(n))],
        _ => Vec::new(),
    }
}

fn store() -> Store {
    Store::new(Default::default(), None, &[])
}

#[test]
fn one_queue_first_in_first_out_without_nesting() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    router.queue(M::Speaker(SpeakerEvent::Say(1)));
    router.queue(M::Speaker(SpeakerEvent::Say(2)));
    router.drain(&mut fakes, &store);
    // Each reaction is queued behind what was already there: the second input runs before the
    // first one's note and echo.
    assert_eq!(
        fakes.log,
        [
            M::Speaker(SpeakerEvent::Say(1)),
            M::Speaker(SpeakerEvent::Say(2)),
            M::Listener(ListenerEvent::Heard(1)),
            M::Speaker(SpeakerEvent::Echoed(1)),
            M::Listener(ListenerEvent::Heard(2)),
            M::Speaker(SpeakerEvent::Echoed(2)),
        ]
    );
}

#[test]
fn the_same_inputs_give_the_same_order() {
    let run = || {
        let store = store();
        let mut fakes = Fakes::new(&store);
        let mut router = Router::new(route);
        for n in 0..5 {
            router.queue(M::Speaker(SpeakerEvent::Say(n)));
        }
        router.drain(&mut fakes, &store);
        fakes.log
    };
    assert_eq!(run(), run());
}

#[test]
fn a_save_is_seen_by_the_next_out_and_the_next_event() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    router.queue(M::Speaker(SpeakerEvent::Say(7)));
    router.drain(&mut fakes, &store);
    // The executor ran after the Save of the same handle; the listener's event came after it.
    assert_eq!(fakes.echo_saw, ["7"]);
    assert_eq!(fakes.listener.heard[0].setting, "7");
    assert_eq!(store.get().screenshot.folder, "7");
}

#[test]
fn facts_are_rebuilt_after_each_handle() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    router.queue(M::Speaker(SpeakerEvent::Say(3)));
    router.queue(M::Speaker(SpeakerEvent::Say(4)));
    router.drain(&mut fakes, &store);
    // Both says ran before either note: each hearing sees the facts the last handle left.
    assert_eq!(
        fakes.listener.heard,
        [
            Heard {
                number: 3,
                setting: "4".into(),
                fact: 4
            },
            Heard {
                number: 4,
                setting: "4".into(),
                fact: 4
            },
        ]
    );
    assert_eq!(router.facts().probe, 4);
}

#[test]
fn a_tick_reaches_only_the_features_due_in_order() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    let at = Instant::now();
    router.queue(M::Listener(ListenerEvent::WakeIn(1)));
    router.queue(M::Speaker(SpeakerEvent::WakeIn(2)));
    router.drain_at(&mut fakes, &store, at);
    assert_eq!(fakes.next_wake(), Some(at + Duration::from_secs(1)));

    fakes.log.clear();
    router.queue(M::Tick);
    router.drain_at(&mut fakes, &store, at + Duration::from_millis(500));
    assert!(fakes.log.is_empty(), "nothing due yet: {:?}", fakes.log);

    router.queue(M::Tick);
    router.drain_at(&mut fakes, &store, at + Duration::from_secs(1));
    assert_eq!(fakes.log, [M::Listener(ListenerEvent::Tick)]);
    assert_eq!(fakes.next_wake(), Some(at + Duration::from_secs(2)));

    // Both due: the fixed order, the speaker first.
    fakes.log.clear();
    router.queue(M::Listener(ListenerEvent::WakeIn(1)));
    router.drain_at(&mut fakes, &store, at + Duration::from_secs(1));
    fakes.log.clear();
    router.queue(M::Tick);
    router.drain_at(&mut fakes, &store, at + Duration::from_secs(3));
    assert_eq!(
        fakes.log,
        [M::Speaker(SpeakerEvent::Tick), M::Listener(ListenerEvent::Tick)]
    );
    assert_eq!(fakes.next_wake(), None);
}

#[test]
fn quit_reaches_every_feature_and_waits_for_all_ready() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    assert!(fakes.quit_ready());
    router.queue(M::Quit);
    // The spread, then the speaker's quit: its echo is queued, not handled yet.
    let msg = router.pop().unwrap();
    router.handle(msg, &mut fakes, &store);
    let msg = router.pop().unwrap();
    router.handle(msg, &mut fakes, &store);
    assert!(!fakes.quit_ready());
    router.drain(&mut fakes, &store);
    assert_eq!(
        fakes.log,
        [
            M::Speaker(SpeakerEvent::Quit),
            M::Listener(ListenerEvent::Quit),
            M::Speaker(SpeakerEvent::Echoed(0)),
        ]
    );
    assert!(fakes.quit_ready());
}

#[test]
#[should_panic(expected = "last notes: [Probe(")]
fn a_cycle_between_features_panics_naming_the_notes() {
    // A routing table in which saying a number makes the speaker say it again.
    fn echo_forever(note: Note) -> Vec<M> {
        match note {
            Note::Probe(n) => vec![M::Speaker(SpeakerEvent::Say(n + 1))],
            _ => Vec::new(),
        }
    }
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(echo_forever);
    router.queue(M::Speaker(SpeakerEvent::Say(0)));
    router.drain(&mut fakes, &store);
}

#[test]
fn a_long_drain_below_the_limit_passes_and_the_count_restarts() {
    let store = store();
    let mut fakes = Fakes::new(&store);
    let mut router = Router::new(route);
    // Each say makes three messages: three drains of 3 600 pass the limit together, so they
    // stay under it only if the count restarts with each drain.
    for _ in 0..3 {
        for n in 0..1_200 {
            router.queue(M::Speaker(SpeakerEvent::Say(n)));
        }
        router.drain(&mut fakes, &store);
    }
    assert_eq!(fakes.log.len(), 10_800);
}
