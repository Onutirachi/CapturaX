//! The screen hub (direct link research R12, data-model.md "Screen hub"): one screen or window
//! capture session per monitor path or window handle, shared by the recording and the live. The
//! session runs at the size and rate of the consumer that opened it; another consumer gets that
//! size as its source and scales in its own pipeline. It closes when its last consumer leaves.
//!
//! The hub also watches what every consumer needs to know: a window is checked every
//! [`WINDOW_POLL`] (minimized, restored, gone), and a screen whose session was lost is missing
//! until the screen list shows its path again; it then opens again, with the same size and taps,
//! and its first frame is the screen back.
//!
//! The core is generic over [`Backend`], so it is tested without GStreamer or Windows; the app's
//! backend opens [`capture::ScreenSession`]s. Linux portal casts are not shared (R12): they stay
//! outside the hub.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

/// How often a window is checked (contracts/platform.md `window_state`).
pub const WINDOW_POLL: Duration = Duration::from_millis(250);
/// How often the screen list is read while a screen is missing.
pub const SCREEN_POLL: Duration = Duration::from_secs(1);

/// Who holds a screen or window session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Consumer {
    Recording,
    Live,
}

/// What identifies a session: a screen by its device path (its handle changes when it comes
/// back, recording FR-014), a window by its handle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Monitor(String),
    Window(u64),
}

/// What a session captures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A screen by its device path and its current `HMONITOR`.
    Monitor {
        path: String,
        handle: u64,
    },
    Window {
        handle: u64,
        title_bar: bool,
    },
}

impl Source {
    pub fn key(&self) -> Key {
        match self {
            Source::Monitor { path, .. } => Key::Monitor(path.clone()),
            Source::Window { handle, .. } => Key::Window(*handle),
        }
    }
}

/// A size and rate: what a session hands over, what it reported playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

/// A window's state as the hub last saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Minimized,
    Gone,
}

/// A tap's place: one per consumer for its pipeline, one for **View in preview** (FR-004,
/// recording FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Feed,
    View,
}

/// What opens, closes and taps sessions, and reads the system's windows and screens.
pub trait Backend {
    type Session;
    type Tap;
    /// What a tap does with its frames (and its queue depth), kept to tap a reopened session.
    type OnBuffer: Clone;
    /// A new session number, unique among every session of the app.
    fn number(&mut self) -> u64;
    /// Opens `source` handing frames over at `size`; its events and frames carry `number`.
    fn open(&mut self, source: &Source, size: Size, number: u64) -> Self::Session;
    fn close(&mut self, session: Self::Session);
    fn tap(&mut self, session: &Self::Session, on_buffer: Self::OnBuffer) -> Self::Tap;
    /// The buffers a tap's queue dropped.
    fn dropped(&self, tap: &Self::Tap) -> u64;
    /// The window's state; `None` once it is gone.
    fn window_state(&self, handle: u64) -> Option<platform::capture::WindowState>;
    /// The current handle of the screen at `path`, if the screen list shows it.
    fn monitor(&self, path: &str) -> Option<u64>;
}

/// What a session reported so far, handed to a consumer that joins it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    /// The source's own size and rate (`ScreenEvent::Playing`).
    pub playing: Option<Size>,
    pub first_frame: bool,
    /// A window's state; always `Normal` for a screen.
    pub window: WindowState,
    /// A screen left and has not given a frame since.
    pub missing: bool,
}

/// What [`Hub::acquire`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquired {
    /// A new session at the asked size, numbered `number`.
    Opened { number: u64 },
    /// The open session: its size (the consumer's source, research R12) and what it reported.
    Joined { number: u64, size: Size, seen: Seen },
}

impl Acquired {
    #[cfg_attr(not(test), allow(dead_code))] // the live (T046)
    pub fn number(&self) -> u64 {
        match self {
            Self::Opened { number } | Self::Joined { number, .. } => *number,
        }
    }
}

/// What happened to a session, for each of its consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Minimized,
    Restored,
    /// The window closed.
    Gone,
    /// The screen left (recording FR-013a); its session is closed until the screen is listed
    /// again.
    Missing,
    /// The screen's session opened again as `number`, with its taps.
    Reopened {
        number: u64,
    },
    /// The missing screen gave a frame again.
    Back,
}

/// A change and the consumers it reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub key: Key,
    pub consumers: Vec<Consumer>,
    pub what: What,
}

