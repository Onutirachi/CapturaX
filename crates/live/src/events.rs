//! The live's state to every open page (research R8, contracts/http.md `/api/events`): a
//! Server-Sent Events stream with the state at once and on each change, and a comment every
//! 15 s so mobile networks keep it open. The server's event stream threads only write what
//! [`Subscription::next`] gives them.

use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How long an event stream stays quiet before a comment.
pub const KEEP_ALIVE: Duration = Duration::from_secs(15);

/// How often a quiet stream looks whether its page is still there: a page that closes must leave the
/// count within 2 s (FR-025).
const LOOK: Duration = Duration::from_millis(500);

/// The comment that keeps a quiet stream open.
pub const KEEP_ALIVE_TEXT: &str = ":\n\n";

/// What the page shows (FR-028).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The stream plays.
    Live,
    /// The window source is minimized: its last frame repeats (FR-007).
    Minimized,
    /// Between an Apply's runs: the page waits over the last frame (FR-029).
    Restarting,
    /// The password changed: every key is revoked, the page asks for it again. Sent to the
    /// streams open at that moment only; never the current state.
    Password,
    /// The live ended (FR-020).
    Ended,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Live => "live",
            State::Minimized => "minimized",
            State::Restarting => "restarting",
            State::Password => "password",
            State::Ended => "ended",
        }
    }

    /// The stream closes once this is sent.
    pub fn is_final(self) -> bool {
        matches!(self, State::Password | State::Ended)
    }
}

/// One `state` event.
pub fn encode(state: State) -> String {
    format!("event: state\ndata: {}\n\n", state.as_str())
}

#[derive(Debug)]
struct Inner {
    current: State,
    streams: Vec<Sender<State>>,
}

/// The state and the open event streams.
#[derive(Debug)]
pub struct Events {
    inner: Mutex<Inner>,
}

impl Events {
    pub fn new(current: State) -> Events {
        Events {
            inner: Mutex::new(Inner {
                current,
                streams: Vec::new(),
            }),
        }
    }

    /// The state a new stream gets first.
    pub fn current(&self) -> State {
        self.lock().current
    }

    /// Sends `state` to every open stream. [`State::Password`] goes only to them and leaves the
    /// current state as it was (the new keys' pages follow the live); the others become the
    /// current state. After a final state no open stream is kept.
    pub fn set(&self, state: State) {
        let mut inner = self.lock();
        if state != State::Password {
            inner.current = state;
        }
        inner.streams.retain(|s| s.send(state).is_ok());
        if state.is_final() {
            inner.streams.clear();
        }
    }

    /// A new event stream, starting with the current state.
    pub fn subscribe(&self) -> Subscription {
        let mut inner = self.lock();
        let (sender, receiver) = mpsc::channel();
        let first = inner.current;
        if !first.is_final() {
            inner.streams.push(sender);
        }
        Subscription {
            first: Some(first),
            receiver,
            closed: false,
        }
    }

