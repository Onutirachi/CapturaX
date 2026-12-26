//! Viewer keys, the password throttle, the viewer count and limit (research R9, R11, data-model.md
//! "Server side"). Pure but for the keys' random bits: the clock comes in as `now`, so the tests
//! walk time by hand.
//!
//! A page asks for a key once ([`Viewers::mint`]); every media and event route needs it. A key is
//! a viewer while media flows to it: counted from its first chunk written
//! ([`Viewers::media_written`]) until its stream closes or 4 s pass without an HLS request, and its
//! event stream closed too: a page in the background stops its media and is still a viewer
//! (FR-024c). The
//! limit is checked when a key that holds no place asks for media ([`Viewers::admit`]).

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use crate::clients::{self, Client};

/// Failures from one client answered at once before the waits start (research R9).
const FREE_FAILURES: u32 = 3;
/// The longest wait between two tries from one client.
const MAX_WAIT: Duration = Duration::from_secs(30);
/// A client's failures are forgotten after this long without a new one.
const FAILURES_FORGOTTEN: Duration = Duration::from_secs(10 * 60);
/// Wrong passwords from every client together, within [`WRONG_WINDOW`], past which the answers are
/// late (contracts/server-limits.md).
const FREE_WRONG: usize = 20;
/// The time [`FREE_WRONG`] counts.
const WRONG_WINDOW: Duration = Duration::from_secs(60);
/// A key with no open stream stops being a viewer this long after its last HLS request (R11).
const HLS_IDLE: Duration = Duration::from_secs(4);
/// How long a viewer keeps its place across a restart (Apply) to reconnect (R11).
const RESTART_HOLD: Duration = Duration::from_secs(10);
/// The most keys kept; a key minted past it drops the idle key unused the longest.
const MAX_KEYS: usize = 1024;
/// The most `/live.mp4` connections of one key (contracts/server-limits.md): two, as one tab taking
/// the live from another overlaps it for a moment.
const MAX_STREAMS: usize = 2;

/// A viewer key: 128 random bits as 22 characters of base64url without padding.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key(String);

impl Key {
    /// A new random key.
    fn new() -> Self {
        let mut bits = [0u8; 16];
        getrandom::fill(&mut bits).expect("the OS random source must answer");
        Self(base64url(&bits))
    }