struct TapEntry<B: Backend> {
    consumer: Consumer,
    slot: Slot,
    on_buffer: B::OnBuffer,
    tap: Option<B::Tap>,
    /// Drops counted by the taps of sessions closed since (a reopen).
    before: u64,
}

struct Entry<B: Backend> {
    source: Source,
    size: Size,
    number: u64,
    session: Option<B::Session>,
    consumers: BTreeSet<Consumer>,
    taps: Vec<TapEntry<B>>,
    seen: Seen,
    /// When the window is checked, or the screen list read while the screen is missing.
    poll_at: Instant,
}

impl<B: Backend> Entry<B> {
    fn change(&self, what: What) -> Change {
        Change {
            key: self.source.key(),
            consumers: self.consumers.iter().copied().collect(),
            what,
        }
    }

    /// Closes the session after its taps, keeping their drops for the next one.
    fn close_session(&mut self, backend: &mut B) {
        for t in &mut self.taps {
            if let Some(tap) = t.tap.take() {
                t.before += backend.dropped(&tap);
            }
        }
        if let Some(session) = self.session.take() {
            backend.close(session);
        }
    }

    /// Opens the session again with a new number, its size and its taps.
    fn reopen(&mut self, backend: &mut B) -> u64 {
        self.close_session(backend);
        let number = backend.number();
        let session = backend.open(&self.source, self.size, number);
        for t in &mut self.taps {
            t.tap = Some(backend.tap(&session, t.on_buffer.clone()));
        }
        self.session = Some(session);
        self.number = number;
        self.seen.playing = None;
        self.seen.first_frame = false;
        number
    }

    /// Whether [`Hub::tick`] has something to do for it.
    fn polls(&self) -> bool {
        match self.source {
            Source::Window { .. } => self.seen.window != WindowState::Gone,
            Source::Monitor { .. } => self.seen.missing && self.session.is_none(),
        }
    }
}

pub struct Hub<B: Backend> {
    backend: B,
    open: HashMap<Key, Entry<B>>,
}