    /// The streams open (a closed one is counted until the next change).
    pub fn open(&self) -> usize {
        self.lock().streams.len()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One page's event stream.
#[derive(Debug)]
pub struct Subscription {
    first: Option<State>,
    receiver: Receiver<State>,
    closed: bool,
}

impl Subscription {
    /// The text to write next: the state on connect, then each change, or the keep-alive
    /// comment after `keep_alive` without one. `None` once the stream must close: after a final
    /// state, when the [`Events`] are gone, or when `open` (asked while it is quiet) says the page
    /// left.
    pub fn next(&mut self, keep_alive: Duration, mut open: impl FnMut() -> bool) -> Option<String> {
        if self.closed {
            return None;
        }
        let state = match self.first.take() {
            Some(state) => state,
            None => {
                let deadline = Instant::now() + keep_alive;
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    match self.receiver.recv_timeout(left.min(LOOK)) {
                        Ok(state) => break state,
                        Err(RecvTimeoutError::Timeout) if left <= LOOK => return Some(KEEP_ALIVE_TEXT.to_owned()),
                        Err(RecvTimeoutError::Timeout) if open() => {}
                        Err(_) => {
                            self.closed = true;
                            return None;
                        }
                    }
                }
            }
        };
        self.closed = state.is_final();
        Some(encode(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    const NOW: Duration = Duration::from_millis(1);

    #[test]
    fn a_quiet_stream_ends_soon_after_its_page_left() {
        let events = Events::new(State::Live);
        let mut s = events.subscribe();
        assert!(s.next(NOW, || true).is_some());
        let started = Instant::now();
        assert_eq!(s.next(KEEP_ALIVE, || false), None);
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(s.next(NOW, || true), None);
    }

    #[test]
    fn encoding() {
        assert_eq!(encode(State::Live), "event: state\ndata: live\n\n");
        assert_eq!(encode(State::Minimized), "event: state\ndata: minimized\n\n");
        assert_eq!(encode(State::Restarting), "event: state\ndata: restarting\n\n");
        assert_eq!(encode(State::Password), "event: state\ndata: password\n\n");
        assert_eq!(encode(State::Ended), "event: state\ndata: ended\n\n");
        assert_eq!(KEEP_ALIVE_TEXT, ":\n\n");
        assert_eq!(KEEP_ALIVE, Duration::from_secs(15));
    }

    #[test]
    fn the_state_on_connect_then_each_change() {
        let events = Events::new(State::Restarting);
        let mut s = events.subscribe();
        assert_eq!(
            s.next(NOW, || true).as_deref(),
            Some("event: state\ndata: restarting\n\n")
        );
        assert_eq!(s.next(NOW, || true).as_deref(), Some(KEEP_ALIVE_TEXT));
        events.set(State::Live);
        events.set(State::Minimized);
        events.set(State::Live);
        assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        assert_eq!(s.next(NOW, || true), Some(encode(State::Minimized)));
        assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        assert_eq!(s.next(NOW, || true).as_deref(), Some(KEEP_ALIVE_TEXT));
        // A later stream starts with the state now.
        let mut later = events.subscribe();
        assert_eq!(later.next(NOW, || true), Some(encode(State::Live)));
    }

    #[test]
    fn every_stream_gets_every_change() {
        let events = Events::new(State::Live);
        let mut streams: Vec<Subscription> = (0..3).map(|_| events.subscribe()).collect();
        events.set(State::Restarting);
        events.set(State::Live);
        for s in &mut streams {
            assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
            assert_eq!(s.next(NOW, || true), Some(encode(State::Restarting)));
            assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        }
    }

    #[test]
    fn password_closes_the_open_streams_only() {
        let events = Events::new(State::Live);
        let mut old = events.subscribe();
        assert_eq!(old.next(NOW, || true), Some(encode(State::Live)));
        // An Apply with a new password: restarting, password, then the new run.
        events.set(State::Restarting);
        events.set(State::Password);
        assert_eq!(events.open(), 0);
        assert_eq!(events.current(), State::Restarting);
        events.set(State::Live);
        assert_eq!(old.next(NOW, || true), Some(encode(State::Restarting)));
        assert_eq!(old.next(NOW, || true), Some(encode(State::Password)));
        // Closed: the `live` after it never reaches the revoked page.
        assert_eq!(old.next(NOW, || true), None);
        assert_eq!(old.next(NOW, || true), None);
        // A page with a new key follows the live.
        let mut new = events.subscribe();
        assert_eq!(new.next(NOW, || true), Some(encode(State::Live)));
        assert_eq!(events.open(), 1);
    }

    #[test]
    fn ended_closes_every_stream_and_stays() {
        let events = Events::new(State::Live);
        let mut s = events.subscribe();
        assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        events.set(State::Ended);
        assert_eq!(s.next(NOW, || true), Some(encode(State::Ended)));
        assert_eq!(s.next(NOW, || true), None);
        assert_eq!(events.open(), 0);
        // A stream opened after the end gets `ended` and closes; it is not kept.
        let mut late = events.subscribe();
        assert_eq!(events.open(), 0);
        assert_eq!(late.next(NOW, || true), Some(encode(State::Ended)));
        assert_eq!(late.next(NOW, || true), None);
    }

    #[test]
    fn a_dropped_stream_is_forgotten_at_the_next_change() {
        let events = Events::new(State::Live);
        let s = events.subscribe();
        let _kept = events.subscribe();
        drop(s);
        assert_eq!(events.open(), 2);
        events.set(State::Minimized);
        assert_eq!(events.open(), 1);
    }

    #[test]
    fn gone_events_close_the_stream() {
        let events = Events::new(State::Live);
        let mut s = events.subscribe();
        drop(events);
        assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        assert_eq!(s.next(NOW, || true), None);
    }

    #[test]
    fn a_waiting_stream_wakes_on_a_change() {
        let events = Arc::new(Events::new(State::Live));
        let mut s = events.subscribe();
        assert_eq!(s.next(NOW, || true), Some(encode(State::Live)));
        let setter = {
            let events = events.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                events.set(State::Ended);
            })
        };
        // Long keep-alive: the change, not the timeout, ends the wait.
        assert_eq!(s.next(Duration::from_secs(10), || true), Some(encode(State::Ended)));
        setter.join().unwrap();
    }
}