    /// The key a request carries (`?k=`), whatever it is; [`Viewers`] decides whether it is one.
    pub fn from_request(text: &str) -> Self {
        Self(text.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The answer to a key request (`POST /api/key`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mint {
    /// `200 {"key": …}`.
    Key(Key),
    /// `401`: wrong password.
    Wrong,
    /// `429` with `Retry-After`: the client is in its wait after repeated failures.
    Wait(Duration),
    /// `503`: no room to remember this client's failures, every remembered client is in its wait.
    /// The password was not looked at: the answer says nothing about it.
    Busy,
}

/// What media a key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Media {
    /// `/live.mp4` on the connection with this id: a place while it is open.
    Stream(u64),
    /// Any `/hls/…` request: a place for 4 s after it.
    Hls,
}

/// The answer to a media request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admit {
    Ok,
    /// `403 {"full": true}`: the live is at its viewer limit.
    Full,
    /// `403`: no key, or a revoked one.
    Unknown,
}

/// What the server knows about one key.
#[derive(Debug)]
struct Viewer {
    /// The ids of the `/live.mp4` connections open with this key, oldest first.
    streams: VecDeque<u64>,
    /// `/api/events` connections open with this key.
    events: u32,
    /// The last `/hls/…` request.
    last_hls: Option<Instant>,
    /// Counted in [`Viewers::count`]: media was written to it and has not stopped.
    counted: bool,
    /// Its place is kept until then after a restart, for it to reconnect.
    held_until: Option<Instant>,
    /// Its mint or its last media request: the idle key unused the longest goes first.
    last_used: Instant,
}

impl Viewer {
    /// Media flows to it now, or will (a stream open, a recent HLS request).
    fn active(&self, now: Instant) -> bool {
        !self.streams.is_empty()
            || self
                .last_hls
                .is_some_and(|t| now.saturating_duration_since(t) < HLS_IDLE)
    }

    /// It takes one of the limit's places.
    fn holds_place(&self, now: Instant) -> bool {
        self.active(now) || self.held_until.is_some_and(|t| now < t) || (self.counted && self.events > 0)
    }

    /// Nothing is lost by dropping it: no place held, not counted.
    fn idle(&self, now: Instant) -> bool {
        !self.counted && !self.holds_place(now)
    }
}

/// A client's password failures.
#[derive(Debug)]
struct Failures {
    count: u32,
    last: Instant,
    /// No try is answered before then.
    next_try: Instant,
}

/// The keys, the throttle and the count (research R9, R11).
#[derive(Debug)]
pub struct Viewers {
    password: String,
    /// The most viewers at once; 0 = no limit.
    limit: u32,
    keys: HashMap<Key, Viewer>,
    failures: HashMap<Client, Failures>,
    /// When the last wrong passwords came, from every client, oldest first: one more than
    /// [`FREE_WRONG`], all that [`Self::answers_late`] needs.
    wrong: VecDeque<Instant>,
}

impl Viewers {
    /// `password` empty: none.
    pub fn new(password: &str, limit: u32) -> Self {
        Self {
            password: password.to_owned(),
            limit,
            keys: HashMap::new(),
            failures: HashMap::new(),
            wrong: VecDeque::with_capacity(FREE_WRONG + 1),
        }
    }

    /// `POST /api/key` from `client`: a new key when `given` is the password (empty only when
    /// none is set), after the client's wait if it failed too often.
    pub fn mint(&mut self, given: &str, client: Client, now: Instant) -> Mint {
        self.mint_or_keep(given, None, client, now)
    }

    /// [`Self::mint`] for a browser that has the key `known`: the same key while it is one of the
    /// live's, so the browser's tabs are one viewer (FR-028a).
    pub fn mint_or_keep(&mut self, given: &str, known: Option<Key>, client: Client, now: Instant) -> Mint {
        self.failures
            .retain(|_, f| now.saturating_duration_since(f.last) < FAILURES_FORGOTTEN);
        if let Some(f) = self.failures.get(&client)
            && now < f.next_try
        {
            return Mint::Wait(f.next_try - now);
        }
        let idle_since = |f: &Failures| (now >= f.next_try).then_some(f.last);
        if !clients::make_room(&mut self.failures, client, idle_since) {
            return Mint::Busy;
        }
        if !same_secret(given.as_bytes(), self.password.as_bytes()) {
            let f = self.failures.entry(client).or_insert(Failures {
                count: 0,
                last: now,
                next_try: now,
            });
            f.count += 1;
            f.last = now;
            f.next_try = now + wait_after(f.count);
            if self.wrong.len() > FREE_WRONG {
                self.wrong.pop_front();
            }
            self.wrong.push_back(now);
            return Mint::Wrong;
        }
        if let Some(known) = known
            && let Some(viewer) = self.keys.get_mut(&known)
        {
            viewer.last_used = now;
            return Mint::Key(known);
        }
        if self.keys.len() >= MAX_KEYS {
            self.drop_idle_key(now);
        }
        let key = Key::new();
        self.keys.insert(
            key.clone(),
            Viewer {
                streams: VecDeque::new(),
                events: 0,
                last_hls: None,
                counted: false,
                held_until: None,
                last_used: now,
            },
        );
        Mint::Key(key)
    }

    /// More than 20 wrong passwords came in the last minute, from every client together: the answer
    /// to a password is held back, right or wrong. Never a refusal, which would let anyone lock the
    /// friends out (reliability FR-020).
    pub fn answers_late(&self, now: Instant) -> bool {
        self.wrong.len() > FREE_WRONG
            && self
                .wrong
                .front()
                .is_some_and(|t| now.saturating_duration_since(*t) < WRONG_WINDOW)
    }

    /// The key is one of the live's (events, and every media request before [`Self::admit`]).
    pub fn is_valid(&self, key: &Key) -> bool {
        self.keys.contains_key(key)
    }

    /// A media request with `key`. `Ok` takes a place: for a [`Media::Stream`], close
    /// the connection [`Self::extra_stream`] gives, and call [`Self::stream_closed`] when its own ends,
    /// whatever happened.
    pub fn admit(&mut self, key: &Key, media: Media, now: Instant) -> Admit {
        let Some(viewer) = self.keys.get(key) else {
            return Admit::Unknown;
        };
        if !viewer.holds_place(now) && self.limit > 0 {
            let taken = self.keys.values().filter(|v| v.holds_place(now)).count();
            if taken >= self.limit as usize {
                return Admit::Full;
            }
        }
        let viewer = self.keys.get_mut(key).expect("checked above");
        match media {
            Media::Stream(id) => viewer.streams.push_back(id),
            Media::Hls => viewer.last_hls = Some(now),
        }
        viewer.held_until = None;
        viewer.last_used = now;
        Admit::Ok
    }

    /// The oldest `/live.mp4` connection of `key` when it has more than two, to be closed: it no
    /// longer counts (reliability FR-021).
    pub fn extra_stream(&mut self, key: &Key) -> Option<u64> {
        let viewer = self.keys.get_mut(key)?;
        if viewer.streams.len() <= MAX_STREAMS {
            return None;
        }
        viewer.streams.pop_front()
    }

    /// A chunk (or an HLS segment) was written to `key`: it is counted from now.
    pub fn media_written(&mut self, key: &Key) {
        if let Some(viewer) = self.keys.get_mut(key) {
            viewer.counted = true;
        }
    }

    /// The `/live.mp4` connection `id` admitted with `key` ended.
    pub fn stream_closed(&mut self, key: &Key, id: u64, now: Instant) {
        if let Some(viewer) = self.keys.get_mut(key) {
            viewer.streams.retain(|s| *s != id);
            drop_stopped(viewer, now);
        }
    }

    /// An event stream opened with `key`: once the key is counted, it stays a viewer while one is open,
    /// with or without media (FR-024c). Call [`Self::events_closed`] when the connection ends.
    pub fn events_opened(&mut self, key: &Key) {
        if let Some(viewer) = self.keys.get_mut(key) {
            viewer.events += 1;
        }
    }

    /// An event stream opened with `key` ended.
    pub fn events_closed(&mut self, key: &Key, now: Instant) {
        if let Some(viewer) = self.keys.get_mut(key) {
            viewer.events = viewer.events.saturating_sub(1);
            drop_stopped(viewer, now);
        }
    }

    /// Drops the viewers whose media stopped by time (an HLS player gone, a restart's hold
    /// over). Called at least once a second.
    pub fn tick(&mut self, now: Instant) {
        for viewer in self.keys.values_mut() {
            drop_stopped(viewer, now);
        }
    }

    /// A restart (Apply) is about to close every media connection: each viewer keeps its place
    /// and its count for 10 s to reconnect. Call before the connections close.
    pub fn restart(&mut self, now: Instant) {
        for viewer in self.keys.values_mut() {
            if viewer.counted || viewer.holds_place(now) {
                viewer.held_until = Some(now + RESTART_HOLD);
            }
        }
    }

    /// Sets the password; a changed one revokes every key. Returns whether it changed.
    pub fn set_password(&mut self, password: &str) -> bool {
        if password == self.password {
            return false;
        }
        password.clone_into(&mut self.password);
        self.revoke_all();
        true
    }

    /// 0 = no limit. Viewers over a lowered limit stay; new ones wait for a place.
    pub fn set_limit(&mut self, limit: u32) {
        self.limit = limit;
    }

    /// Every key dies (a password change, the end of the live).
    pub fn revoke_all(&mut self) {
        self.keys.clear();
    }

    /// The viewers now (the app's footer and bubble).
    pub fn count(&self) -> usize {
        self.keys.values().filter(|v| v.counted).count()
    }

    /// A key needs a password (`/api/status`).
    pub fn has_password(&self) -> bool {
        !self.password.is_empty()
    }

    /// Makes room for a key: drops the idle key unused the longest. When every key holds a place
    /// (places last 4 s after an HLS request, 10 s after a restart), the table grows past the cap
    /// until places free.
    fn drop_idle_key(&mut self, now: Instant) {
        let oldest = self
            .keys
            .iter()
            .filter(|(_, v)| v.idle(now))
            .min_by_key(|(_, v)| v.last_used)
            .map(|(k, _)| k.clone());
        if let Some(key) = oldest {
            self.keys.remove(&key);
        }
    }
}

/// Uncounts a viewer that left: no stream open, no recent HLS request, no hold, no event stream.
fn drop_stopped(viewer: &mut Viewer, now: Instant) {
    if !viewer.holds_place(now) {
        viewer.counted = false;
        viewer.held_until = None;
    }
}

/// The wait after a client's `failures`-th failure: none for the first 3, then 1 s, 2 s,
/// 4 s … up to 30 s (research R9).
fn wait_after(failures: u32) -> Duration {
    if failures <= FREE_FAILURES {
        return Duration::ZERO;
    }
    let doublings = (failures - FREE_FAILURES - 1).min(5);
    Duration::from_secs(1 << doublings).min(MAX_WAIT)
}

/// `given == set` in a time that depends only on `given`'s length (the side the client chooses),
/// so the answer's time says nothing about the password.
fn same_secret(given: &[u8], set: &[u8]) -> bool {
    let mut diff = u8::from(given.len() != set.len());
    for (i, g) in given.iter().enumerate() {
        let s = if set.is_empty() { 0 } else { set[i % set.len()] };
        diff |= std::hint::black_box(g ^ s);
    }
    diff == 0
}

/// Base64url (RFC 4648 §5) without padding.
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = group
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..=group.len() {
            text.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use crate::clients::MAX_CLIENTS;

    const A: Client = Client::of(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)));
    const B: Client = Client::of(IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)));

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn key(v: &mut Viewers, now: Instant) -> Key {
        match v.mint("", A, now) {
            Mint::Key(k) => k,
            other => panic!("no key: {other:?}"),
        }
    }

    /// A viewer watching through `/live.mp4`.
    fn watcher(v: &mut Viewers, now: Instant) -> Key {
        let k = key(v, now);
        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Ok);
        v.media_written(&k);
        k
    }

    #[test]
    fn base64url_follows_the_rfc() {
        // RFC 4648 §10, without padding, and the two characters that differ from base64.
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(b"foob"), "Zm9vYg");
        assert_eq!(base64url(b"fooba"), "Zm9vYmE");
        assert_eq!(base64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        assert_eq!(base64url(&[0xff; 16]), "_____________________w");
    }

    #[test]
    fn keys_are_22_base64url_chars_and_differ() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let mut seen = HashSet::new();
        for _ in 0..200 {
            let k = key(&mut v, now);
            assert_eq!(k.as_str().len(), 22);
            assert!(
                k.as_str()
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            );
            assert!(v.is_valid(&k));
            assert!(seen.insert(k));
        }
    }

    #[test]
    fn the_password_gives_a_key_and_a_wrong_one_does_not() {
        let now = Instant::now();
        let mut v = Viewers::new("sesame", 0);
        assert!(matches!(v.mint("sesame", A, now), Mint::Key(_)));
        for wrong in ["", "Sesame", "sesam", "sesame ", "sesamesesame", "x"] {
            assert_eq!(v.mint(wrong, B, now), Mint::Wrong, "{wrong:?}");
            v.failures.clear();
        }
    }

    #[test]
    fn an_empty_password_works_only_when_none_is_set() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        assert!(matches!(v.mint("", A, now), Mint::Key(_)));
        assert_eq!(v.mint("anything", A, now), Mint::Wrong);
        let mut v = Viewers::new("p", 0);
        assert_eq!(v.mint("", A, now), Mint::Wrong);
    }

    #[test]
    fn same_secret_compares_whole_values() {
        assert!(same_secret(b"", b""));
        assert!(same_secret(b"abc", b"abc"));
        assert!(!same_secret(b"abc", b"abd"));
        assert!(!same_secret(b"abc", b"abcabc"));
        assert!(!same_secret(b"abcabc", b"abc"));
        assert!(!same_secret(b"", b"abc"));
        assert!(!same_secret(b"a", b""));
    }

    #[test]
    fn waits_grow_after_three_failures_up_to_30_s() {
        let expected = [0, 0, 0, 1, 2, 4, 8, 16, 30, 30, 30];
        for (i, s) in expected.into_iter().enumerate() {
            assert_eq!(wait_after(i as u32 + 1), secs(s), "failure {}", i + 1);
        }
        assert_eq!(wait_after(u32::MAX), secs(30));
    }

    #[test]
    fn an_address_waits_after_repeated_failures() {
        let start = Instant::now();
        let mut v = Viewers::new("p", 0);
        let mut now = start;
        for _ in 0..3 {
            assert_eq!(v.mint("x", A, now), Mint::Wrong);
        }
        assert_eq!(v.mint("x", A, now), Mint::Wrong); // the 4th: answered, then 1 s
        assert_eq!(
            v.mint("p", A, now),
            Mint::Wait(secs(1)),
            "even the right password waits"
        );
        now += Duration::from_millis(400);
        assert_eq!(v.mint("x", A, now), Mint::Wait(Duration::from_millis(600)));
        assert_eq!(v.mint("x", B, now), Mint::Wrong, "another address does not wait");
        now = start + secs(1);
        assert_eq!(v.mint("x", A, now), Mint::Wrong); // the 5th, then 2 s
        assert_eq!(v.mint("x", A, now + secs(1)), Mint::Wait(secs(1)));
        now += secs(2);
        assert!(matches!(v.mint("p", A, now), Mint::Key(_)));
    }

    #[test]
    fn failures_are_forgotten_after_10_minutes_without_one() {
        let mut now = Instant::now();
        let mut v = Viewers::new("p", 0);
        for _ in 0..8 {
            assert_eq!(v.mint("x", A, now), Mint::Wrong);
            now += secs(30);
        }
        // 8 failures: the next wait is 16 s, but 10 minutes pass first.
        now += secs(10 * 60);
        for _ in 0..4 {
            assert_eq!(v.mint("x", A, now), Mint::Wrong, "the count started again");
        }
        assert_eq!(v.mint("x", A, now), Mint::Wait(secs(1)));
        assert_eq!(v.failures.len(), 1);
        v.mint("p", B, now + secs(10 * 60));
        assert!(v.failures.is_empty(), "old records are dropped");
    }

    #[test]
    fn a_failure_within_10_minutes_keeps_the_count() {
        let mut now = Instant::now();
        let mut v = Viewers::new("p", 0);
        for _ in 0..4 {
            v.mint("x", A, now);
        }
        now += secs(9 * 60);
        assert_eq!(v.mint("x", A, now), Mint::Wrong); // the 5th
        assert_eq!(v.mint("x", A, now), Mint::Wait(secs(2)));
    }

    #[test]
    fn wrong_passwords_from_one_network_share_the_wait() {
        let now = Instant::now();
        let mut v = Viewers::new("p", 0);
        let network = 0x2001_0db8_0001_0002_u128 << 64;
        for i in 0..10_000 {
            let client = Client::of(IpAddr::V6(Ipv6Addr::from_bits(network | i)));
            let expected = if i < 4 { Mint::Wrong } else { Mint::Wait(secs(1)) };
            assert_eq!(v.mint("x", client, now), expected, "{i}");
        }
        assert_eq!(v.failures.len(), 1);
        assert!(matches!(v.mint("p", A, now), Mint::Key(_)));
    }

    #[test]
    fn a_full_failure_table_drops_the_one_unused_longest_that_does_not_wait() {
        let start = Instant::now();
        let mut v = Viewers::new("p", 0);
        let nth = |i: usize| Client::of(IpAddr::V6(Ipv6Addr::from_bits((i as u128) << 64)));
        // The first, the oldest, is in its wait.
        assert_eq!(v.mint("x", nth(0), start), Mint::Wrong);
        v.failures.get_mut(&nth(0)).unwrap().next_try = start + secs(30);
        for i in 1..MAX_CLIENTS {
            assert_eq!(
                v.mint("x", nth(i), start + Duration::from_millis(i as u64)),
                Mint::Wrong
            );
        }
        let now = start + secs(10);
        assert_eq!(v.mint("x", nth(MAX_CLIENTS), now), Mint::Wrong);
        assert_eq!(v.failures.len(), MAX_CLIENTS);
        assert!(v.failures.contains_key(&nth(0)));
        assert!(!v.failures.contains_key(&nth(1)));

        // Every one in its wait: a new client is told to come back, right password or not.
        v.failures.values_mut().for_each(|f| f.next_try = now + secs(1));
        assert_eq!(v.mint("x", A, now), Mint::Busy);
        assert_eq!(v.mint("p", A, now), Mint::Busy);
        assert!(matches!(v.mint("p", A, now + secs(1)), Mint::Key(_)));
    }

    #[test]
    fn answers_are_late_while_the_last_minute_has_over_20_wrong_passwords() {
        let start = Instant::now();
        let mut v = Viewers::new("p", 0);
        let nth = |i: u64| Client::of(IpAddr::V4(Ipv4Addr::from_bits(i as u32)));
        // One a second, each from its own client: none waits on its own.
        for i in 0..20 {
            assert_eq!(v.mint("x", nth(i), start + secs(i)), Mint::Wrong);
            assert!(!v.answers_late(start + secs(i)), "{i}");
        }
        let now = start + secs(20);
        assert!(matches!(v.mint("p", A, now), Mint::Key(_)));
        assert!(!v.answers_late(now), "a right password does not count");
        assert_eq!(v.mint("x", nth(20), now), Mint::Wrong);
        assert!(v.answers_late(now), "the 21st");
        assert!(matches!(v.mint("p", A, now), Mint::Key(_)), "late, but never refused");
        assert!(v.answers_late(start + Duration::from_millis(59_999)));
        assert!(!v.answers_late(start + secs(60)), "20 in the last minute");
        assert_eq!(v.mint("x", nth(21), start + secs(60)), Mint::Wrong);
        assert!(v.answers_late(start + secs(60)), "21 again");
        assert!(!v.answers_late(start + secs(61)));

        for i in 0..1000 {
            v.mint("x", nth(i), start + secs(120));
        }
        assert_eq!(v.wrong.len(), FREE_WRONG + 1, "the record does not grow");
    }

    #[test]
    fn revoked_and_unknown_keys_are_refused() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let k = key(&mut v, now);
        let forged = Key::from_request("AAAAAAAAAAAAAAAAAAAAAA");
        assert!(!v.is_valid(&forged));
        assert_eq!(v.admit(&forged, Media::Stream(1), now), Admit::Unknown);
        assert_eq!(v.admit(&Key::from_request(""), Media::Hls, now), Admit::Unknown);
        v.revoke_all();
        assert!(!v.is_valid(&k));
        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Unknown);
        assert_eq!(v.count(), 0);
    }

    #[test]
    fn a_new_password_revokes_every_key() {
        let now = Instant::now();
        let mut v = Viewers::new("a", 0);
        let Mint::Key(k) = v.mint("a", A, now) else { panic!() };
        assert!(!v.set_password("a"), "unchanged");
        assert!(v.is_valid(&k));
        assert!(v.set_password("b"));
        assert!(!v.is_valid(&k));
        assert_eq!(v.mint("a", A, now), Mint::Wrong);
        assert!(matches!(v.mint("b", A, now), Mint::Key(_)));
    }

    #[test]
    fn a_stream_viewer_is_counted_from_its_first_chunk_until_it_closes() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let k = key(&mut v, now);
        assert_eq!(v.count(), 0, "a key alone is no viewer");
        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Ok);
        assert_eq!(v.count(), 0, "not before a chunk");
        v.media_written(&k);
        assert_eq!(v.count(), 1);
        v.tick(now + secs(60));
        assert_eq!(v.count(), 1, "an open stream stays counted");
        v.stream_closed(&k, 1, now + secs(60));
        assert_eq!(v.count(), 0);
        assert!(v.is_valid(&k), "the key lives on");
    }

    #[test]
    fn a_viewer_without_media_stays_one_while_its_events_are_open() {
        let now = Instant::now();
        let mut v = Viewers::new("", 1);
        let k = key(&mut v, now);
        let other = key(&mut v, now);
        // Events alone make no viewer and take no place.
        v.events_opened(&k);
        assert_eq!(v.count(), 0);
        assert_eq!(v.admit(&other, Media::Stream(1), now), Admit::Ok);
        v.stream_closed(&other, 1, now);

        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Ok);
        v.media_written(&k);
        v.stream_closed(&k, 1, now);
        v.tick(now + secs(3600));
        assert_eq!(v.count(), 1, "stopped in the background");
        assert_eq!(v.admit(&other, Media::Stream(1), now + secs(3600)), Admit::Full);
        assert_eq!(v.admit(&k, Media::Stream(1), now + secs(3600)), Admit::Ok);
        v.stream_closed(&k, 1, now + secs(3601));

        // An Apply meanwhile.
        v.restart(now + secs(3602));
        v.tick(now + secs(3700));
        assert_eq!(v.count(), 1);
        v.events_closed(&k, now + secs(3700));
        assert_eq!(v.count(), 0);
        assert_eq!(v.admit(&other, Media::Stream(1), now + secs(3700)), Admit::Ok);
    }

    #[test]
    fn closing_the_events_first_leaves_the_media_counted() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let k = watcher(&mut v, now);
        v.events_opened(&k);
        v.events_closed(&k, now);
        assert_eq!(v.count(), 1);
        v.stream_closed(&k, 1, now);
        assert_eq!(v.count(), 0);
    }

    #[test]
    fn two_streams_with_one_key_count_once_until_both_close() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let k = watcher(&mut v, now);
        assert_eq!(v.admit(&k, Media::Stream(2), now), Admit::Ok);
        assert_eq!(v.extra_stream(&k), None);
        v.media_written(&k);
        assert_eq!(v.count(), 1);
        v.stream_closed(&k, 1, now);
        assert_eq!(v.count(), 1);
        v.stream_closed(&k, 1, now); // an extra close changes nothing
        assert_eq!(v.count(), 1);
        v.stream_closed(&k, 2, now);
        assert_eq!(v.count(), 0);
    }

    #[test]
    fn a_third_stream_of_a_key_closes_its_oldest() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        let (k, other) = (watcher(&mut v, now), watcher(&mut v, now));
        assert_eq!(v.admit(&k, Media::Stream(2), now), Admit::Ok);
        assert_eq!(v.admit(&k, Media::Stream(3), now), Admit::Ok);
        assert_eq!(v.extra_stream(&other), None, "each key has its own two");
        assert_eq!(v.extra_stream(&k), Some(1));
        assert_eq!(v.extra_stream(&k), None);
        v.stream_closed(&k, 1, now);
        // The two left still count, and the next one closes the oldest of them.
        assert_eq!(v.count(), 2);
        assert_eq!(v.admit(&k, Media::Stream(4), now), Admit::Ok);
        assert_eq!(v.extra_stream(&k), Some(2));
        // One that ended by itself leaves its room.
        v.stream_closed(&k, 3, now);
        assert_eq!(v.admit(&k, Media::Stream(5), now), Admit::Ok);
        assert_eq!(v.extra_stream(&k), None);
    }

    #[test]
    fn an_hls_viewer_stops_4_s_after_its_last_request() {
        let start = Instant::now();
        let mut v = Viewers::new("", 0);
        let k = key(&mut v, start);
        assert_eq!(v.admit(&k, Media::Hls, start), Admit::Ok);
        v.media_written(&k);
        assert_eq!(v.count(), 1);
        assert_eq!(v.admit(&k, Media::Hls, start + secs(3)), Admit::Ok);
        v.tick(start + secs(6));
        assert_eq!(v.count(), 1, "3.0 s after the last request");
        v.tick(start + Duration::from_millis(6_999));
        assert_eq!(v.count(), 1);
        v.tick(start + secs(7));
        assert_eq!(v.count(), 0);
    }

    #[test]
    fn the_limit_refuses_a_new_viewer_and_frees_places() {
        let now = Instant::now();
        let mut v = Viewers::new("", 2);
        let a = watcher(&mut v, now);
        let _b = watcher(&mut v, now);
        let c = key(&mut v, now);
        assert_eq!(v.admit(&c, Media::Stream(1), now), Admit::Full);
        assert_eq!(v.admit(&c, Media::Hls, now), Admit::Full);
        assert_eq!(
            v.admit(&a, Media::Stream(1), now),
            Admit::Ok,
            "a counted viewer is not refused"
        );
        v.stream_closed(&a, 1, now);
        v.stream_closed(&a, 1, now);
        assert_eq!(v.admit(&c, Media::Stream(1), now), Admit::Ok);
        v.media_written(&c);
        assert_eq!(v.count(), 2);
    }

    #[test]
    fn an_admitted_viewer_holds_its_place_before_its_first_chunk() {
        let now = Instant::now();
        let mut v = Viewers::new("", 1);
        let a = key(&mut v, now);
        let b = key(&mut v, now);
        assert_eq!(v.admit(&a, Media::Stream(1), now), Admit::Ok);
        assert_eq!(v.admit(&b, Media::Stream(1), now), Admit::Full);
        v.stream_closed(&a, 1, now); // gone before any chunk
        assert_eq!(v.admit(&b, Media::Stream(1), now), Admit::Ok);
    }

    #[test]
    fn zero_is_no_limit_and_the_limit_can_change() {
        let now = Instant::now();
        let mut v = Viewers::new("", 0);
        for _ in 0..100 {
            watcher(&mut v, now);
        }
        assert_eq!(v.count(), 100);
        v.set_limit(10);
        assert_eq!(v.count(), 100, "viewers over a lowered limit stay");
        let k = key(&mut v, now);
        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Full);
        v.set_limit(0);
        assert_eq!(v.admit(&k, Media::Stream(1), now), Admit::Ok);
    }

    #[test]
    fn a_viewer_keeps_its_place_10_s_across_a_restart() {
        let start = Instant::now();
        let mut v = Viewers::new("", 1);
        let a = watcher(&mut v, start);
        let b = key(&mut v, start);
        v.restart(start);
        v.stream_closed(&a, 1, start); // the restart closes the media connections
        assert_eq!(v.count(), 1, "still counted while it reconnects");
        assert_eq!(
            v.admit(&b, Media::Stream(1), start + secs(5)),
            Admit::Full,
            "the place is kept"
        );
        assert_eq!(v.admit(&a, Media::Stream(1), start + secs(9)), Admit::Ok);
        v.media_written(&a);
        v.tick(start + secs(30));
        assert_eq!(v.count(), 1, "back to a plain open stream");
        assert_eq!(v.admit(&b, Media::Stream(1), start + secs(30)), Admit::Full);
    }

    #[test]
    fn a_viewer_that_does_not_come_back_loses_its_place_after_10_s() {
        let start = Instant::now();
        let mut v = Viewers::new("", 1);
        let a = watcher(&mut v, start);
        let b = key(&mut v, start);
        v.restart(start);
        v.stream_closed(&a, 1, start);
        v.tick(start + Duration::from_millis(9_999));
        assert_eq!(v.count(), 1);
        v.tick(start + secs(10));
        assert_eq!(v.count(), 0);
        assert_eq!(v.admit(&b, Media::Stream(1), start + secs(10)), Admit::Ok);
        assert_eq!(
            v.admit(&a, Media::Stream(1), start + secs(10)),
            Admit::Full,
            "too late: b took it"
        );
    }

    #[test]
    fn the_key_table_is_capped_and_drops_the_idle_key_unused_longest() {
        let start = Instant::now();
        let mut v = Viewers::new("", 0);
        let watching = watcher(&mut v, start);
        let first_idle = key(&mut v, start + secs(1));
        let used_later = key(&mut v, start + secs(2));
        for i in 3..MAX_KEYS as u64 {
            key(&mut v, start + secs(3) + Duration::from_millis(i));
        }
        assert_eq!(v.keys.len(), MAX_KEYS);
        // `used_later` asked for media and stopped: used after every other idle key.
        assert_eq!(v.admit(&used_later, Media::Hls, start + secs(10)), Admit::Ok);
        let later = start + secs(20);
        v.tick(later);

        let new = key(&mut v, later);
        assert_eq!(v.keys.len(), MAX_KEYS);
        assert!(v.is_valid(&new));
        assert!(!v.is_valid(&first_idle), "the idle key unused the longest went");
        assert!(v.is_valid(&watching), "a watching viewer is never dropped");
        assert!(v.is_valid(&used_later));
        for _ in 0..MAX_KEYS * 2 {
            key(&mut v, later);
        }
        assert_eq!(v.keys.len(), MAX_KEYS);
        assert!(v.is_valid(&watching));
        assert_eq!(v.count(), 1);
    }

    #[test]
    fn the_status_tells_whether_a_password_is_needed() {
        let mut v = Viewers::new("", 0);
        assert!(!v.has_password());
        v.set_password("p");
        assert!(v.has_password());
    }

    #[test]
    fn a_restart_holds_nothing_for_keys_without_media() {
        let start = Instant::now();
        let mut v = Viewers::new("", 1);
        let idle = key(&mut v, start);
        let other = key(&mut v, start);
        v.restart(start);
        assert_eq!(v.admit(&other, Media::Stream(1), start), Admit::Ok);
        assert_eq!(v.admit(&idle, Media::Stream(1), start), Admit::Full);
    }

    #[test]
    fn a_browser_keeps_its_key_while_the_live_has_it() {
        let now = Instant::now();
        let mut v = Viewers::new("sesame", 1);
        let Mint::Key(key) = v.mint("sesame", A, now) else {
            panic!()
        };
        let again = v.mint_or_keep("sesame", Some(key.clone()), A, now);
        assert_eq!(again, Mint::Key(key.clone()));
        // The key is no way around the password.
        assert_eq!(v.mint_or_keep("nope", Some(key.clone()), A, now), Mint::Wrong);

        // Two tabs: one viewer, one place, through the hand-over.
        assert_eq!(v.admit(&key, Media::Stream(1), now), Admit::Ok);
        v.media_written(&key);
        assert_eq!(v.admit(&key, Media::Stream(2), now), Admit::Ok);
        assert_eq!(v.count(), 1);
        v.stream_closed(&key, 1, now);
        assert_eq!(v.count(), 1);

        v.set_password("new");
        let Mint::Key(other) = v.mint_or_keep("new", Some(key.clone()), A, now) else {
            panic!()
        };
        assert_ne!(other, key, "a revoked key does not come back");
        assert!(!v.is_valid(&key));
    }
}