impl<B: Backend> Hub<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            open: HashMap::new(),
        }
    }

    /// Adds `consumer` to the source's session, opening one at `size` if it has none. A joining
    /// consumer gets the session's size (its source: nothing above it, research R12); a window
    /// joined with another title bar choice is logged and the session's kept.
    pub fn acquire(&mut self, source: &Source, size: Size, consumer: Consumer, now: Instant) -> Acquired {
        let key = source.key();
        if let Some(entry) = self.open.get_mut(&key) {
            if entry.source != *source && matches!(source, Source::Window { .. }) {
                log::warn!(
                    "screens: {consumer:?} asked {source:?}, open as {:?}: kept",
                    entry.source
                );
            }
            entry.consumers.insert(consumer);
            log::info!(
                "screens: {consumer:?} joined session {} of {key:?} at {}x{}@{}",
                entry.number,
                entry.size.width,
                entry.size.height,
                entry.size.fps
            );
            return Acquired::Joined {
                number: entry.number,
                size: entry.size,
                seen: entry.seen,
            };
        }
        let number = self.backend.number();
        let window = match source {
            Source::Window { handle, .. } => self.read_window(*handle),
            Source::Monitor { .. } => WindowState::Normal,
        };
        let session = self.backend.open(source, size, number);
        log::info!(
            "screens: {consumer:?} opened {source:?} at {}x{}@{} as session {number}",
            size.width,
            size.height,
            size.fps
        );
        self.open.insert(
            key,
            Entry {
                source: source.clone(),
                size,
                number,
                session: Some(session),
                consumers: BTreeSet::from([consumer]),
                taps: Vec::new(),
                seen: Seen {
                    playing: None,
                    first_frame: false,
                    window,
                    missing: false,
                },
                poll_at: now + WINDOW_POLL,
            },
        );
        Acquired::Opened { number }
    }

    fn read_window(&self, handle: u64) -> WindowState {
        match self.backend.window_state(handle) {
            None => WindowState::Gone,
            Some(platform::capture::WindowState::Minimized) => WindowState::Minimized,
            Some(platform::capture::WindowState::Normal) => WindowState::Normal,
        }
    }

    /// Removes `consumer` and its taps; the session closes when no consumer is left.
    pub fn release(&mut self, key: &Key, consumer: Consumer) {
        let Some(entry) = self.open.get_mut(key) else {
            return;
        };
        if !entry.consumers.remove(&consumer) {
            return;
        }
        entry.taps.retain(|t| t.consumer != consumer);
        if entry.consumers.is_empty() {
            self.close_entry(key);
            return;
        }
        log::info!(
            "screens: {consumer:?} left session {} of {key:?}, kept for {:?}",
            entry.number,
            entry.consumers
        );
    }

    fn close_entry(&mut self, key: &Key) {
        if let Some(mut entry) = self.open.remove(key) {
            // Taps go before their session.
            entry.taps.clear();
            if let Some(session) = entry.session.take() {
                self.backend.close(session);
            }
            log::info!("screens: session {} of {key:?} closed", entry.number);
        }
    }

    /// Closes every session (quit).
    pub fn close_all(&mut self) {
        let keys: Vec<Key> = self.open.keys().cloned().collect();
        for key in keys {
            self.close_entry(&key);
        }
    }

    /// Adds a tap for `consumer` in `slot` on the source's session, also on the sessions a
    /// reopen makes; `false` when the consumer does not hold it. A second tap in a slot replaces
    /// the first.
    pub fn tap(&mut self, key: &Key, consumer: Consumer, slot: Slot, on_buffer: B::OnBuffer) -> bool {
        let Some(entry) = self.open.get_mut(key).filter(|e| e.consumers.contains(&consumer)) else {
            return false;
        };
        entry.taps.retain(|t| (t.consumer, t.slot) != (consumer, slot));
        let tap = entry
            .session
            .as_ref()
            .map(|session| self.backend.tap(session, on_buffer.clone()));
        entry.taps.push(TapEntry {
            consumer,
            slot,
            on_buffer,
            tap,
            before: 0,
        });
        true
    }

    /// Removes the consumer's tap in `slot` (**View in preview** ends).
    pub fn untap(&mut self, key: &Key, consumer: Consumer, slot: Slot) {
        if let Some(entry) = self.open.get_mut(key) {
            entry.taps.retain(|t| (t.consumer, t.slot) != (consumer, slot));
        }
    }

    /// The buffers the consumer's tap in `slot` dropped, across reopens.
    pub fn tap_dropped(&self, key: &Key, consumer: Consumer, slot: Slot) -> u64 {
        self.open
            .get(key)
            .and_then(|e| e.taps.iter().find(|t| (t.consumer, t.slot) == (consumer, slot)))
            .map_or(0, |t| {
                t.before + t.tap.as_ref().map_or(0, |tap| self.backend.dropped(tap))
            })
    }

    /// Whether `consumer` is the session's only consumer: only then may it [`resize`](Self::resize)
    /// it (another consumer's pipeline was planned at the session's size).
    pub fn alone(&self, key: &Key, consumer: Consumer) -> bool {
        self.open
            .get(key)
            .is_some_and(|e| e.consumers.len() == 1 && e.consumers.contains(&consumer))
    }

    /// Opens the session again at `size`, with its taps (its only consumer's source turned out to
    /// be another size when it played, see [`alone`](Self::alone)). Returns the new number.
    pub fn resize(&mut self, key: &Key, size: Size) -> Option<u64> {
        let entry = self.open.get_mut(key)?;
        log::info!(
            "screens: session {} of {key:?} opening again at {}x{}@{}",
            entry.number,
            size.width,
            size.height,
            size.fps
        );
        entry.size = size;
        Some(entry.reopen(&mut self.backend))
    }

    /// The session's number, if it is open.
    #[cfg_attr(not(test), allow(dead_code))] // the live (T046)
    pub fn number(&self, key: &Key) -> Option<u64> {
        self.open.get(key).map(|e| e.number)
    }

    /// The size the session hands over.
    #[cfg_attr(not(test), allow(dead_code))] // the live (T046)
    pub fn size(&self, key: &Key) -> Option<Size> {
        self.open.get(key).map(|e| e.size)
    }

    /// What the session reported so far.
    pub fn seen(&self, key: &Key) -> Option<Seen> {
        self.open.get(key).map(|e| e.seen)
    }

    /// Whether `consumer` holds the source.
    #[cfg_attr(not(test), allow(dead_code))] // the live (T046)
    pub fn holds(&self, key: &Key, consumer: Consumer) -> bool {
        self.open.get(key).is_some_and(|e| e.consumers.contains(&consumer))
    }

    /// The source whose session is numbered `number`.
    pub fn key_of(&self, number: u64) -> Option<&Key> {
        self.open.iter().find(|(_, e)| e.number == number).map(|(key, _)| key)
    }

    /// The session plays at the source's own `size` (`ScreenEvent::Playing`).
    pub fn playing(&mut self, number: u64, size: Size) -> Option<&Key> {
        let (key, entry) = self.open.iter_mut().find(|(_, e)| e.number == number)?;
        entry.seen.playing = Some(size);
        Some(key)
    }

    /// The session's first frame; a missing screen is back.
    pub fn first_frame(&mut self, number: u64) -> Option<Change> {
        let entry = self.open.values_mut().find(|e| e.number == number)?;
        entry.seen.first_frame = true;
        if !entry.seen.missing {
            return None;
        }
        entry.seen.missing = false;
        log::info!("screens: {:?} back", entry.source.key());
        Some(entry.change(What::Back))
    }

    /// The session was lost or failed (`ScreenEvent::Lost`, `Error`): a window is gone; a screen
    /// is missing, its session closed and the screen list read every [`SCREEN_POLL`]. A screen
    /// already missing whose reopen failed (listed before it can be captured) tries again at the
    /// next read, with no change.
    pub fn lost(&mut self, number: u64, now: Instant) -> Option<Change> {
        let entry = self.open.values_mut().find(|e| e.number == number)?;
        match entry.source {
            Source::Window { .. } => {
                if entry.seen.window == WindowState::Gone {
                    return None;
                }
                entry.seen.window = WindowState::Gone;
                log::info!("screens: window {:?} gone", entry.source.key());
                Some(entry.change(What::Gone))
            }
            Source::Monitor { .. } => {
                entry.close_session(&mut self.backend);
                entry.poll_at = now + SCREEN_POLL;
                if entry.seen.missing {
                    log::info!("screens: {:?} not ready yet; trying again", entry.source.key());
                    return None;
                }
                entry.seen.missing = true;
                log::warn!("screens: {:?} missing", entry.source.key());
                Some(entry.change(What::Missing))
            }
        }
    }

    /// The window checks and the missing screens' return, when due.
    pub fn tick(&mut self, now: Instant) -> Vec<Change> {
        let mut changes = Vec::new();
        let due: Vec<Key> = self
            .open
            .iter()
            .filter(|(_, e)| e.polls() && now >= e.poll_at)
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let window = match &key {
                Key::Window(handle) => Some(self.read_window(*handle)),
                Key::Monitor(_) => None,
            };
            let handle = match &key {
                Key::Monitor(path) => self.backend.monitor(path),
                Key::Window(_) => None,
            };
            let Some(entry) = self.open.get_mut(&key) else {
                continue;
            };
            match (&mut entry.source, window) {
                (Source::Window { .. }, Some(state)) => {
                    entry.poll_at = now + WINDOW_POLL;
                    if state != entry.seen.window {
                        log::info!("screens: window {key:?} {state:?}");
                        entry.seen.window = state;
                        changes.push(entry.change(match state {
                            WindowState::Normal => What::Restored,
                            WindowState::Minimized => What::Minimized,
                            WindowState::Gone => What::Gone,
                        }));
                    }
                }
                (Source::Monitor { handle: current, .. }, _) => {
                    entry.poll_at = now + SCREEN_POLL;
                    if let Some(handle) = handle {
                        log::info!("screens: {key:?} listed again; opening it");
                        *current = handle;
                        let number = entry.reopen(&mut self.backend);
                        changes.push(entry.change(What::Reopened { number }));
                    }
                }
                (Source::Window { .. }, None) => {}
            }
        }
        changes
    }

    /// When [`Self::tick`] has something to do.
    pub fn wake(&self) -> Option<Instant> {
        self.open.values().filter(|e| e.polls()).map(|e| e.poll_at).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Open { source: Source, size: Size, number: u64 },
        Close(u64),
        Tap(u64, u8),
        Untap(u64, u8),
    }

    #[derive(Default)]
    struct World {
        log: Vec<Call>,
        numbers: u64,
        windows: HashMap<u64, platform::capture::WindowState>,
        monitors: HashMap<String, u64>,
    }

    type Shared = Rc<RefCell<World>>;

    struct Fake(Shared);

    struct FakeTap {
        session: u64,
        tag: u8,
        world: Shared,
    }

    impl Drop for FakeTap {
        fn drop(&mut self) {
            self.world.borrow_mut().log.push(Call::Untap(self.session, self.tag));
        }
    }

    impl Backend for Fake {
        type Session = u64;
        type Tap = FakeTap;
        type OnBuffer = u8;

        fn number(&mut self) -> u64 {
            let mut world = self.0.borrow_mut();
            world.numbers += 1;
            world.numbers
        }
        fn open(&mut self, source: &Source, size: Size, number: u64) -> u64 {
            self.0.borrow_mut().log.push(Call::Open {
                source: source.clone(),
                size,
                number,
            });
            number
        }
        fn close(&mut self, session: u64) {
            self.0.borrow_mut().log.push(Call::Close(session));
        }
        fn tap(&mut self, session: &u64, on_buffer: u8) -> FakeTap {
            self.0.borrow_mut().log.push(Call::Tap(*session, on_buffer));
            FakeTap {
                session: *session,
                tag: on_buffer,
                world: Rc::clone(&self.0),
            }
        }
        fn dropped(&self, _tap: &FakeTap) -> u64 {
            2
        }
        fn window_state(&self, handle: u64) -> Option<platform::capture::WindowState> {
            self.0.borrow().windows.get(&handle).copied()
        }
        fn monitor(&self, path: &str) -> Option<u64> {
            self.0.borrow().monitors.get(path).copied()
        }
    }

    fn hub() -> (Hub<Fake>, Shared) {
        let world = Shared::default();
        (Hub::new(Fake(Rc::clone(&world))), world)
    }

    fn take(world: &Shared) -> Vec<Call> {
        std::mem::take(&mut world.borrow_mut().log)
    }

    const P1080: Size = Size {
        width: 1920,
        height: 1080,
        fps: 60,
    };
    const P720: Size = Size {
        width: 1280,
        height: 720,
        fps: 30,
    };

    fn screen(handle: u64) -> Source {
        Source::Monitor {
            path: "DISPLAY3".into(),
            handle,
        }
    }

    fn screen_key() -> Key {
        Key::Monitor("DISPLAY3".into())
    }

    fn window(title_bar: bool) -> Source {
        Source::Window { handle: 77, title_bar }
    }

    fn set_window(world: &Shared, state: Option<platform::capture::WindowState>) {
        let mut world = world.borrow_mut();
        match state {
            Some(state) => world.windows.insert(77, state),
            None => world.windows.remove(&77),
        };
    }

    use Consumer::{Live, Recording};
    use platform::capture::WindowState as Os;

    #[test]
    fn the_first_consumer_opens_at_its_size_and_the_last_closes() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        assert_eq!(
            hub.acquire(&screen(5), P1080, Recording, now),
            Acquired::Opened { number: 1 }
        );
        assert_eq!(
            take(&world),
            [Call::Open {
                source: screen(5),
                size: P1080,
                number: 1
            }]
        );
        // The live joins: the session's size is its source, not the one it asked.
        let got = hub.acquire(&screen(5), P720, Live, now);
        let Acquired::Joined { number: 1, size, seen } = got else {
            panic!("{got:?}");
        };
        assert_eq!(size, P1080);
        assert_eq!(seen.playing, None);
        assert!(take(&world).is_empty());
        hub.release(&screen_key(), Recording);
        assert!(take(&world).is_empty());
        assert!(hub.holds(&screen_key(), Live));
        assert!(!hub.holds(&screen_key(), Recording));
        hub.release(&screen_key(), Live);
        assert_eq!(take(&world), [Call::Close(1)]);
        assert_eq!(hub.number(&screen_key()), None);
        // Opened again later by the live alone: at the live's size, with a new number.
        assert_eq!(hub.acquire(&screen(5), P720, Live, now).number(), 2);
        assert_eq!(hub.size(&screen_key()), Some(P720));
    }

    #[test]
    fn each_consumer_has_its_own_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, Recording, now);
        assert!(!hub.tap(&screen_key(), Live, Slot::Feed, 2), "not held by the live");
        hub.acquire(&screen(5), P720, Live, now);
        take(&world);
        assert!(hub.tap(&screen_key(), Recording, Slot::Feed, 1));
        assert!(hub.tap(&screen_key(), Live, Slot::Feed, 2));
        assert!(hub.tap(&screen_key(), Live, Slot::View, 3));
        assert_eq!(take(&world), [Call::Tap(1, 1), Call::Tap(1, 2), Call::Tap(1, 3)]);
        assert_eq!(hub.tap_dropped(&screen_key(), Live, Slot::Feed), 2);
        // A second tap in a slot replaces the first, which goes first.
        hub.tap(&screen_key(), Live, Slot::View, 4);
        assert_eq!(take(&world), [Call::Untap(1, 3), Call::Tap(1, 4)]);
        hub.untap(&screen_key(), Live, Slot::View);
        assert_eq!(take(&world), [Call::Untap(1, 4)]);
        // The recording ends: its tap goes, the live's stays.
        hub.release(&screen_key(), Recording);
        assert_eq!(take(&world), [Call::Untap(1, 1)]);
        hub.close_all();
        assert_eq!(take(&world), [Call::Untap(1, 2), Call::Close(1)]);
    }

    #[test]
    fn a_joining_consumer_gets_what_the_session_reported() {
        let (mut hub, _world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, Recording, now);
        let own = Size {
            width: 2560,
            height: 1440,
            fps: 144,
        };
        assert_eq!(hub.playing(1, own), Some(&screen_key()));
        assert_eq!(hub.first_frame(1), None);
        assert_eq!(hub.playing(9, own), None);
        assert_eq!(hub.key_of(1), Some(&screen_key()));
        let got = hub.acquire(&screen(5), P720, Live, now);
        assert_eq!(
            got,
            Acquired::Joined {
                number: 1,
                size: P1080,
                seen: Seen {
                    playing: Some(own),
                    first_frame: true,
                    window: WindowState::Normal,
                    missing: false,
                }
            }
        );
    }

    #[test]
    fn a_window_keeps_the_first_consumers_title_bar() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(false), P1080, Recording, now);
        assert!(matches!(
            hub.acquire(&window(true), P720, Live, now),
            Acquired::Joined { number: 1, .. }
        ));
        assert_eq!(
            take(&world),
            [Call::Open {
                source: window(false),
                size: P1080,
                number: 1
            }]
        );
    }

    #[test]
    fn a_window_minimized_restored_and_closed_reaches_every_consumer() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Minimized));
        hub.acquire(&window(false), P1080, Recording, now);
        // Minimized at the start: the consumer knows from the start, no change.
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().window, WindowState::Minimized);
        let got = hub.acquire(&window(false), P1080, Live, now);
        assert!(matches!(got, Acquired::Joined { seen, .. } if seen.window == WindowState::Minimized));
        assert_eq!(hub.wake(), Some(now + WINDOW_POLL));
        // Not due yet.
        set_window(&world, Some(Os::Normal));
        assert!(hub.tick(now).is_empty());
        let both = vec![Recording, Live];
        let at = now + WINDOW_POLL;
        assert_eq!(
            hub.tick(at),
            [Change {
                key: Key::Window(77),
                consumers: both.clone(),
                what: What::Restored
            }]
        );
        assert_eq!(hub.wake(), Some(at + WINDOW_POLL));
        // Nothing new: no change.
        assert!(hub.tick(at + WINDOW_POLL).is_empty());
        set_window(&world, Some(Os::Minimized));
        let at = at + 2 * WINDOW_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Minimized);
        set_window(&world, None);
        let at = at + WINDOW_POLL;
        assert_eq!(
            hub.tick(at),
            [Change {
                key: Key::Window(77),
                consumers: both,
                what: What::Gone
            }]
        );
        // Gone once: no more checks, and the session's own end says nothing more.
        assert_eq!(hub.wake(), None);
        assert!(hub.tick(at + WINDOW_POLL).is_empty());
        assert_eq!(hub.lost(1, at), None);
        // The consumers leave: closed.
        take(&world);
        hub.release(&Key::Window(77), Recording);
        hub.release(&Key::Window(77), Live);
        assert_eq!(take(&world), [Call::Close(1)]);
    }

    #[test]
    fn a_window_whose_session_ends_is_gone() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P1080, Live, now);
        let change = hub.lost(1, now).unwrap();
        assert_eq!((change.what, change.consumers), (What::Gone, vec![Live]));
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().window, WindowState::Gone);
        assert_eq!(hub.wake(), None);
    }

    #[test]
    fn a_missing_screen_reopens_by_path_with_its_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        hub.acquire(&screen(5), P1080, Recording, now);
        hub.acquire(&screen(5), P720, Live, now);
        hub.tap(&screen_key(), Recording, Slot::Feed, 1);
        hub.tap(&screen_key(), Live, Slot::Feed, 2);
        hub.playing(1, P1080);
        hub.first_frame(1);
        // A screen is not polled while it is there.
        assert_eq!(hub.wake(), None);
        take(&world);

        let change = hub.lost(1, now).unwrap();
        assert_eq!(change.what, What::Missing);
        assert_eq!(change.consumers, [Recording, Live]);
        assert_eq!(take(&world), [Call::Untap(1, 1), Call::Untap(1, 2), Call::Close(1)]);
        assert!(hub.seen(&screen_key()).unwrap().missing);
        assert_eq!(hub.wake(), Some(now + SCREEN_POLL));

        // Not listed: read again a second later.
        let at = now + SCREEN_POLL;
        assert!(hub.tick(at).is_empty());
        assert_eq!(hub.wake(), Some(at + SCREEN_POLL));

        // Listed with a new handle: opened again at its size, with both taps.
        world.borrow_mut().monitors.insert("DISPLAY3".into(), 9);
        let at = at + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 2 });
        assert_eq!(
            take(&world),
            [
                Call::Open {
                    source: screen(9),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
                Call::Tap(2, 2),
            ]
        );
        assert_eq!(hub.wake(), None, "open again: no read until it gives a frame or fails");
        assert_eq!(hub.seen(&screen_key()).unwrap().playing, None);

        // Its first reopen fails (listed before it can be captured): tried again, no change.
        assert_eq!(hub.lost(2, at), None);
        assert_eq!(take(&world), [Call::Untap(2, 1), Call::Untap(2, 2), Call::Close(2)]);
        let at = at + SCREEN_POLL;
        assert_eq!(hub.tick(at)[0].what, What::Reopened { number: 3 });
        take(&world);

        // A late frame of an old session is not the screen's.
        assert_eq!(hub.first_frame(1), None);
        let back = hub.first_frame(3).unwrap();
        assert_eq!((back.what, back.consumers), (What::Back, vec![Recording, Live]));
        assert!(!hub.seen(&screen_key()).unwrap().missing);
        assert_eq!(hub.first_frame(3), None, "back once");
        // The drops of the closed taps are kept.
        assert_eq!(hub.tap_dropped(&screen_key(), Live, Slot::Feed), 6);
    }

    #[test]
    fn resizing_reopens_with_the_taps() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&window(true), P720, Recording, now);
        hub.tap(&Key::Window(77), Recording, Slot::Feed, 1);
        hub.playing(1, P1080);
        take(&world);
        assert_eq!(hub.resize(&Key::Window(77), P1080), Some(2));
        assert_eq!(
            take(&world),
            [
                Call::Untap(1, 1),
                Call::Close(1),
                Call::Open {
                    source: window(true),
                    size: P1080,
                    number: 2
                },
                Call::Tap(2, 1),
            ]
        );
        assert_eq!(hub.size(&Key::Window(77)), Some(P1080));
        assert_eq!(hub.seen(&Key::Window(77)).unwrap().playing, None);
        assert_eq!(hub.resize(&screen_key(), P1080), None);
    }

    #[test]
    fn only_a_sessions_only_consumer_is_alone() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        assert!(!hub.alone(&Key::Window(77), Live), "not open");
        hub.acquire(&window(true), P720, Live, now);
        assert!(hub.alone(&Key::Window(77), Live));
        assert!(!hub.alone(&Key::Window(77), Recording));
        hub.acquire(&window(true), P720, Recording, now);
        assert!(!hub.alone(&Key::Window(77), Live));
        assert!(!hub.alone(&Key::Window(77), Recording));
        hub.release(&Key::Window(77), Live);
        assert!(hub.alone(&Key::Window(77), Recording));
    }

    #[test]
    fn screens_and_windows_are_independent() {
        let (mut hub, world) = hub();
        let now = Instant::now();
        set_window(&world, Some(Os::Normal));
        hub.acquire(&screen(5), P1080, Recording, now);
        hub.acquire(&window(false), P720, Live, now);
        assert_eq!(hub.number(&screen_key()), Some(1));
        assert_eq!(hub.number(&Key::Window(77)), Some(2));
        take(&world);
        hub.release(&Key::Window(77), Recording);
        assert!(take(&world).is_empty(), "the recording does not hold the window");
        hub.release(&Key::Window(77), Live);
        assert_eq!(take(&world), [Call::Close(2)]);
        assert!(hub.holds(&screen_key(), Recording));
        // A lost window does not touch the screen.
        assert_eq!(hub.lost(2, now), None);
    }
}
