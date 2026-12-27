//! The HTTP server of the live (research R6, contracts/http.md): std threads and `httparse` on the
//! one dual-stack listener the app bound with `platform::net::listen` (the bind is an OS call,
//! constitution IV). An acceptor thread admits connections within the limits; each connection
//! gets a thread that reads heads with a deadline, answers the fixed routes and closes on any
//! error. Nothing a request carries ever reaches the file system: the routes are a fixed table
//! compared exactly.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::assets::{self, Asset};
use crate::chunks::{Bytes, Chunk, Chunker, KeyWindow, Piece};
use crate::clients::{self, Client};
use crate::events::{self, Events, State};
use crate::hls::Hls;
use crate::viewers::{Admit, Key, Media, Mint, Viewers};

/// A request must be complete within this long (`408`)...
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
/// ...or this long while more than [`CROWDED`] connections are open (reliability FR-022).
const HEAD_TIMEOUT_CROWDED: Duration = Duration::from_secs(1);
/// The longest request head (`431`).
const MAX_HEAD: usize = 8 * 1024;
/// The most header lines in a head (`431` past it).
const MAX_HEADERS: usize = 64;
/// The longest request body (`413`): a password.
const MAX_BODY: usize = 256;
/// Connections open at once, all clients. One more closes the connection waiting the longest for a
/// request (`503` when every one has a request in progress).
const MAX_CONNECTIONS: usize = 128;
/// Past this many open, only a request with a valid key is served (`503` for the others): the last
/// 16 places are the viewers'.
const OPEN_TO_ALL: usize = 112;
/// Past this many open (three quarters), requests have less time to arrive.
const CROWDED: usize = 96;
/// Connections open at once from one client (`429` past it): ten viewers behind one router opening
/// the page at once, 6 connections each (research R6).
const MAX_PER_CLIENT: u32 = 64;
/// Requests a second from one client, once its burst is spent (`429` past it).
const REQUESTS_PER_SECOND: f64 = 30.0;
/// The requests a client may make at once: the same ten pages, each asking for every file. A
/// browser does not ask again for a refused script, so a page over the limit would never start.
const REQUEST_BURST: f64 = 400.0;
/// A client's record is forgotten this long after its last connection or request.
const CLIENT_FORGOTTEN: Duration = Duration::from_secs(10 * 60);
/// The `Retry-After` of a refusal over a limit, in seconds.
const RETRY_AFTER: &str = "2";
/// How late a password is answered while too many wrong ones arrive ([`Viewers::answers_late`]).
const LATE_ANSWER: Duration = Duration::from_secs(2);
/// A blocked read wakes this often to see whether the server stops.
const READ_SLICE: Duration = Duration::from_millis(100);
/// How long one write may block (research R6).
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How often a stream's blocked write is tried again: only a viewer already behind waits for it.
const WRITE_POLL: Duration = Duration::from_millis(10);
/// How often the acceptor looks for a connection when none is waiting.
const ACCEPT_POLL: Duration = Duration::from_millis(10);
/// A refused connection is kept this long after its answer (or until the client closes) so the
/// answer is read before the close; closing with the request unread would reset it.
const REFUSED_LINGER: Duration = Duration::from_secs(1);
/// The most refused connections lingering at once; past it the oldest closes.
const MAX_LINGERING: usize = 64;
/// How long [`Server::stop`] waits for the connection threads (FR-020).
const STOP_WAIT: Duration = Duration::from_secs(1);
/// At stop, connections get this long to end by themselves (an event stream writes `ended`)
/// before their sockets are shut.
const STOP_GRACE: Duration = Duration::from_millis(300);
/// A stream viewer's queue holds this much media (research R6); past it the viewer skips to the
/// next key chunk.
const QUEUE_SECONDS: u64 = 2;
/// A stream viewer's send buffer holds about this much of the live, in seconds (T088)...
const SEND_BUFFER_SECONDS: f64 = 0.5;
/// ...within these bounds, in bytes.
const SEND_BUFFER_MIN: usize = 64 * 1024;
const SEND_BUFFER_MAX: usize = 4 * 1024 * 1024;
/// The most chunks in a viewer's queue whatever their durations (an audio-only chunk lasts 0).
const QUEUE_CHUNKS: usize = 64;
/// How often the viewers' times are checked (an HLS viewer gone, a restart's hold over), well
/// within FR-025's 2 s.
const VIEWER_TICK: Duration = Duration::from_millis(250);

/// Every answer carries these (contracts/http.md "General rules"). No `Server`, no CORS.
const SECURITY_HEADERS: &[(&str, &str)] = &[
    (
        "Content-Security-Policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
         form-action 'none'",
    ),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
    ("Cache-Control", "no-store"),
];

/// The ground around the video on the page (FR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Background {
    #[default]
    Theme,
    Black,
}

/// When the video has a shadow on the page (FR-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shadow {
    #[default]
    Always,
    Ambient,
    Off,
}

/// What the app used when the live (re)started, for the page (FR-026, `/api/status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub background: Background,
    pub watermark: bool,
    pub shadow: Shadow,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            background: Background::Theme,
            watermark: true,
            shadow: Shadow::Always,
        }
    }
}

/// What a live's server starts with.
#[derive(Debug, Clone, Default)]
pub struct Config {
    /// Empty: no password (FR-018).
    pub password: String,
    /// 0: unlimited (FR-017).
    pub viewer_limit: u32,
    pub look: Look,
    /// `/api/time` exists (research R18).
    pub debug_time: bool,
}

/// What the server tells the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerEvent {
    /// The number of viewers changed (FR-025).
    Viewers(u32),
    /// The first key chunk of a run is served (Go live: the live begins; Apply: done).
    Serving,
}

/// Why the live's port could not be listened on: `platform::net::listen`'s error, read (research
/// R6, probe P3). Either is the Port closed state (FR-013, FR-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindError {
    /// Another program holds the port.
    InUse,
    /// Anything else, such as a port in a range the system keeps (Hyper-V).
    Refused(String),
}

impl From<io::Error> for BindError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::AddrInUse => BindError::InUse,
            _ => BindError::Refused(error.to_string()),
        }
    }
}

impl fmt::Display for BindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BindError::InUse => f.write_str("the port is in use"),
            BindError::Refused(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for BindError {}

/// The live pipeline's `Output::Stream` callback ([`Server::input`]).
pub type Input = Arc<dyn Fn(&[u8]) + Send + Sync>;

/// Totals since [`Server::start`] (contracts/stats.md); the app's `[live]` line shows the
/// differences over 5 s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ServerStats {
    /// Chunks out of the chunker, every run.
    pub chunks: u64,
    /// Bytes written to every connection, heads and bodies.
    pub bytes_out: u64,
    /// The viewer count now.
    pub viewers: u32,
    /// Times a slow stream viewer skipped to the next key chunk (research R6).
    pub skips: u64,
}

/// The live's server: an acceptor thread and a thread per connection (research R6).
pub struct Server {
    shared: Arc<Shared>,
    acceptor: Option<JoinHandle<()>>,
}

impl Server {
    /// Serves on `listener` until [`Server::stop`]. `on_event` is called from the server's
    /// threads. Pages see `restarting` until the first run's first key chunk. On an error nothing
    /// runs and the port is free again (reliability FR-011).
    pub fn start(
        listener: TcpListener,
        config: Config,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
    ) -> io::Result<Server> {
        Self::start_with(listener, config, on_event, |accept| {
            thread::Builder::new().name("live-accept".into()).spawn(accept)
        })
    }

    /// [`start`](Self::start) with the acceptor's thread started by `spawn`, which a test makes fail.
    fn start_with(
        listener: TcpListener,
        config: Config,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<JoinHandle<()>>,
    ) -> io::Result<Server> {
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            debug_time: config.debug_time,
            look: Mutex::new(config.look),
            on_event: Box::new(on_event),
            stopping: AtomicBool::new(false),
            connections: Mutex::new(Connections::default()),
            closed: Condvar::new(),
            viewers: Mutex::new(Viewers::new(&config.password, config.viewer_limit)),
            events: Events::new(State::Restarting),
            runs: Mutex::new(Runs::default()),
            reported: Mutex::new(0),
            chunks: AtomicU64::new(0),
            bytes_out: AtomicU64::new(0),
            skips: AtomicU64::new(0),
        });
        let acceptor = {
            let shared = Arc::clone(&shared);
            // The listener goes with the closure when no thread takes it.
            spawn(Box::new(move || accept(&listener, &shared)))?
        };
        Ok(Server {
            shared,
            acceptor: Some(acceptor),
        })
    }

    /// The live pipeline's `Output::Stream` callback: feeds the chunker of the current run. Take
    /// one per pipeline, after [`Server::restart`]: a callback taken before the last restart
    /// drops its bytes, so an old pipeline's last bytes never mix with the new run's. It holds
    /// no reference that keeps the server alive.
    pub fn input(&self) -> Input {
        let generation = lock(&self.shared.runs).generation;
        let shared: Weak<Shared> = Arc::downgrade(&self.shared);
        Arc::new(move |bytes: &[u8]| {
            if let Some(shared) = shared.upgrade() {
                shared.feed(generation, bytes);
            }
        })
    }

    /// Apply (research R16): `restarting` to pages and the media connections closed; the next
    /// input's init segment starts the new run, and its first key chunk sends `live` and
    /// [`ServerEvent::Serving`]. A changed password revokes every key (`password` to pages).
    /// Each viewer keeps its place 10 s to reconnect (R11).
    pub fn restart(&self, password: String, look: Look) {
        let shared = &self.shared;
        let changed = {
            let mut viewers = lock(&shared.viewers);
            viewers.restart(Instant::now());
            viewers.set_password(&password)
        };
        *lock(&shared.look) = look;
        {
            let mut runs = lock(&shared.runs);
            shared.events.set(State::Restarting);
            if changed {
                shared.events.set(State::Password);
            }
            runs.generation += 1;
            runs.chunker = Chunker::new();
            runs.run = None;
            for feed in runs.feeds.drain(..) {
                feed.close();
            }
        }
        shared.report_viewers();
    }

    /// 0: unlimited. Viewers over a lowered limit stay; new ones wait for a place (FR-017).
    pub fn set_viewer_limit(&self, limit: u32) {
        lock(&self.shared.viewers).set_limit(limit);
    }

    /// A minimized window source (FR-007): `minimized`, then `live` when restored.
    pub fn set_minimized(&self, minimized: bool) {
        let mut runs = lock(&self.shared.runs);
        if runs.minimized == minimized {
            return;
        }
        runs.minimized = minimized;
        if runs.served().is_some() {
            self.shared.events.set(runs.live_state());
        }
    }

    pub fn stats(&self) -> ServerStats {
        let shared = &self.shared;
        ServerStats {
            chunks: shared.chunks.load(Ordering::Relaxed),
            bytes_out: shared.bytes_out.load(Ordering::Relaxed),
            viewers: lock(&shared.viewers).count() as u32,
            skips: shared.skips.load(Ordering::Relaxed),
        }
    }

    /// Stop (FR-020): `ended` to every event stream, then the listening socket and every
    /// connection close; returns once the connection threads ended, or after 1 s.
    pub fn stop(self) {
        drop(self);
    }

    fn shut_down(&mut self) {
        let started = Instant::now();
        let shared = &self.shared;
        shared.events.set(State::Ended);
        shared.stopping.store(true, Ordering::SeqCst);
        for feed in lock(&shared.runs).feeds.drain(..) {
            feed.close();
        }
        if let Some(acceptor) = self.acceptor.take()
            && acceptor.join().is_err()
        {
            log::error!("[live] the acceptor thread panicked");
        }
        // Event streams write `ended`; quiet connections see the stop at their next read slice.
        let mut connections = shared.wait_for_connections(shared.lock_connections(), started + STOP_GRACE);
        for connection in connections.open.values() {
            // A thread blocked on a write sees its socket closed.
            let _ = connection.stream.shutdown(Shutdown::Both);
        }
        connections = shared.wait_for_connections(connections, started + STOP_WAIT);
        if !connections.open.is_empty() {
            log::warn!(
                "[live] {} connection threads still running at stop",
                connections.open.len()
            );
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// A lock whose holder panicked is still used: every value behind one stays consistent between
/// statements.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the server's threads share. A thread holds one lock at a time, except `runs` then a
/// feed's queue or the events, and `reported` then `viewers`.
struct Shared {
    debug_time: bool,
    look: Mutex<Look>,
    on_event: Box<dyn Fn(ServerEvent) + Send + Sync>,
    stopping: AtomicBool,
    connections: Mutex<Connections>,
    /// Signalled when a connection closes.
    closed: Condvar,
    viewers: Mutex<Viewers>,
    events: Events,
    runs: Mutex<Runs>,
    /// The viewer count last sent to the app.
    reported: Mutex<u32>,
    chunks: AtomicU64,
    bytes_out: AtomicU64,
    skips: AtomicU64,
}

impl Shared {
    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn lock_connections(&self) -> MutexGuard<'_, Connections> {
        lock(&self.connections)
    }

    /// Waits until every connection thread ended or `deadline` passed.
    fn wait_for_connections<'a>(
        &self,
        mut connections: MutexGuard<'a, Connections>,
        deadline: Instant,
    ) -> MutexGuard<'a, Connections> {
        while !connections.open.is_empty() {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            connections = self
                .closed
                .wait_timeout(connections, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        connections
    }

    /// Sends the viewer count when it changed since the last one sent (FR-025).
    fn report_viewers(&self) {
        if self.stopping() {
            return;
        }
        let mut reported = lock(&self.reported);
        let count = lock(&self.viewers).count() as u32;
        if count != *reported {
            *reported = count;
            (self.on_event)(ServerEvent::Viewers(count));
        }
    }

    /// The pipeline's bytes, from a callback taken in run `generation`.
    fn feed(&self, generation: u64, bytes: &[u8]) {
        let mut serving = false;
        {
            let mut runs = lock(&self.runs);
            if runs.generation != generation || self.stopping() {
                return;
            }
            let pieces = runs.chunker.push(bytes);
            for piece in pieces {
                match piece {
                    Piece::Init {
                        bytes,
                        codecs,
                        timescale,
                    } => runs.start_run(bytes, codecs, timescale),
                    Piece::Chunk(chunk) => {
                        self.chunks.fetch_add(1, Ordering::Relaxed);
                        serving |= self.deliver(&mut runs, &chunk);
                    }
                }
            }
        }
        if serving {
            (self.on_event)(ServerEvent::Serving);
        }
    }

    /// A chunk to the key window, the HLS segments and every stream viewer's queue; true when
    /// it is the run's first key chunk (the run is served from now on).
    fn deliver(&self, runs: &mut Runs, chunk: &Chunk) -> bool {
        let live_state = runs.live_state();
        let Runs { run, hls, feeds, .. } = runs;
        let Some(run) = run.as_mut() else {
            return false;
        };
        run.window.push(chunk);
        if let Some(hls) = hls.as_mut() {
            hls.push(chunk);
        }
        let first = !run.serving && chunk.key;
        if first {
            run.serving = true;
            self.events.set(live_state);
        }
        feeds.retain(|feed| match feed.offer(chunk) {
            Offer::Queued => true,
            Offer::Skipped => {
                self.skips.fetch_add(1, Ordering::Relaxed);
                true
            }
            Offer::Closed => false,
        });
        first
    }

    /// Closes connection `id` from another thread: its own sees the socket shut and ends.
    fn close_connection(&self, id: u64) {
        if let Some(connection) = self.lock_connections().open.get(&id) {
            let _ = connection.stream.shutdown(Shutdown::Both);
        }
    }

    /// Counts bytes written to a client.
    fn wrote(&self, bytes: usize) {
        self.bytes_out.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

// --- Runs and stream viewers --------------------------------------------------------------------

/// The pipeline's output: one run per pipeline (Go live, then each Apply).
#[derive(Default)]
struct Runs {
    /// Bumped by each restart: callbacks taken before it are ignored.
    generation: u64,
    chunker: Chunker,
    /// The current run, from its init segment on; none between a restart and the next init.
    run: Option<Run>,
    /// The fallback's segments; kept across runs so the numbers go on (research R5).
    hls: Option<Hls>,
    /// The stream viewers' queues.
    feeds: Vec<Arc<Feed>>,
    minimized: bool,
}

impl Runs {
    /// An init segment starts a run. A second one without a restart (the pipeline started over
    /// by itself) is a new run too: the stream viewers reconnect.
    fn start_run(&mut self, init: Bytes, codecs: String, timescale: u32) {
        if self.run.is_some() {
            log::warn!("[live] a new init segment without a restart; a new run starts");
            for feed in self.feeds.drain(..) {
                feed.close();
            }
        }
        match &mut self.hls {
            Some(hls) => hls.reset(init.clone(), timescale),
            None => self.hls = Some(Hls::new(init.clone(), timescale)),
        }
        self.run = Some(Run {
            init,
            codecs,
            timescale,
            window: KeyWindow::new(timescale),
            serving: false,
        });
    }

    /// What pages see while a run is served.
    fn live_state(&self) -> State {
        if self.minimized { State::Minimized } else { State::Live }
    }

    /// The served run, if any (the media routes answer `503` otherwise).
    fn served(&self) -> Option<&Run> {
        self.run.as_ref().filter(|r| r.serving)
    }
}

/// One run: the init segment and what a new viewer starts with.
struct Run {
    init: Bytes,
    /// `X-Codecs`.
    codecs: String,
    timescale: u32,
    window: KeyWindow,
    /// Its first key chunk came: media routes serve it.
    serving: bool,
}

/// What offering a chunk to a viewer's queue did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offer {
    Queued,
    /// The queue was full: what it held is dropped and the viewer waits for the next key chunk
    /// (this one, when it is key).
    Skipped,
    /// The viewer is gone: forget the queue.
    Closed,
}

/// The chunks waiting for one stream viewer. Pure: [`Feed`] wraps it for the threads.
#[derive(Debug)]
struct Queue {
    chunks: VecDeque<Chunk>,
    /// The queued chunks' total duration, in the run's timescale.
    span: u64,
    /// The most `span` may reach (2 s).
    limit: u64,
    /// Chunks are dropped until the next key chunk.
    skipping: bool,
    closed: bool,
}

impl Queue {
    fn new(timescale: u32, skipping: bool) -> Queue {
        Queue {
            chunks: VecDeque::new(),
            span: 0,
            limit: u64::from(timescale.max(1)) * QUEUE_SECONDS,
            skipping,
            closed: false,
        }
    }

    fn offer(&mut self, chunk: &Chunk) -> Offer {
        if self.closed {
            return Offer::Closed;
        }
        let mut offer = Offer::Queued;
        if !self.skipping && (self.span + chunk.duration > self.limit || self.chunks.len() >= QUEUE_CHUNKS) {
            self.chunks.clear();
            self.span = 0;
            self.skipping = true;
            offer = Offer::Skipped;
        }
        if self.skipping {
            if !chunk.key {
                return offer;
            }
            self.skipping = false;
        }
        self.span += chunk.duration;
        self.chunks.push_back(chunk.clone());
        offer
    }

    fn take(&mut self) -> Option<Chunk> {
        let chunk = self.chunks.pop_front()?;
        self.span = self.span.saturating_sub(chunk.duration);
        Some(chunk)
    }
}

/// A stream viewer's send buffer: [`SEND_BUFFER_SECONDS`] of the live's rate measured on
/// `chunks` (bytes over their duration in `timescale`), within the bounds.
fn send_buffer_size(chunks: &[Chunk], timescale: u32) -> usize {
    let bytes: u64 = chunks.iter().map(|c| c.bytes.len() as u64).sum();
    let duration: u64 = chunks.iter().map(|c| c.duration).sum();
    if duration == 0 {
        return SEND_BUFFER_MIN;
    }
    let rate = bytes as f64 * f64::from(timescale.max(1)) / duration as f64;
    ((rate * SEND_BUFFER_SECONDS) as usize).clamp(SEND_BUFFER_MIN, SEND_BUFFER_MAX)
}

/// A stream viewer's queue, shared by the pipeline's thread (which offers) and the viewer's
/// connection thread (which writes).
struct Feed {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Feed {
    fn new(queue: Queue) -> Feed {
        Feed {
            queue: Mutex::new(queue),
            ready: Condvar::new(),
        }
    }

    fn offer(&self, chunk: &Chunk) -> Offer {
        let offer = lock(&self.queue).offer(chunk);
        if offer != Offer::Closed {
            self.ready.notify_one();
        }
        offer
    }

    fn close(&self) {
        lock(&self.queue).closed = true;
        self.ready.notify_one();
    }

    /// The next chunk to write; none once the feed closed, the server stops, or `open` (asked
    /// after each `READ_SLICE` without a chunk, the queue unlocked) says the viewer left.
    fn next(&self, shared: &Shared, mut open: impl FnMut() -> bool) -> Option<Chunk> {
        let mut queue = lock(&self.queue);
        loop {
            if queue.closed || shared.stopping() {
                return None;
            }
            if let Some(chunk) = queue.take() {
                return Some(chunk);
            }
            let (guard, waited) = self
                .ready
                .wait_timeout(queue, READ_SLICE)
                .unwrap_or_else(|e| e.into_inner());
            queue = guard;
            if waited.timed_out() && queue.chunks.is_empty() {
                drop(queue);
                if !open() {
                    return None;
                }
                queue = lock(&self.queue);
            }
        }
    }
}

/// Whether a viewer that sends nothing after its request still holds its connection open: a
/// read that ends (or fails) means it left. Bytes it sends are dropped. Waits at most 1 ms.
fn peer_open(mut stream: &TcpStream) -> bool {
    let mut scratch = [0u8; 512];
    if stream.set_read_timeout(Some(Duration::from_millis(1))).is_err() {
        return false;
    }
    match stream.read(&mut scratch) {
        Ok(0) => false,
        Ok(_) => true,
        Err(e) => matches!(
            e.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
        ),
    }
}

/// Closes a stream viewer's feed and frees its place when its connection ends, however it ends.
struct Watching<'a> {
    shared: &'a Shared,
    key: Key,
    /// Its connection.
    id: u64,
    feed: Option<Arc<Feed>>,
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        if let Some(feed) = &self.feed {
            feed.close();
        }
        lock(&self.shared.viewers).stream_closed(&self.key, self.id, Instant::now());
        self.shared.report_viewers();
    }
}

/// Tells the viewers when a page's event stream ends, however it ends: one whose media stopped in the
/// background leaves then (FR-024c).
struct Following<'a> {
    shared: &'a Shared,
    key: Key,
}

impl Drop for Following<'_> {
    fn drop(&mut self) {
        lock(&self.shared.viewers).events_closed(&self.key, Instant::now());
        self.shared.report_viewers();
    }
}

/// The open connections and the per-client limits.
#[derive(Default)]
struct Connections {
    /// Each connection whose thread runs.
    open: HashMap<u64, OpenConnection>,
    next_id: u64,
    limits: Limits,
}

struct OpenConnection {
    /// A handle on it, to close it from another thread.
    stream: TcpStream,
    client: Client,
    phase: Phase,
}

/// Where a connection stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No request in progress since then: none came yet, or only a part of one.
    Waiting(Instant),
    /// A request is being answered.
    Busy,
    /// Closed for a new connection: its place is already free, its thread is about to end.
    Closed,
}

impl Connections {
    /// A new connection from `client`; counted when admitted. With every place taken, the
    /// connection waiting the longest gives its own.
    fn connect(&mut self, client: Client, now: Instant) -> Result<(), Refusal> {
        match self.limits.connect(client, now) {
            Err(Refusal::Full) if self.close_longest_waiting() => self.limits.connect(client, now),
            result => result,
        }
    }

    /// Closes the connection waiting the longest; false when none waits.
    fn close_longest_waiting(&mut self) -> bool {
        let longest = self
            .open
            .values_mut()
            .filter_map(|c| match c.phase {
                Phase::Waiting(since) => Some((since, c)),
                Phase::Busy | Phase::Closed => None,
            })
            .min_by_key(|(since, _)| *since);
        let Some((_, connection)) = longest else {
            return false;
        };
        connection.phase = Phase::Closed;
        let _ = connection.stream.shutdown(Shutdown::Both);
        self.limits.disconnect(connection.client);
        true
    }

    /// Connection `id` starts on a request, or (`Waiting`) is done with one; false when it was
    /// closed meanwhile.
    fn set_phase(&mut self, id: u64, phase: Phase) -> bool {
        match self.open.get_mut(&id) {
            Some(connection) if connection.phase != Phase::Closed => {
                connection.phase = phase;
                true
            }
            _ => false,
        }
    }

    /// Connection `id`'s thread ended: its place is free, unless it already gave it.
    fn remove(&mut self, id: u64) {
        if let Some(connection) = self.open.remove(&id)
            && connection.phase != Phase::Closed
        {
            self.limits.disconnect(connection.client);
        }
    }
}

// --- Limits -------------------------------------------------------------------------------------

/// A token bucket: `REQUESTS_PER_SECOND` tokens a second, holding at most `REQUEST_BURST`.
#[derive(Debug, Clone, Copy)]
struct TokenBucket {
    tokens: f64,
    last: Instant,
}

impl TokenBucket {
    fn full(now: Instant) -> Self {
        Self {
            tokens: REQUEST_BURST,
            last: now,
        }
    }

    /// Takes a token; false when none is left.
    fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.tokens = (self.tokens + elapsed * REQUESTS_PER_SECOND).min(REQUEST_BURST);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// One client's record.
#[derive(Debug)]
struct ClientRecord {
    open: u32,
    bucket: TokenBucket,
    last_seen: Instant,
}

/// Why a connection is refused at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// `503`: every place is taken.
    Full,
    /// `429`: the client holds its share.
    Client,
}

/// The connection limits (contracts/http.md "General rules", contracts/server-limits.md). Pure: the
/// clock comes in.
#[derive(Debug, Default)]
struct Limits {
    total: usize,
    clients: HashMap<Client, ClientRecord>,
}

impl Limits {
    /// A new connection from `client`; counted when admitted.
    fn connect(&mut self, client: Client, now: Instant) -> Result<(), Refusal> {
        self.forget(now);
        // First: a client past its share never costs another one its connection.
        if self.clients.get(&client).is_some_and(|c| c.open >= MAX_PER_CLIENT) {
            return Err(Refusal::Client);
        }
        if self.total >= MAX_CONNECTIONS {
            return Err(Refusal::Full);
        }
        if !clients::make_room(&mut self.clients, client, |c| (c.open == 0).then_some(c.last_seen)) {
            return Err(Refusal::Full);
        }
        let record = self.clients.entry(client).or_insert_with(|| ClientRecord {
            open: 0,
            bucket: TokenBucket::full(now),
            last_seen: now,
        });
        record.last_seen = now;
        record.open += 1;
        self.total += 1;
        Ok(())
    }

    /// A connection from `client` closed.
    fn disconnect(&mut self, client: Client) {
        if let Some(record) = self.clients.get_mut(&client)
            && record.open > 0
        {
            record.open -= 1;
            self.total -= 1;
        }
    }

    /// A request from `client`; false past the client's rate (`429`).
    fn request(&mut self, client: Client, now: Instant) -> bool {
        match self.clients.get_mut(&client) {
            Some(record) => {
                record.last_seen = now;
                record.bucket.take(now)
            }
            None => false,
        }
    }

    /// How long a request may take to arrive.
    fn head_timeout(&self) -> Duration {
        if self.total > CROWDED {
            HEAD_TIMEOUT_CROWDED
        } else {
            HEAD_TIMEOUT
        }
    }

    /// Whether only requests with a valid key are served.
    fn keys_only(&self) -> bool {
        self.total > OPEN_TO_ALL
    }

    /// Drops the records of clients with nothing open and no activity for 10 minutes.
    fn forget(&mut self, now: Instant) {
        self.clients
            .retain(|_, c| c.open > 0 || now.saturating_duration_since(c.last_seen) < CLIENT_FORGOTTEN);
    }
}

// --- Routes -------------------------------------------------------------------------------------

/// What a request asks for, once its method and path matched the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// An embedded file; `head`: answer without the body.
    Static {
        asset: Asset,
        head: bool,
    },
    Status,
    Key,
    Events,
    Live,
    Playlist,
    HlsInit,
    Segment(u64),
    Time,
}

/// Why a request matched no route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Miss {
    /// `404`.
    NotFound,
    /// `405` with this `Allow`.
    Method(&'static str),
}

/// The route of `method` on `path` (the target without its query), compared exactly
/// (contracts/http.md): no decoding, nothing maps to a file.
fn route(method: &str, path: &str, debug_time: bool) -> Result<Route, Miss> {
    if let Some(asset) = assets::lookup(path) {
        return match method {
            "GET" => Ok(Route::Static { asset, head: false }),
            "HEAD" => Ok(Route::Static { asset, head: true }),
            _ => Err(Miss::Method("GET, HEAD")),
        };
    }
    let found = match path {
        "/api/status" => Route::Status,
        "/api/key" => {
            return match method {
                "POST" => Ok(Route::Key),
                _ => Err(Miss::Method("POST")),
            };
        }
        "/api/events" => Route::Events,
        "/live.mp4" => Route::Live,
        "/hls/live.m3u8" => Route::Playlist,
        "/hls/init.mp4" => Route::HlsInit,
        "/api/time" if debug_time => Route::Time,
        _ => match segment_number(path) {
            Some(number) => Route::Segment(number),
            None => return Err(Miss::NotFound),
        },
    };
    match method {
        "GET" => Ok(found),
        _ => Err(Miss::Method("GET")),
    }
}

/// `n` of `/hls/<n>.m4s`, written as the playlist writes it: decimal digits, no sign, no leading
/// zero.
fn segment_number(path: &str) -> Option<u64> {
    let digits = path.strip_prefix("/hls/")?.strip_suffix(".m4s")?;
    let canonical =
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && (digits == "0" || !digits.starts_with('0'));
    if canonical { digits.parse().ok() } else { None }
}

/// The path and the viewer key (`k`) of a request target; the rest of the query is ignored.
fn split_target(target: &str) -> (&str, Option<&str>) {
    match target.split_once('?') {
        None => (target, None),
        Some((path, query)) => (path, query.split('&').find_map(|pair| pair.strip_prefix("k="))),
    }
}

/// The fallback's files (research R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HlsFile {
    Playlist,
    Init,
    Segment(u64),
}

/// The JSON routes' type.
const JSON: &str = "application/json";

/// `/api/status`'s body (contracts/http.md). `password` and `ended` are never the current
/// state; they read as `restarting` should one come.
fn status_json(state: State, password: bool, look: Look) -> String {
    let state = match state {
        State::Live => "live",
        State::Minimized => "minimized",
        State::Restarting | State::Password | State::Ended => "restarting",
    };
    let background = match look.background {
        Background::Theme => "theme",
        Background::Black => "black",
    };
    let shadow = match look.shadow {
        Shadow::Always => "always",
        Shadow::Ambient => "ambient",
        Shadow::Off => "off",
    };
    format!(
        "{{\"state\":\"{state}\",\"password\":{password},\"look\":{{\"background\":\"{background}\",\
         \"watermark\":{},\"shadow\":\"{shadow}\"}}}}",
        look.watermark
    )
}

/// A `Range` value read: see [`byte_range`].
type ByteRange = Option<Result<(usize, usize), ()>>;

/// The first and last byte of a `Range` value over `length` bytes: `None` to answer the whole
/// file (no `bytes=` unit, several ranges, or unreadable: RFC 9110 lets a server ignore it),
/// `Err` when the range starts past the end (`416`).
fn byte_range(value: &str, length: usize) -> ByteRange {
    let spec = value.trim().strip_prefix("bytes=")?.trim();
    if spec.contains(',') {
        return None;
    }
    let (first, last) = spec.split_once('-')?;
    let number = |text: &str| -> Option<usize> {
        let text = text.trim();
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(text.parse().unwrap_or(usize::MAX))
    };
    if first.trim().is_empty() {
        // The last `n` bytes.
        let n = number(last)?;
        if n == 0 || length == 0 {
            return Some(Err(()));
        }
        return Some(Ok((length - n.min(length), length - 1)));
    }
    let first = number(first)?;
    let last = if last.trim().is_empty() {
        usize::MAX
    } else {
        number(last)?
    };
    if last < first {
        return None;
    }
    if first >= length {
        return Some(Err(()));
    }
    Some(Ok((first, last.min(length - 1))))
}

// --- Requests and answers -----------------------------------------------------------------------

/// An answer's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    PartialContent,
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    MethodNotAllowed,
    RequestTimeout,
    ContentTooLarge,
    TooManyRequests,
    RangeNotSatisfiable,
    HeadTooLarge,
    Unavailable,
}

impl Status {
    fn line(self) -> &'static str {
        match self {
            Status::Ok => "200 OK",
            Status::PartialContent => "206 Partial Content",
            Status::BadRequest => "400 Bad Request",
            Status::Unauthorized => "401 Unauthorized",
            Status::Forbidden => "403 Forbidden",
            Status::NotFound => "404 Not Found",
            Status::MethodNotAllowed => "405 Method Not Allowed",
            Status::RequestTimeout => "408 Request Timeout",
            Status::ContentTooLarge => "413 Content Too Large",
            Status::TooManyRequests => "429 Too Many Requests",
            Status::RangeNotSatisfiable => "416 Range Not Satisfiable",
            Status::HeadTooLarge => "431 Request Header Fields Too Large",
            Status::Unavailable => "503 Service Unavailable",
        }
    }
}

/// An answer's head: the status, the given fields, the security headers, the length when known,
/// and `Connection: close` when the connection ends after it.
fn head(status: Status, fields: &[(&str, &str)], length: Option<usize>, close: bool) -> String {
    let mut text = format!("HTTP/1.1 {}\r\n", status.line());
    for (name, value) in fields.iter().chain(SECURITY_HEADERS) {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(length) = length {
        text.push_str(&format!("Content-Length: {length}\r\n"));
    }
    if close {
        text.push_str("Connection: close\r\n");
    }
    text.push_str("\r\n");
    text
}

/// An empty error answer that closes the connection.
fn refusal_head(status: Status, fields: &[(&str, &str)]) -> String {
    head(status, fields, Some(0), true)
}

/// A request head, read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    method: String,
    target: String,
    /// The client asked to close after this request (or speaks HTTP/1.0).
    close: bool,
    /// The head's length in bytes.
    length: usize,
    /// The body's length.
    body: usize,
    /// The `Range` header, when one came (only the media files read it).
    range: Option<String>,
}

/// The head at the start of `bytes`: `Ok(None)` while incomplete, `Err` with the answer to give
/// when it is refused.
fn parse_head(bytes: &[u8]) -> Result<Option<Head>, Status> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut headers);
    let length = match request.parse(bytes) {
        Ok(httparse::Status::Complete(length)) => length,
        Ok(httparse::Status::Partial) if bytes.len() > MAX_HEAD => {
            return Err(Status::HeadTooLarge);
        }
        Ok(httparse::Status::Partial) => return Ok(None),
        Err(httparse::Error::TooManyHeaders) => return Err(Status::HeadTooLarge),
        Err(_) => return Err(Status::BadRequest),
    };
    if length > MAX_HEAD {
        return Err(Status::HeadTooLarge);
    }
    let (Some(method), Some(target), Some(version)) = (request.method, request.path, request.version) else {
        return Err(Status::BadRequest);
    };
    let mut close = version == 0;
    let mut body: Option<usize> = None;
    let mut range = None;
    for header in request.headers.iter() {
        if header.name.eq_ignore_ascii_case("connection") {
            let value = std::str::from_utf8(header.value).map_err(|_| Status::BadRequest)?;
            if value.split(',').any(|token| token.trim().eq_ignore_ascii_case("close")) {
                close = true;
            }
        } else if header.name.eq_ignore_ascii_case("content-length") {
            let value = content_length(header.value).ok_or(Status::BadRequest)?;
            if body.is_some_and(|seen| seen != value) {
                return Err(Status::BadRequest);
            }
            body = Some(value);
        } else if header.name.eq_ignore_ascii_case("range") {
            range = Some(
                std::str::from_utf8(header.value)
                    .map_err(|_| Status::BadRequest)?
                    .to_owned(),
            );
        } else if header.name.eq_ignore_ascii_case("transfer-encoding") {
            // Bodies are a password at most, always sent with a length.
            return Err(Status::BadRequest);
        }
    }
    let body = body.unwrap_or(0);
    if body > MAX_BODY {
        return Err(Status::ContentTooLarge);
    }
    Ok(Some(Head {
        method: method.to_owned(),
        target: target.to_owned(),
        close,
        length,
        body,
        range,
    }))
}

/// A `Content-Length` value: decimal digits only. A huge one is kept huge (refused as too large).
fn content_length(value: &[u8]) -> Option<usize> {
    if value.is_empty() || !value.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(std::str::from_utf8(value).ok()?.parse::<usize>().unwrap_or(usize::MAX))
}

// --- Threads ------------------------------------------------------------------------------------

/// The acceptor: admits connections within the limits until the server stops.
fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut lingering: Vec<(TcpStream, Instant)> = Vec::new();
    let mut ticked = Instant::now();
    while !shared.stopping() {
        let now = Instant::now();
        if now.saturating_duration_since(ticked) >= VIEWER_TICK {
            ticked = now;
            lock(&shared.viewers).tick(now);
            shared.report_viewers();
        }
        match listener.accept() {
            Ok((stream, peer)) => {
                if let Some(refused) = admit(stream, peer, shared) {
                    if lingering.len() >= MAX_LINGERING {
                        lingering.remove(0);
                    }
                    lingering.push((refused, Instant::now()));
                }
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(e) => log::warn!("[live] accept failed: {e}"),
        }
        linger(&mut lingering);
        thread::sleep(ACCEPT_POLL);
    }
}

/// Starts a connection's thread, or answers a refusal and returns the stream to linger.
fn admit(stream: TcpStream, peer: SocketAddr, shared: &Arc<Shared>) -> Option<TcpStream> {
    let client = Client::of(peer.ip());
    let now = Instant::now();
    let mut connections = shared.lock_connections();
    if let Err(refusal) = connections.connect(client, now) {
        drop(connections);
        let status = match refusal {
            Refusal::Full => Status::Unavailable,
            Refusal::Client => Status::TooManyRequests,
        };
        return refuse(stream, status);
    }
    let id = connections.next_id;
    connections.next_id += 1;
    let handle = stream.try_clone();
    let Ok(handle) = handle else {
        connections.limits.disconnect(client);
        return None;
    };
    connections.open.insert(
        id,
        OpenConnection {
            stream: handle,
            client,
            phase: Phase::Waiting(now),
        },
    );
    drop(connections);

    let thread_shared = Arc::clone(shared);
    let spawned = thread::Builder::new().name("live-conn".into()).spawn(move || {
        let _open = Open {
            shared: &thread_shared,
            id,
        };
        if stream.set_nonblocking(false).is_ok() && stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_ok() {
            let _ = stream.set_nodelay(true);
            Connection {
                stream,
                id,
                client,
                shared: &thread_shared,
                buffer: Vec::new(),
            }
            .serve();
        }
    });
    if let Err(e) = spawned {
        log::warn!("[live] no thread for a connection: {e}");
        shared.lock_connections().remove(id);
    }
    None
}

/// Answers a connection refused over a limit, without waiting on it.
fn refuse(stream: TcpStream, status: Status) -> Option<TcpStream> {
    stream.set_nonblocking(true).ok()?;
    drain(&stream);
    let answer = refusal_head(status, &[("Retry-After", RETRY_AFTER)]);
    let _ = (&stream).write_all(answer.as_bytes());
    let _ = stream.shutdown(Shutdown::Write);
    Some(stream)
}

/// Reads what a nonblocking stream holds; true when the client closed.
fn drain(mut stream: &TcpStream) -> bool {
    let mut scratch = [0u8; 4096];
    loop {
        match stream.read(&mut scratch) {
            Ok(0) => return true,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return false,
            Err(_) => return true,
        }
    }
}

/// Keeps refused connections open until the client closes or their time is up.
fn linger(lingering: &mut Vec<(TcpStream, Instant)>) {
    let now = Instant::now();
    lingering.retain(|(stream, since)| now.saturating_duration_since(*since) < REFUSED_LINGER && !drain(stream));
}

/// Releases a connection's place when its thread ends.
struct Open<'a> {
    shared: &'a Shared,
    id: u64,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.shared.lock_connections().remove(self.id);
        self.shared.closed.notify_all();
    }
}

/// What reading the next request gave.
enum Next {
    Request {
        head: Head,
        body: Vec<u8>,
    },
    /// Answer this, then close.
    Refuse(Status),
    /// Close without an answer: the client closed, went quiet between requests, or the server
    /// stops.
    Close,
}

/// What filling the buffer gave.
enum Fill {
    More,
    /// The client closed, the socket failed, or the server stops.
    Closed,
    TimedOut,
}

/// One connection's thread.
struct Connection<'a> {
    stream: TcpStream,
    /// Its place in [`Connections::open`].
    id: u64,
    client: Client,
    shared: &'a Shared,
    /// Bytes read and not yet used (a pipelined request's start).
    buffer: Vec<u8>,
}

impl Connection<'_> {
    fn serve(mut self) {
        let mut first = true;
        loop {
            let (head, body) = match self.next_request(first) {
                Next::Request { head, body } => (head, body),
                Next::Refuse(status) => {
                    self.send(&refusal_head(status, &[]), &[]);
                    return;
                }
                Next::Close => return,
            };
            first = false;
            if !self.answer(&head, &body) {
                return;
            }
            let waiting = Phase::Waiting(Instant::now());
            if !self.shared.lock_connections().set_phase(self.id, waiting) {
                return;
            }
        }
    }

    /// Answers one request; false when the connection closes after it.
    fn answer(&mut self, head: &Head, body: &[u8]) -> bool {
        let (allowed, keys_only) = {
            let mut connections = self.shared.lock_connections();
            if !connections.set_phase(self.id, Phase::Busy) {
                return false;
            }
            let limits = &mut connections.limits;
            (limits.request(self.client, Instant::now()), limits.keys_only())
        };
        if !allowed {
            return self.refuse(Status::TooManyRequests, &[("Retry-After", RETRY_AFTER)]);
        }
        let (path, key) = split_target(&head.target);
        let key = key.map(Key::from_request);
        if keys_only && !key.as_ref().is_some_and(|k| lock(&self.shared.viewers).is_valid(k)) {
            return self.refuse(Status::Unavailable, &[("Retry-After", RETRY_AFTER)]);
        }
        match route(&head.method, path, self.shared.debug_time) {
            Err(Miss::NotFound) => self.refuse(Status::NotFound, &[]),
            Err(Miss::Method(allow)) => self.refuse(Status::MethodNotAllowed, &[("Allow", allow)]),
            Ok(Route::Static { asset, head: no_body }) => {
                let body = if no_body { &[][..] } else { asset.bytes };
                self.reply(head, asset.content_type, asset.bytes.len(), body)
            }
            Ok(Route::Status) => {
                let text = self.status_json();
                self.reply(head, JSON, text.len(), text.as_bytes())
            }
            Ok(Route::Key) => self.mint(head, key, body),
            Ok(Route::Time) => {
                let ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis());
                let text = format!("{{\"t\":{ms}}}");
                self.reply(head, JSON, text.len(), text.as_bytes())
            }
            Ok(Route::Events) => self.events(key),
            Ok(Route::Live) => self.stream(key),
            Ok(Route::Playlist) => self.hls(head, key, HlsFile::Playlist),
            Ok(Route::HlsInit) => self.hls(head, key, HlsFile::Init),
            Ok(Route::Segment(number)) => self.hls(head, key, HlsFile::Segment(number)),
        }
    }

    /// `/api/status`: the state, whether a key needs a password and the look; nothing else
    /// (FR-021).
    fn status_json(&self) -> String {
        let state = self.shared.events.current();
        let password = lock(&self.shared.viewers).has_password();
        let look = *lock(&self.shared.look);
        status_json(state, password, look)
    }

    /// `POST /api/key`; `known`: the key the browser already has.
    fn mint(&mut self, head: &Head, known: Option<Key>, body: &[u8]) -> bool {
        let Ok(given) = std::str::from_utf8(body) else {
            return self.refuse(Status::BadRequest, &[]);
        };
        let (minted, late) = {
            let now = Instant::now();
            let mut viewers = lock(&self.shared.viewers);
            let minted = viewers.mint_or_keep(given, known, self.client, now);
            (minted, viewers.answers_late(now))
        };
        if late && !self.hold(LATE_ANSWER) {
            return false;
        }
        match minted {
            Mint::Key(key) => {
                let text = format!("{{\"key\":\"{}\"}}", key.as_str());
                self.reply(head, JSON, text.len(), text.as_bytes())
            }
            Mint::Wrong => self.refuse(Status::Unauthorized, &[]),
            Mint::Busy => self.refuse(Status::Unavailable, &[("Retry-After", RETRY_AFTER)]),
            Mint::Wait(wait) => {
                let seconds = wait.as_secs() + u64::from(wait.subsec_nanos() > 0);
                let seconds = seconds.max(1).to_string();
                self.refuse(Status::TooManyRequests, &[("Retry-After", &seconds)])
            }
        }
    }

    /// Waits `time` before an answer, with no lock held. False when the client left or the server
    /// stops: nothing to answer. What the client sends meanwhile stays unread for the next request.
    fn hold(&self, time: Duration) -> bool {
        let until = Instant::now() + time;
        loop {
            if self.shared.stopping() {
                return false;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            let slice = left.min(READ_SLICE).max(Duration::from_millis(1));
            if self.stream.set_read_timeout(Some(slice)).is_err() {
                return false;
            }
            match self.stream.peek(&mut [0u8]) {
                Ok(0) => return false,
                Ok(_) => thread::sleep(slice),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => return false,
            }
        }
    }

    /// `/api/events`: the state on connect and on each change until `ended` or `password`.
    fn events(&mut self, key: Option<Key>) -> bool {
        let Some(key) = key.filter(|k| lock(&self.shared.viewers).is_valid(k)) else {
            return self.refuse(Status::Forbidden, &[]);
        };
        lock(&self.shared.viewers).events_opened(&key);
        let _following = Following {
            shared: self.shared,
            key,
        };
        let mut subscription = self.shared.events.subscribe();
        let text = self::head(Status::Ok, &[("Content-Type", "text/event-stream")], None, true);
        if !self.send(&text, &[]) {
            return false;
        }
        while let Some(text) = subscription.next(events::KEEP_ALIVE, || peer_open(&self.stream)) {
            if !self.send("", text.as_bytes()) {
                break;
            }
        }
        false
    }

    /// `/live.mp4`: the init segment, the key window, then each new chunk until the run ends,
    /// the viewer falls too far behind for a write or the server stops (research R4, R6).
    fn stream(&mut self, key: Option<Key>) -> bool {
        let Some(key) = key.filter(|k| lock(&self.shared.viewers).is_valid(k)) else {
            return self.refuse(Status::Forbidden, &[]);
        };
        if lock(&self.shared.runs).served().is_none() {
            return self.refuse(Status::Unavailable, &[]);
        }
        let (admitted, extra) = {
            let mut viewers = lock(&self.shared.viewers);
            let admitted = viewers.admit(&key, Media::Stream(self.id), Instant::now());
            (admitted, viewers.extra_stream(&key))
        };
        match admitted {
            Admit::Ok => {}
            Admit::Full => return self.full(),
            Admit::Unknown => return self.refuse(Status::Forbidden, &[]),
        }
        let mut watching = Watching {
            shared: self.shared,
            key,
            id: self.id,
            feed: None,
        };
        if let Some(oldest) = extra {
            self.shared.close_connection(oldest);
        }
        let start = {
            let mut runs = lock(&self.shared.runs);
            match runs.served() {
                None => None,
                Some(run) => {
                    let window: Vec<Chunk> = run.window.chunks().cloned().collect();
                    let starts_with_key = run.window.starts_with_key();
                    // A window without a key chunk (an encoder fault) is not sent: the viewer
                    // starts at the next key chunk.
                    let feed = Arc::new(Feed::new(Queue::new(run.timescale, !starts_with_key)));
                    let start = (
                        run.init.clone(),
                        run.codecs.clone(),
                        if starts_with_key { window } else { Vec::new() },
                    );
                    runs.feeds.push(Arc::clone(&feed));
                    watching.feed = Some(feed);
                    Some(start)
                }
            }
        };
        let Some((init, codecs, window)) = start else {
            return self.refuse(Status::Unavailable, &[]);
        };
        // The kernel's share of a slow viewer's lag (research R6, T088): half a second of the
        // live's rate, so the 2 s queue fills, and the viewer skips, before the system's own
        // buffer holds more.
        let timescale = lock(&self.shared.runs).run.as_ref().map_or(1000, |run| run.timescale);
        let size = send_buffer_size(&window, timescale);
        if let Err(e) = socket2::SockRef::from(&self.stream).set_send_buffer_size(size) {
            log::debug!("[live] send buffer not set: {e}");
        }
        let text = self::head(
            Status::Ok,
            &[("Content-Type", "video/mp4"), ("X-Codecs", &codecs)],
            None,
            true,
        );
        if self.stream.set_nonblocking(true).is_err() || !self.send_stream(text.as_bytes()) || !self.send_stream(&init)
        {
            return false;
        }
        let feed = watching.feed.clone().expect("set with the start");
        let mut counted = false;
        let mut chunks = window.into_iter();
        loop {
            let chunk = match chunks.next() {
                Some(chunk) => chunk,
                None => match feed.next(self.shared, || peer_open(&self.stream)) {
                    Some(chunk) => chunk,
                    None => break,
                },
            };
            if !self.send_stream(&chunk.bytes) {
                break;
            }
            if !counted {
                counted = true;
                lock(&self.shared.viewers).media_written(&watching.key);
                self.shared.report_viewers();
            }
        }
        false
    }

    /// The HLS fallback's playlist, init segment and segments (research R5).
    fn hls(&mut self, head: &Head, key: Option<Key>, file: HlsFile) -> bool {
        let Some(key) = key.filter(|k| lock(&self.shared.viewers).is_valid(k)) else {
            return self.refuse(Status::Forbidden, &[]);
        };
        let found = {
            let runs = lock(&self.shared.runs);
            match (runs.served(), runs.hls.as_ref()) {
                (Some(_), Some(hls)) => Some(match file {
                    HlsFile::Playlist => Some(Bytes::from(hls.playlist(key.as_str()).into_bytes())),
                    HlsFile::Init => Some(hls.init()),
                    HlsFile::Segment(number) => hls.segment(number),
                }),
                _ => None,
            }
        };
        let Some(found) = found else {
            return self.refuse(Status::Unavailable, &[]);
        };
        let admitted = lock(&self.shared.viewers).admit(&key, Media::Hls, Instant::now());
        match admitted {
            Admit::Ok => {}
            Admit::Full => return self.full(),
            Admit::Unknown => return self.refuse(Status::Forbidden, &[]),
        }
        let Some(bytes) = found else {
            return self.refuse(Status::NotFound, &[]);
        };
        let kept = match file {
            HlsFile::Playlist => self.reply(head, "application/vnd.apple.mpegurl", bytes.len(), &bytes),
            HlsFile::Init => self.reply_range(head, "video/mp4", &bytes),
            HlsFile::Segment(_) => self.reply_range(head, "video/iso.segment", &bytes),
        };
        if matches!(file, HlsFile::Segment(_)) {
            lock(&self.shared.viewers).media_written(&key);
            self.shared.report_viewers();
        }
        kept
    }

    /// `403 {"full":true}`: the live is at its viewer limit (FR-017).
    fn full(&mut self) -> bool {
        let body = br#"{"full":true}"#;
        let text = self::head(Status::Forbidden, &[("Content-Type", JSON)], Some(body.len()), true);
        self.send(&text, body);
        false
    }

    /// A media file, whole or the one byte range asked (`206`; `416` past its end).
    fn reply_range(&mut self, head: &Head, content_type: &str, bytes: &[u8]) -> bool {
        let close = head.close;
        let accept = ("Accept-Ranges", "bytes");
        match head.range.as_deref().and_then(|r| byte_range(r, bytes.len())) {
            None => {
                let text = self::head(
                    Status::Ok,
                    &[("Content-Type", content_type), accept],
                    Some(bytes.len()),
                    close,
                );
                self.send(&text, bytes) && !close
            }
            Some(Ok((first, last))) => {
                let range = format!("bytes {first}-{last}/{}", bytes.len());
                let text = self::head(
                    Status::PartialContent,
                    &[("Content-Type", content_type), accept, ("Content-Range", &range)],
                    Some(last + 1 - first),
                    close,
                );
                self.send(&text, &bytes[first..=last]) && !close
            }
            Some(Err(())) => {
                let range = format!("bytes */{}", bytes.len());
                self.refuse(Status::RangeNotSatisfiable, &[("Content-Range", &range)])
            }
        }
    }

    /// A `200` with a body of `length` bytes (`body` empty for `HEAD`); the connection stays
    /// unless the client asked to close.
    fn reply(&mut self, head: &Head, content_type: &str, length: usize, body: &[u8]) -> bool {
        let close = head.close;
        let text = self::head(Status::Ok, &[("Content-Type", content_type)], Some(length), close);
        self.send(&text, body) && !close
    }

    /// An empty error answer; the connection closes after it.
    fn refuse(&mut self, status: Status, fields: &[(&str, &str)]) -> bool {
        self.send(&refusal_head(status, fields), &[]);
        false
    }

    /// Writes an answer or a part of one; false when the write failed.
    fn send(&mut self, head: &str, body: &[u8]) -> bool {
        let written = self
            .stream
            .write_all(head.as_bytes())
            .and_then(|()| self.stream.write_all(body))
            .and_then(|()| self.stream.flush());
        if written.is_ok() {
            self.shared.wrote(head.len() + body.len());
        }
        written.is_ok()
    }

    /// [`Self::send`] for a stream, on a nonblocking socket: false also when nothing could be written
    /// for `WRITE_TIMEOUT`. On Windows a socket shut by another thread does not wake a blocked write,
    /// so this one never blocks and sees it at its next try.
    fn send_stream(&mut self, mut bytes: &[u8]) -> bool {
        let mut progress = Instant::now();
        while !bytes.is_empty() {
            match self.stream.write(bytes) {
                Ok(0) => return false,
                Ok(n) => {
                    self.shared.wrote(n);
                    bytes = &bytes[n..];
                    progress = Instant::now();
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if progress.elapsed() >= WRITE_TIMEOUT {
                        return false;
                    }
                    thread::sleep(WRITE_POLL);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }

    /// Reads the next request head and its body within [`Limits::head_timeout`]. A connection that sends
    /// nothing after an answered request closes quietly; on its first request it gets `408`.
    fn next_request(&mut self, first: bool) -> Next {
        let since = Instant::now();
        let head = loop {
            if !self.buffer.is_empty() {
                match parse_head(&self.buffer) {
                    Ok(Some(head)) => break head,
                    Ok(None) => {}
                    Err(status) => return Next::Refuse(status),
                }
            }
            match self.fill(since) {
                Fill::More => {}
                Fill::Closed => return Next::Close,
                Fill::TimedOut if self.buffer.is_empty() && !first => return Next::Close,
                Fill::TimedOut => return Next::Refuse(Status::RequestTimeout),
            }
        };
        let end = head.length + head.body;
        while self.buffer.len() < end {
            match self.fill(since) {
                Fill::More => {}
                Fill::Closed => return Next::Close,
                Fill::TimedOut => return Next::Refuse(Status::RequestTimeout),
            }
        }
        let body = self.buffer[head.length..end].to_vec();
        self.buffer.drain(..end);
        Next::Request { head, body }
    }

    /// Reads what comes in the time of a request awaited since `since`, waking every `READ_SLICE` to
    /// see whether the server stops or got crowded.
    fn fill(&mut self, since: Instant) -> Fill {
        let mut scratch = [0u8; 4096];
        loop {
            if self.shared.stopping() {
                return Fill::Closed;
            }
            let timeout = self.shared.lock_connections().limits.head_timeout();
            let left = timeout.saturating_sub(since.elapsed());
            if left.is_zero() {
                return Fill::TimedOut;
            }
            let slice = left.min(READ_SLICE).max(Duration::from_millis(1));
            if self.stream.set_read_timeout(Some(slice)).is_err() {
                return Fill::Closed;
            }
            match self.stream.read(&mut scratch) {
                Ok(0) => return Fill::Closed,
                Ok(n) => {
                    self.buffer.extend_from_slice(&scratch[..n]);
                    return Fill::More;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(_) => return Fill::Closed,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use crate::clients::MAX_CLIENTS;

    fn ip(last: u8) -> Client {
        Client::of(IpAddr::V4(Ipv4Addr::new(192, 0, 2, last)))
    }

    // --- The route table

    #[test]
    fn every_static_path_answers_get_and_head() {
        for path in assets::paths() {
            let asset = assets::lookup(path).unwrap();
            assert_eq!(
                route("GET", path, false),
                Ok(Route::Static { asset, head: false }),
                "{path}"
            );
            assert_eq!(
                route("HEAD", path, false),
                Ok(Route::Static { asset, head: true }),
                "{path}"
            );
            for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH", "TRACE", "get"] {
                assert_eq!(
                    route(method, path, false),
                    Err(Miss::Method("GET, HEAD")),
                    "{method} {path}"
                );
            }
        }
    }

    #[test]
    fn the_api_and_media_routes_take_one_method() {
        let cases = [
            ("/api/status", Route::Status),
            ("/api/events", Route::Events),
            ("/live.mp4", Route::Live),
            ("/hls/live.m3u8", Route::Playlist),
            ("/hls/init.mp4", Route::HlsInit),
            ("/hls/0.m4s", Route::Segment(0)),
            ("/hls/1234.m4s", Route::Segment(1234)),
        ];
        for (path, expected) in cases {
            assert_eq!(route("GET", path, false), Ok(expected), "{path}");
            for method in ["HEAD", "POST", "PUT", "OPTIONS"] {
                assert_eq!(route(method, path, false), Err(Miss::Method("GET")), "{method} {path}");
            }
        }
        assert_eq!(route("POST", "/api/key", false), Ok(Route::Key));
        for method in ["GET", "HEAD", "PUT"] {
            assert_eq!(route(method, "/api/key", false), Err(Miss::Method("POST")), "{method}");
        }
    }

    #[test]
    fn the_time_route_exists_only_for_debugging() {
        assert_eq!(route("GET", "/api/time", false), Err(Miss::NotFound));
        assert_eq!(route("POST", "/api/time", false), Err(Miss::NotFound));
        assert_eq!(route("GET", "/api/time", true), Ok(Route::Time));
        assert_eq!(route("POST", "/api/time", true), Err(Miss::Method("GET")));
    }

    #[test]
    fn other_paths_are_not_found() {
        for path in [
            "",
            "*",
            "/api",
            "/api/",
            "/api/status/",
            "/API/status",
            "/api//status",
            "/api/%73tatus",
            "/live.mp4/",
            "/live.MP4",
            "/hls/",
            "/hls/live.m3u8/",
            "/hls/.m4s",
            "/hls/01.m4s",
            "/hls/-1.m4s",
            "/hls/+1.m4s",
            "/hls/1.m4s/",
            "/hls/1.M4S",
            "/hls/1a.m4s",
            "/hls/ 1.m4s",
            "/hls/99999999999999999999.m4s",
            "/hls/../live.mp4",
            "/../capturax.toml",
            "/%2e%2e/",
            "//etc/passwd",
            "http://example.com/",
        ] {
            assert_eq!(route("GET", path, false), Err(Miss::NotFound), "{path:?}");
            assert_eq!(route("POST", path, false), Err(Miss::NotFound), "{path:?}");
        }
    }

    #[test]
    fn the_target_gives_the_path_and_only_the_key() {
        assert_eq!(split_target("/live.mp4"), ("/live.mp4", None));
        assert_eq!(split_target("/live.mp4?"), ("/live.mp4", None));
        assert_eq!(split_target("/live.mp4?k=abc"), ("/live.mp4", Some("abc")));
        assert_eq!(split_target("/live.mp4?x=1&k=abc&k=def"), ("/live.mp4", Some("abc")));
        assert_eq!(split_target("/live.mp4?kk=abc&xk=1"), ("/live.mp4", None));
        assert_eq!(split_target("/live.mp4?k="), ("/live.mp4", Some("")));
        assert_eq!(split_target("/?k=a?b"), ("/", Some("a?b")));
        // The query is no part of the path, so a static route matches with one.
        assert_eq!(split_target("/style.css?v=2").0, "/style.css");
    }

    // --- The token bucket and the limits

    #[test]
    fn the_bucket_allows_a_burst_of_400_then_30_a_second() {
        let start = Instant::now();
        let mut bucket = TokenBucket::full(start);
        for i in 0..400 {
            assert!(bucket.take(start), "request {i}");
        }
        assert!(!bucket.take(start));
        // One token comes back every 1/30 s.
        let later = start + Duration::from_millis(34);
        assert!(bucket.take(later));
        assert!(!bucket.take(later));
        // It refills to the burst, no further.
        let much_later = later + Duration::from_secs(60);
        for i in 0..400 {
            assert!(bucket.take(much_later), "request {i}");
        }
        assert!(!bucket.take(much_later));
    }

    #[test]
    fn a_steady_30_a_second_passes_and_more_is_held_to_30() {
        let start = Instant::now();
        let mut bucket = TokenBucket::full(start);
        let mut refused = 0;
        for i in 0..300 {
            let at = start + Duration::from_secs_f64(f64::from(i) / 30.0);
            if !bucket.take(at) {
                refused += 1;
            }
        }
        assert_eq!(refused, 0);

        // 20 s at 60 a second: the burst, then 30 a second.
        let mut bucket = TokenBucket::full(start);
        let passed = (0..1200)
            .filter(|&i| {
                let at = start + Duration::from_secs_f64(f64::from(i) / 60.0);
                bucket.take(at)
            })
            .count();
        assert!((999..=1001).contains(&passed), "{passed}");
    }

    #[test]
    fn ten_pages_from_one_address_open_at_once() {
        let now = Instant::now();
        let mut limits = Limits::default();
        // Every file, and the page's calls: the status twice, the key, the events, the stream.
        let requests = assets::paths().count() + 5;
        for page in 0..10 {
            for _ in 0..6 {
                assert_eq!(limits.connect(ip(1), now), Ok(()), "page {page}");
            }
            for _ in 0..requests {
                assert!(limits.request(ip(1), now), "page {page}");
            }
        }
    }

    #[test]
    fn sixty_four_connections_per_address() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for _ in 0..64 {
            assert_eq!(limits.connect(ip(1), now), Ok(()));
        }
        assert_eq!(limits.connect(ip(1), now), Err(Refusal::Client));
        assert_eq!(limits.connect(ip(2), now), Ok(()));
        limits.disconnect(ip(1));
        assert_eq!(limits.connect(ip(1), now), Ok(()));
        assert_eq!(limits.total, 65);
    }

    #[test]
    fn a_hundred_and_twenty_eight_connections_in_total() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for i in 0..128u8 {
            assert_eq!(limits.connect(ip(i / 8), now), Ok(()), "{i}");
        }
        assert_eq!(limits.connect(ip(200), now), Err(Refusal::Full));
        assert_eq!(limits.connect(ip(0), now), Err(Refusal::Full));
        limits.disconnect(ip(3));
        assert_eq!(limits.connect(ip(200), now), Ok(()));
        assert_eq!(limits.total, 128);
    }

    #[test]
    fn a_client_past_its_share_is_refused_as_such_even_when_full() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for i in 0..128u8 {
            limits.connect(ip(i / 64), now).unwrap();
        }
        assert_eq!(limits.connect(ip(0), now), Err(Refusal::Client));
        assert_eq!(limits.connect(ip(2), now), Err(Refusal::Full));
    }

    #[test]
    fn the_limits_tighten_past_96_and_112_connections() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for open in 1..=128u8 {
            limits.connect(ip(open / 8), now).unwrap();
            let timeout = Duration::from_secs(if open > 96 { 1 } else { 5 });
            assert_eq!(limits.head_timeout(), timeout, "{open}");
            assert_eq!(limits.keys_only(), open > 112, "{open}");
        }
    }

    #[test]
    fn the_connection_waiting_the_longest_gives_its_place() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let start = Instant::now();
        let mut connections = Connections::default();
        let mut peers = Vec::new();
        for i in 0..128u64 {
            let client = ip((i / 8) as u8);
            connections.connect(client, start).unwrap();
            peers.push(TcpStream::connect(address).unwrap());
            // 0 is answering, 2 waits the longest, 1 came first but was served since.
            let phase = match i {
                0 => Phase::Busy,
                1 => Phase::Waiting(start + Duration::from_secs(9)),
                _ => Phase::Waiting(start + Duration::from_millis(i)),
            };
            let stream = listener.accept().unwrap().0;
            connections.open.insert(i, OpenConnection { stream, client, phase });
        }
        assert_eq!(connections.connect(ip(200), start), Ok(()));
        assert_eq!(connections.limits.total, 128);
        assert_eq!(connections.open[&2].phase, Phase::Closed);
        assert_eq!(
            connections.open.values().filter(|c| c.phase == Phase::Closed).count(),
            1
        );
        peers[2].set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert_eq!(peers[2].read(&mut [0u8]).unwrap(), 0, "its client sees the close");

        // A request that came at the same moment is not answered, and the place is freed once.
        assert!(!connections.set_phase(2, Phase::Busy));
        connections.remove(2);
        assert_eq!(connections.limits.total, 128);
        connections.remove(3);
        assert_eq!(connections.limits.total, 127);

        // None waits: refused.
        assert_eq!(connections.connect(ip(201), start), Ok(()));
        for connection in connections.open.values_mut() {
            connection.phase = Phase::Busy;
        }
        assert_eq!(connections.connect(ip(202), start), Err(Refusal::Full));
        assert_eq!(connections.limits.total, 128);
    }

    #[test]
    fn a_disconnect_without_a_connection_changes_nothing() {
        let now = Instant::now();
        let mut limits = Limits::default();
        limits.disconnect(ip(1));
        assert_eq!(limits.connect(ip(1), now), Ok(()));
        limits.disconnect(ip(1));
        limits.disconnect(ip(1));
        assert_eq!(limits.total, 0);
    }

    #[test]
    fn requests_spend_the_address_bucket() {
        let now = Instant::now();
        let mut limits = Limits::default();
        limits.connect(ip(1), now).unwrap();
        limits.connect(ip(2), now).unwrap();
        for _ in 0..400 {
            assert!(limits.request(ip(1), now));
        }
        assert!(!limits.request(ip(1), now));
        assert!(limits.request(ip(2), now));
        // An address with no record (never admitted) is not served.
        assert!(!limits.request(ip(3), now));
    }

    #[test]
    fn an_address_is_forgotten_10_minutes_after_its_last_request() {
        let start = Instant::now();
        let mut limits = Limits::default();
        limits.connect(ip(1), start).unwrap();
        for _ in 0..30 {
            limits.request(ip(1), start);
        }
        let last = start + Duration::from_secs(60);
        limits.request(ip(1), last);
        limits.disconnect(ip(1));

        limits.forget(last + CLIENT_FORGOTTEN - Duration::from_secs(1));
        assert!(limits.clients.contains_key(&ip(1)));
        limits.forget(last + CLIENT_FORGOTTEN);
        assert!(!limits.clients.contains_key(&ip(1)));
    }

    #[test]
    fn an_address_with_a_connection_open_is_kept() {
        let start = Instant::now();
        let mut limits = Limits::default();
        limits.connect(ip(1), start).unwrap();
        limits.forget(start + CLIENT_FORGOTTEN * 3);
        assert!(limits.clients.contains_key(&ip(1)));
    }

    #[test]
    fn ten_thousand_addresses_of_one_network_are_one_client() {
        let now = Instant::now();
        let mut limits = Limits::default();
        let network = 0x2001_0db8_0001_0002_u128 << 64;
        for i in 0..10_000 {
            let client = Client::of(IpAddr::V6(Ipv6Addr::from_bits(network | i)));
            let expected = if i < 64 { Ok(()) } else { Err(Refusal::Client) };
            assert_eq!(limits.connect(client, now), expected, "{i}");
        }
        assert_eq!(limits.clients.len(), 1);
        assert_eq!(limits.connect(ip(1), now), Ok(()));
    }

    #[test]
    fn a_full_client_table_drops_the_idle_client_unused_the_longest() {
        let start = Instant::now();
        let mut limits = Limits::default();
        let nth = |i: usize| Client::of(IpAddr::V6(Ipv6Addr::from_bits((i as u128) << 64)));
        for i in 0..MAX_CLIENTS {
            limits.connect(nth(i), start + Duration::from_millis(i as u64)).unwrap();
            // The first one stays connected.
            if i > 0 {
                limits.disconnect(nth(i));
            }
        }
        let now = start + Duration::from_secs(60);
        assert!(limits.request(nth(1), now));

        assert_eq!(limits.connect(nth(MAX_CLIENTS), now), Ok(()));
        assert_eq!(limits.clients.len(), MAX_CLIENTS);
        assert!(limits.clients.contains_key(&nth(0)), "connected");
        assert!(limits.clients.contains_key(&nth(1)), "used since");
        assert!(!limits.clients.contains_key(&nth(2)));
    }

    // --- The header set

    #[test]
    fn every_answer_has_the_five_headers_and_nothing_else_of_its_own() {
        let heads = [
            head(Status::Ok, &[("Content-Type", "text/css")], Some(10), false),
            head(Status::Ok, &[("Content-Type", "video/mp4")], None, true),
            refusal_head(Status::NotFound, &[]),
            refusal_head(Status::MethodNotAllowed, &[("Allow", "GET")]),
            refusal_head(Status::TooManyRequests, &[("Retry-After", "2")]),
            refusal_head(Status::Unavailable, &[("Retry-After", "2")]),
        ];
        for text in &heads {
            assert!(text.starts_with("HTTP/1.1 "), "{text}");
            assert!(text.ends_with("\r\n\r\n"), "{text}");
            let lines: Vec<&str> = text.trim_end().split("\r\n").skip(1).collect();
            for (name, value) in SECURITY_HEADERS {
                assert_eq!(
                    lines.iter().filter(|l| **l == format!("{name}: {value}")).count(),
                    1,
                    "{name} in {text}"
                );
            }
            for line in &lines {
                let name = line.split(':').next().unwrap().to_ascii_lowercase();
                assert!(name != "server" && !name.starts_with("access-control-"), "{line}");
            }
        }
    }

    #[test]
    fn the_csp_is_the_contracts() {
        let csp = SECURITY_HEADERS[0];
        assert_eq!(csp.0, "Content-Security-Policy");
        assert_eq!(
            csp.1,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
             font-src 'self'; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; \
             base-uri 'none'; form-action 'none'"
        );
    }

    #[test]
    fn an_answer_head_has_its_fields_length_and_close() {
        let text = head(Status::Ok, &[("Content-Type", "text/css")], Some(10), false);
        assert!(text.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/css\r\n"));
        assert!(text.contains("\r\nContent-Length: 10\r\n"));
        assert!(!text.contains("Connection:"));

        let text = refusal_head(Status::TooManyRequests, &[("Retry-After", "2")]);
        assert!(text.starts_with("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 2\r\n"));
        assert!(text.contains("\r\nContent-Length: 0\r\n"));
        assert!(text.contains("\r\nConnection: close\r\n"));

        let text = head(Status::Ok, &[], None, true);
        assert!(!text.contains("Content-Length"));
    }

    // --- Request heads

    #[test]
    fn a_head_is_read_with_its_body_length_and_close() {
        let bytes = b"POST /api/key HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhello";
        let head = parse_head(bytes).unwrap().unwrap();
        assert_eq!(head.method, "POST");
        assert_eq!(head.target, "/api/key");
        assert!(!head.close);
        assert_eq!(head.length, bytes.len() - 5);
        assert_eq!(head.body, 5);

        let head = parse_head(b"GET / HTTP/1.1\r\nConnection: keep-alive, Close\r\n\r\n")
            .unwrap()
            .unwrap();
        assert!(head.close);
        let head = parse_head(b"GET / HTTP/1.0\r\n\r\n").unwrap().unwrap();
        assert!(head.close);
        assert_eq!(head.body, 0);
    }

    #[test]
    fn an_incomplete_head_waits_until_8_kib() {
        assert_eq!(parse_head(b"GET / HTTP/1.1\r\nHost: x\r\n"), Ok(None));
        assert_eq!(parse_head(b"GE"), Ok(None));
        let mut long = b"GET / HTTP/1.1\r\nX: ".to_vec();
        long.resize(MAX_HEAD + 1, b'a');
        assert_eq!(parse_head(&long), Err(Status::HeadTooLarge));
    }

    #[test]
    fn a_long_head_or_too_many_lines_is_refused() {
        let mut long = b"GET / HTTP/1.1\r\nX: ".to_vec();
        long.resize(MAX_HEAD, b'a');
        long.extend_from_slice(b"\r\n\r\n");
        assert_eq!(parse_head(&long), Err(Status::HeadTooLarge));

        let mut many = b"GET / HTTP/1.1\r\n".to_vec();
        for i in 0..=MAX_HEADERS {
            many.extend_from_slice(format!("X-{i}: 1\r\n").as_bytes());
        }
        many.extend_from_slice(b"\r\n");
        assert_eq!(parse_head(&many), Err(Status::HeadTooLarge));
    }

    #[test]
    fn a_body_over_256_bytes_is_refused() {
        let ok = b"POST /api/key HTTP/1.1\r\nContent-Length: 256\r\n\r\n";
        assert_eq!(parse_head(ok).unwrap().unwrap().body, 256);
        for length in ["257", "99999999999999999999999999"] {
            let text = format!("POST /api/key HTTP/1.1\r\nContent-Length: {length}\r\n\r\n");
            assert_eq!(parse_head(text.as_bytes()), Err(Status::ContentTooLarge), "{length}");
        }
    }

    #[test]
    fn malformed_heads_are_bad_requests() {
        for bytes in [
            &b"GET\r\n\r\n"[..],
            b"GET / HTTP/2.0\r\n\r\n",
            b"GET / FOO\r\n\r\n",
            b"G\x01T / HTTP/1.1\r\n\r\n",
            b"GET /\x7f HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1\r\nBad Header\r\n\r\n",
            b"POST /api/key HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
            b"POST /api/key HTTP/1.1\r\nContent-Length: 1, 1\r\n\r\n",
            b"POST /api/key HTTP/1.1\r\nContent-Length: \r\n\r\n",
            b"POST /api/key HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\n",
            b"POST /api/key HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ] {
            assert_eq!(
                parse_head(bytes),
                Err(Status::BadRequest),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    #[test]
    fn bind_errors_are_read() {
        assert_eq!(
            BindError::from(io::Error::from(io::ErrorKind::AddrInUse)),
            BindError::InUse
        );
        assert!(matches!(
            BindError::from(io::Error::from(io::ErrorKind::PermissionDenied)),
            BindError::Refused(_)
        ));
        assert!(matches!(
            BindError::from(io::Error::from(io::ErrorKind::AddrNotAvailable)),
            BindError::Refused(_)
        ));
    }

    // --- A running server on loopback

    fn start() -> (Server, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        (Server::start(listener, Config::default(), |_| {}).unwrap(), port)
    }

    #[test]
    fn a_server_without_its_thread_is_an_error_and_frees_the_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let started = Server::start_with(
            listener,
            Config::default(),
            |_| {},
            |_| Err(io::Error::from(io::ErrorKind::WouldBlock)),
        );
        assert_eq!(started.err().map(|e| e.kind()), Some(io::ErrorKind::WouldBlock));
        TcpListener::bind(address).expect("the port is free again");
    }

    /// Reads one answer: its head and the body of its `Content-Length`.
    fn read_answer(stream: &mut TcpStream) -> (String, Vec<u8>) {
        let mut bytes = Vec::new();
        let mut byte = [0u8];
        while !bytes.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "the answer ended early");
            bytes.push(byte[0]);
        }
        let head = String::from_utf8(bytes).unwrap();
        let length: usize = head
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length: "))
            .map_or(0, |v| v.parse().unwrap());
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).unwrap();
        (head, body)
    }

    #[test]
    fn a_static_route_is_served_and_the_connection_kept() {
        let (server, port) = start();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /style.css?v=1 HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        let (head, body) = read_answer(&mut stream);
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert!(head.contains("\r\nContent-Type: text/css\r\n"));
        assert_eq!(body, assets::lookup("/style.css").unwrap().bytes);

        stream
            .write_all(b"HEAD / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).unwrap();
        let rest = String::from_utf8(rest).unwrap();
        let index = assets::lookup("/").unwrap();
        assert!(rest.starts_with("HTTP/1.1 200 OK\r\n"), "{rest}");
        assert!(rest.contains(&format!("\r\nContent-Length: {}\r\n", index.bytes.len())));
        assert!(rest.ends_with("\r\n\r\n"), "a HEAD answer has no body");
        server.stop();
    }

    #[test]
    fn an_error_answers_and_closes() {
        let (server, port) = start();
        for (request, status) in [
            (&b"GET /nothing HTTP/1.1\r\n\r\n"[..], "404"),
            (b"DELETE / HTTP/1.1\r\n\r\n", "405"),
            (b"NOT HTTP\r\n\r\n", "400"),
        ] {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.write_all(request).unwrap();
            let mut answer = Vec::new();
            stream.read_to_end(&mut answer).unwrap();
            let answer = String::from_utf8(answer).unwrap();
            assert!(answer.starts_with(&format!("HTTP/1.1 {status} ")), "{answer}");
            assert!(answer.contains("\r\nConnection: close\r\n"));
            assert!(answer.ends_with("\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
        }
        server.stop();
    }

    #[test]
    fn a_connection_past_an_address_s_share_is_told_to_wait() {
        let (server, port) = start();
        let held: Vec<TcpStream> = (0..MAX_PER_CLIENT)
            .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
            .collect();
        while server.shared.lock_connections().open.len() < held.len() {
            thread::sleep(Duration::from_millis(5));
        }
        let mut extra = TcpStream::connect(("127.0.0.1", port)).unwrap();
        extra.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        let mut answer = Vec::new();
        extra.read_to_end(&mut answer).unwrap();
        let answer = String::from_utf8(answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 429 "), "{answer}");
        assert!(answer.contains("\r\nRetry-After: 2\r\n"));
        drop(held);
        server.stop();
    }

    #[test]
    fn stop_closes_quiet_connections_within_a_second() {
        let (server, port) = start();
        let mut quiet = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut kept = TcpStream::connect(("127.0.0.1", port)).unwrap();
        kept.write_all(b"GET /x.svg HTTP/1.1\r\n\r\n").unwrap();
        read_answer(&mut kept);
        // The acceptor took both.
        while server.shared.lock_connections().open.len() < 2 {
            thread::sleep(Duration::from_millis(5));
        }

        let started = Instant::now();
        server.stop();
        assert!(started.elapsed() < STOP_WAIT, "{:?}", started.elapsed());
        let mut rest = Vec::new();
        quiet.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        kept.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        assert_eq!(quiet.read_to_end(&mut rest).unwrap_or(0), 0);
        assert_eq!(kept.read_to_end(&mut rest).unwrap_or(0), 0);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    // --- Stream viewer queues

    /// A chunk of 100 ms at a 1000 timescale.
    fn chunk(n: u8, key: bool) -> Chunk {
        Chunk {
            bytes: Bytes::from(vec![n]),
            key,
            time: u64::from(n) * 100,
            duration: 100,
        }
    }

    fn taken(queue: &mut Queue) -> Vec<u8> {
        std::iter::from_fn(|| queue.take()).map(|c| c.bytes[0]).collect()
    }

    #[test]
    fn the_send_buffer_is_half_a_second_of_the_lives_rate() {
        // Ten chunks of 100 ms, 125 000 bytes each: 1.25 MB/s (10 Mb/s), half a second 625 000.
        let sized = |bytes: usize, duration: u64| Chunk {
            bytes: Bytes::from(vec![0u8; bytes]),
            key: false,
            time: 0,
            duration,
        };
        let window: Vec<Chunk> = (0..10).map(|_| sized(125_000, 9000)).collect();
        assert_eq!(send_buffer_size(&window, 90_000), 625_000);
        // A slow live keeps the minimum; a huge one the maximum; no chunk at all the minimum.
        assert_eq!(send_buffer_size(&[sized(1000, 9000)], 90_000), SEND_BUFFER_MIN);
        assert_eq!(send_buffer_size(&[sized(2_000_000, 9000)], 90_000), SEND_BUFFER_MAX);
        assert_eq!(send_buffer_size(&[], 90_000), SEND_BUFFER_MIN);
    }

    #[test]
    fn a_queue_holds_2_s_then_skips_to_the_next_key_chunk() {
        let mut queue = Queue::new(1000, false);
        for n in 0..20 {
            assert_eq!(queue.offer(&chunk(n, n % 10 == 0)), Offer::Queued, "{n}");
        }
        // Full: the 21st drops the queue and waits for a key chunk.
        assert_eq!(queue.offer(&chunk(20, false)), Offer::Skipped);
        assert!(queue.take().is_none());
        assert_eq!(queue.offer(&chunk(21, false)), Offer::Queued);
        assert_eq!(queue.offer(&chunk(30, true)), Offer::Queued);
        assert_eq!(queue.offer(&chunk(31, false)), Offer::Queued);
        assert_eq!(taken(&mut queue), [30, 31]);
    }

    #[test]
    fn a_full_queue_offered_a_key_chunk_restarts_at_it() {
        let mut queue = Queue::new(1000, false);
        for n in 0..20 {
            queue.offer(&chunk(n, false));
        }
        assert_eq!(queue.offer(&chunk(20, true)), Offer::Skipped);
        assert_eq!(taken(&mut queue), [20]);
    }

    #[test]
    fn a_queue_that_is_read_never_skips() {
        let mut queue = Queue::new(1000, false);
        for n in 0..200u8 {
            assert_eq!(queue.offer(&chunk(n, n % 10 == 0)), Offer::Queued);
            assert_eq!(taken(&mut queue), [n]);
        }
    }

    #[test]
    fn a_queue_bounds_chunks_without_duration() {
        let mut queue = Queue::new(1000, false);
        let audio = |n| Chunk {
            duration: 0,
            ..chunk(n, false)
        };
        for n in 0..QUEUE_CHUNKS as u8 {
            assert_eq!(queue.offer(&audio(n)), Offer::Queued);
        }
        assert_eq!(queue.offer(&audio(255)), Offer::Skipped);
    }

    #[test]
    fn a_queue_started_skipping_waits_for_a_key_chunk_and_a_closed_one_refuses() {
        let mut queue = Queue::new(1000, true);
        assert_eq!(queue.offer(&chunk(1, false)), Offer::Queued);
        assert!(queue.take().is_none());
        queue.offer(&chunk(2, true));
        assert_eq!(taken(&mut queue), [2]);
        queue.closed = true;
        assert_eq!(queue.offer(&chunk(3, true)), Offer::Closed);
    }

    // --- Ranges and the status

    #[test]
    fn byte_ranges() {
        let cases: [(&str, ByteRange); 16] = [
            ("bytes=0-9", Some(Ok((0, 9)))),
            ("bytes=0-0", Some(Ok((0, 0)))),
            ("bytes=5-", Some(Ok((5, 99)))),
            ("bytes=90-200", Some(Ok((90, 99)))),
            ("bytes=-10", Some(Ok((90, 99)))),
            ("bytes=-500", Some(Ok((0, 99)))),
            (" bytes= 1 - 2 ", Some(Ok((1, 2)))),
            ("bytes=100-", Some(Err(()))),
            ("bytes=-0", Some(Err(()))),
            ("bytes=99999999999999999999999-", Some(Err(()))),
            ("bytes=9-5", None),
            ("bytes=0-1,5-6", None),
            ("items=0-9", None),
            ("bytes=a-b", None),
            ("bytes=", None),
            ("bytes=+1-2", None),
        ];
        for (value, expected) in cases {
            assert_eq!(byte_range(value, 100), expected, "{value}");
        }
        assert_eq!(byte_range("bytes=0-", 0), Some(Err(())));
        assert_eq!(byte_range("bytes=-1", 0), Some(Err(())));
    }

    #[test]
    fn the_status_says_the_state_the_password_and_the_look_only() {
        assert_eq!(
            status_json(State::Live, true, Look::default()),
            r#"{"state":"live","password":true,"look":{"background":"theme","watermark":true,"shadow":"always"}}"#
        );
        let look = Look {
            background: Background::Black,
            watermark: false,
            shadow: Shadow::Ambient,
        };
        assert_eq!(
            status_json(State::Minimized, false, look),
            r#"{"state":"minimized","password":false,"look":{"background":"black","watermark":false,"shadow":"ambient"}}"#
        );
        let off = Look {
            shadow: Shadow::Off,
            ..look
        };
        assert!(status_json(State::Restarting, false, off).contains(r#""state":"restarting""#));
        assert!(status_json(State::Restarting, false, off).contains(r#""shadow":"off""#));
    }

    // --- A live on loopback, fed the recorded stream

    /// 10 s of the live pipeline's output (x264 at 30 fps, a key frame every second, AAC).
    const STREAM: &[u8] = include_bytes!("../tests/data/stream-x264.mp4");

    /// The stream's init segment and chunks.
    fn stream_pieces() -> (Bytes, Vec<Chunk>) {
        let mut pieces = Chunker::new().push(STREAM).into_iter();
        let Some(Piece::Init { bytes, .. }) = pieces.next() else {
            panic!("the stream starts with its init segment");
        };
        let chunks = pieces
            .map(|p| match p {
                Piece::Chunk(c) => c,
                Piece::Init { .. } => panic!("one init segment"),
            })
            .collect();
        (bytes, chunks)
    }

    struct Live {
        server: Server,
        port: u16,
        events: Arc<Mutex<Vec<ServerEvent>>>,
    }

    impl Live {
        fn start(config: Config) -> Live {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let events = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&events);
            let server = Server::start(listener, config, move |e| sink.lock().unwrap().push(e)).unwrap();
            Live { server, port, events }
        }

        fn events(&self) -> Vec<ServerEvent> {
            self.events.lock().unwrap().clone()
        }

        /// Waits up to 2 s for `event`.
        fn wait_for(&self, event: ServerEvent) {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !self.events().contains(&event) {
                assert!(Instant::now() < deadline, "no {event:?} in {:?}", self.events());
                thread::sleep(Duration::from_millis(10));
            }
        }

        fn connect(&self) -> TcpStream {
            let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            stream
        }

        /// One request on its own connection; the answer's head and body.
        fn ask(&self, request: impl AsRef<[u8]>) -> (String, Vec<u8>) {
            let mut stream = self.connect();
            stream.write_all(request.as_ref()).unwrap();
            read_answer(&mut stream)
        }

        fn get(&self, target: &str) -> (String, Vec<u8>) {
            self.ask(format!("GET {target} HTTP/1.1\r\nConnection: close\r\n\r\n"))
        }

        fn key(&self, password: &str) -> String {
            let (head, body) = self.ask(format!(
                "POST /api/key HTTP/1.1\r\nContent-Length: {}\r\n\r\n{password}",
                password.len()
            ));
            assert!(head.starts_with("HTTP/1.1 200 "), "{head}");
            let body = String::from_utf8(body).unwrap();
            body.strip_prefix(r#"{"key":""#)
                .and_then(|b| b.strip_suffix(r#""}"#))
                .unwrap()
                .to_owned()
        }
    }

    fn status(head: &str) -> &str {
        &head[9..12]
    }

    /// Reads a streamed answer's head (no length), then exactly `length` body bytes.
    fn read_stream(stream: &mut TcpStream, length: usize) -> (String, Vec<u8>) {
        let mut bytes = Vec::new();
        let mut byte = [0u8];
        while !bytes.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "the answer ended early");
            bytes.push(byte[0]);
        }
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).unwrap();
        (String::from_utf8(bytes).unwrap(), body)
    }

    #[test]
    fn media_waits_for_the_first_key_chunk_then_streams_from_the_init_segment() {
        let live = Live::start(Config::default());
        let key = live.key("");
        let (head, _) = live.get("/api/status");
        assert!(head.contains("\r\nContent-Type: application/json\r\n"));
        let (_, body) = live.get("/api/status");
        assert!(String::from_utf8(body).unwrap().contains(r#""state":"restarting""#));
        assert_eq!(status(&live.get(&format!("/live.mp4?k={key}")).0), "503");
        assert_eq!(status(&live.get(&format!("/hls/live.m3u8?k={key}")).0), "503");

        let (init, chunks) = stream_pieces();
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        assert_eq!(live.events().iter().filter(|e| **e == ServerEvent::Serving).count(), 1);
        let (_, body) = live.get("/api/status");
        assert!(String::from_utf8(body).unwrap().contains(r#""state":"live""#));
        assert_eq!(live.server.stats().chunks, chunks.len() as u64);

        // The init segment, then the chunks since the last key chunk.
        let last_key = chunks.iter().rposition(|c| c.key).unwrap();
        let window: Vec<u8> = chunks[last_key..].iter().flat_map(|c| c.bytes.to_vec()).collect();
        let mut stream = live.connect();
        stream
            .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        let (head, body) = read_stream(&mut stream, init.len() + window.len());
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert!(head.contains("\r\nContent-Type: video/mp4\r\n"));
        assert!(head.contains("\r\nX-Codecs: avc1."), "{head}");
        assert!(head.contains(",mp4a.40.2\r\n"), "{head}");
        assert!(head.contains("\r\nConnection: close\r\n"));
        assert!(!head.contains("Content-Length"));
        assert_eq!(&body[..init.len()], &init[..]);
        assert_eq!(&body[init.len()..], &window[..]);
        live.wait_for(ServerEvent::Viewers(1));

        // A new chunk goes to the open stream.
        let next = &chunks[last_key];
        live.server.input()(&next.bytes);
        let mut more = vec![0u8; next.bytes.len()];
        stream.read_exact(&mut more).unwrap();
        assert_eq!(&more[..], &next.bytes[..]);

        drop(stream);
        live.wait_for(ServerEvent::Viewers(0));
        live.server.stop();
    }

    #[test]
    fn media_and_events_need_a_valid_key() {
        let live = Live::start(Config::default());
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        for path in [
            "/live.mp4",
            "/hls/live.m3u8",
            "/hls/init.mp4",
            "/hls/0.m4s",
            "/api/events",
        ] {
            for query in ["", "?k=", "?k=AAAAAAAAAAAAAAAAAAAAAA", "?x=1"] {
                let (head, body) = live.get(&format!("{path}{query}"));
                assert_eq!(status(&head), "403", "{path}{query}");
                assert!(body.is_empty());
            }
        }
        live.server.stop();
    }

    #[test]
    fn a_wrong_password_is_refused_then_throttled() {
        let live = Live::start(Config {
            password: "sesame".into(),
            ..Config::default()
        });
        let (_, body) = live.get("/api/status");
        assert!(String::from_utf8(body).unwrap().contains(r#""password":true"#));
        let post = |p: &str| {
            live.ask(format!(
                "POST /api/key HTTP/1.1\r\nContent-Length: {}\r\n\r\n{p}",
                p.len()
            ))
        };
        for _ in 0..4 {
            assert_eq!(status(&post("nope").0), "401");
        }
        let (head, _) = post("sesame");
        assert_eq!(status(&head), "429");
        assert!(head.contains("\r\nRetry-After: 1\r\n"), "{head}");
        let (head, _) = live.ask(b"POST /api/key HTTP/1.1\r\nContent-Length: 2\r\n\r\n\xff\xfe");
        assert_eq!(status(&head), "400");
        thread::sleep(Duration::from_millis(1050));
        assert_eq!(live.key("sesame").len(), 22);
        live.server.stop();
    }

    /// A live with a password, serving, and 21 wrong ones just now from 21 other clients.
    fn live_under_guessing() -> Live {
        let live = Live::start(Config {
            password: "sesame".into(),
            ..Config::default()
        });
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let mut viewers = lock(&live.server.shared.viewers);
        for i in 0..21 {
            assert_eq!(viewers.mint("x", ip(i), Instant::now()), Mint::Wrong);
        }
        drop(viewers);
        live
    }

    fn password_request(password: &str) -> String {
        format!(
            "POST /api/key HTTP/1.1\r\nContent-Length: {}\r\n\r\n{password}",
            password.len()
        )
    }

    #[test]
    fn late_answers_hold_back_nothing_else() {
        let live = live_under_guessing();
        let Mint::Key(key) = lock(&live.server.shared.viewers).mint("sesame", ip(100), Instant::now()) else {
            panic!("the right password gives a key");
        };
        let key = key.as_str();
        let (init, chunks) = stream_pieces();
        let last_key = chunks.iter().rposition(|c| c.key).unwrap();
        let window: usize = chunks[last_key..].iter().map(|c| c.bytes.len()).sum();
        let mut watching = live.connect();
        watching
            .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_stream(&mut watching, init.len() + window);
        let mut events = live.connect();
        events
            .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_until_state(&mut events, "live");

        // The right password and a wrong one, both waiting.
        let asked = Instant::now();
        let mut waiting = ["sesame", "nope"].map(|password| {
            let mut stream = live.connect();
            stream.write_all(password_request(password).as_bytes()).unwrap();
            stream
        });
        // Time for the server to read both.
        thread::sleep(Duration::from_millis(200));

        let next = &chunks[last_key];
        live.server.input()(&next.bytes);
        let mut more = vec![0u8; next.bytes.len()];
        watching.read_exact(&mut more).unwrap();
        assert_eq!(&more[..], &next.bytes[..]);
        live.server.set_minimized(true);
        read_until_state(&mut events, "minimized");
        assert_eq!(status(&live.get("/api/status").0), "200");
        assert_eq!(status(&live.get("/").0), "200");
        assert_eq!(status(&live.get(&format!("/hls/live.m3u8?k={key}")).0), "200");
        for stream in &waiting {
            stream.set_nonblocking(true).unwrap();
            let error = stream.peek(&mut [0u8]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock, "still waiting");
            stream.set_nonblocking(false).unwrap();
        }
        assert!(asked.elapsed() < LATE_ANSWER, "all of it during the wait");

        let answers = waiting
            .each_mut()
            .map(|stream| status(&read_answer(stream).0).to_owned());
        assert_eq!(answers, ["200", "401"]);
        assert!(asked.elapsed() >= LATE_ANSWER);
        live.server.stop();
    }

    #[test]
    fn a_late_answer_ends_with_its_client_or_the_server() {
        let live = live_under_guessing();
        let open = |live: &Live| live.server.shared.lock_connections().open.len();
        let wait_until_open = |count: usize| {
            let deadline = Instant::now() + Duration::from_secs(1);
            while open(&live) != count {
                assert!(Instant::now() < deadline, "{} open, not {count}", open(&live));
                thread::sleep(Duration::from_millis(10));
            }
        };
        let mut left = live.connect();
        left.write_all(password_request("nope").as_bytes()).unwrap();
        wait_until_open(1);
        thread::sleep(Duration::from_millis(200));
        drop(left);
        wait_until_open(0);

        let mut waiting = live.connect();
        waiting.write_all(password_request("nope").as_bytes()).unwrap();
        wait_until_open(1);
        thread::sleep(Duration::from_millis(200));
        let stopping = Instant::now();
        live.server.stop();
        assert!(stopping.elapsed() < STOP_WAIT);
        assert_eq!(waiting.read(&mut [0u8]).unwrap_or(0), 0, "closed without an answer");
    }

    #[test]
    fn the_hls_files_are_served_with_ranges() {
        let live = Live::start(Config::default());
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let (head, body) = live.get(&format!("/hls/live.m3u8?k={key}"));
        assert!(
            head.contains("\r\nContent-Type: application/vnd.apple.mpegurl\r\n"),
            "{head}"
        );
        let playlist = String::from_utf8(body).unwrap();
        assert!(playlist.contains(&format!("#EXT-X-MAP:URI=\"init.mp4?k={key}\"")));
        let last = playlist
            .lines()
            .filter_map(|l| l.strip_suffix(&format!(".m4s?k={key}")))
            .next_back()
            .unwrap()
            .to_owned();

        let (init, _) = stream_pieces();
        let (head, body) = live.get(&format!("/hls/init.mp4?k={key}"));
        assert!(head.contains("\r\nContent-Type: video/mp4\r\n"));
        assert!(head.contains("\r\nAccept-Ranges: bytes\r\n"));
        assert_eq!(body, &init[..]);

        let (head, whole) = live.get(&format!("/hls/{last}.m4s?k={key}"));
        assert_eq!(status(&head), "200");
        assert!(head.contains("\r\nContent-Type: video/iso.segment\r\n"));
        let (head, part) = live.ask(format!(
            "GET /hls/{last}.m4s?k={key} HTTP/1.1\r\nRange: bytes=10-19\r\nConnection: close\r\n\r\n"
        ));
        assert_eq!(status(&head), "206", "{head}");
        assert!(head.contains(&format!("\r\nContent-Range: bytes 10-19/{}\r\n", whole.len())));
        assert_eq!(part, &whole[10..20]);
        let (head, _) = live.ask(format!(
            "GET /hls/{last}.m4s?k={key} HTTP/1.1\r\nRange: bytes={}-\r\n\r\n",
            whole.len()
        ));
        assert_eq!(status(&head), "416");
        assert!(head.contains(&format!("\r\nContent-Range: bytes */{}\r\n", whole.len())));
        // A segment not kept.
        assert_eq!(status(&live.get(&format!("/hls/0.m4s?k={key}")).0), "404");
        assert_eq!(status(&live.get(&format!("/hls/9999.m4s?k={key}")).0), "404");
        // A segment served counts the viewer.
        live.wait_for(ServerEvent::Viewers(1));
        live.server.stop();
    }

    #[test]
    fn the_viewer_limit_refuses_a_second_key() {
        let live = Live::start(Config {
            viewer_limit: 1,
            ..Config::default()
        });
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let first = live.key("");
        let mut watching = live.connect();
        watching
            .write_all(format!("GET /live.mp4?k={first} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_stream(&mut watching, 8);
        let second = live.key("");
        let (head, body) = live.get(&format!("/live.mp4?k={second}"));
        assert_eq!(status(&head), "403");
        assert!(head.contains("\r\nContent-Type: application/json\r\n"));
        assert_eq!(body, br#"{"full":true}"#);
        live.server.set_viewer_limit(0);
        let mut other = live.connect();
        other
            .write_all(format!("GET /live.mp4?k={second} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        let (head, _) = read_stream(&mut other, 8);
        assert!(head.starts_with("HTTP/1.1 200 "));
        live.wait_for(ServerEvent::Viewers(2));
        live.server.stop();
    }

    #[test]
    fn a_third_stream_closes_the_oldest_even_blocked_on_a_write() {
        let live = Live::start(Config::default());
        let input = live.server.input();
        input(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let watch = || {
            let mut stream = live.connect();
            stream
                .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
                .unwrap();
            read_stream(&mut stream, 8);
            stream
        };
        // It reads no more: chunks go in until its thread is stuck, nothing written for 300 ms.
        let stalled = watch();
        let (_, chunks) = stream_pieces();
        let deadline = Instant::now() + Duration::from_secs(20);
        let (mut written, mut since) = (0, Instant::now());
        while since.elapsed() < Duration::from_millis(300) {
            assert!(Instant::now() < deadline, "the stalled stream never blocked");
            for chunk in &chunks {
                input(&chunk.bytes);
            }
            thread::sleep(Duration::from_millis(5));
            let now = live.server.stats().bytes_out;
            if now != written {
                (written, since) = (now, Instant::now());
            }
        }

        let _second = watch();
        let _third = watch();
        // Well before the write's own 10 s limit, with nothing read from it.
        let asked = Instant::now();
        while live.server.shared.lock_connections().open.len() > 2 {
            assert!(
                asked.elapsed() < Duration::from_secs(2),
                "the oldest stream is still open"
            );
            thread::sleep(Duration::from_millis(10));
        }
        drop(stalled);
        live.server.stop();
    }

    /// Reads event stream lines until `data: <state>`.
    fn read_until_state(stream: &mut TcpStream, state: &str) {
        let wanted = format!("data: {state}\n\n");
        let mut seen = Vec::new();
        let mut byte = [0u8];
        while !seen.ends_with(wanted.as_bytes()) {
            let n = stream.read(&mut byte).unwrap();
            assert_eq!(
                n,
                1,
                "the stream closed before {state}: {}",
                String::from_utf8_lossy(&seen)
            );
            seen.push(byte[0]);
        }
    }

    #[test]
    fn a_restart_ends_the_streams_and_the_next_init_starts_a_new_run() {
        let live = Live::start(Config::default());
        let old_input = live.server.input();
        old_input(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let mut events = live.connect();
        events
            .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_until_state(&mut events, "live");
        let mut watching = live.connect();
        watching
            .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_stream(&mut watching, 8);
        live.wait_for(ServerEvent::Viewers(1));

        live.server.restart(String::new(), Look::default());
        read_until_state(&mut events, "restarting");
        let mut rest = Vec::new();
        watching.read_to_end(&mut rest).unwrap();
        assert_eq!(status(&live.get(&format!("/live.mp4?k={key}")).0), "503");
        // The old pipeline's last bytes are dropped; the count holds through the restart.
        old_input(STREAM);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(live.events().iter().filter(|e| **e == ServerEvent::Serving).count(), 1);
        assert_eq!(live.server.stats().viewers, 1);

        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        assert_eq!(live.events().iter().filter(|e| **e == ServerEvent::Serving).count(), 2);
        read_until_state(&mut events, "live");
        let (head, _) = live.get(&format!("/hls/live.m3u8?k={key}"));
        assert_eq!(status(&head), "200");
        live.server.stop();
    }

    #[test]
    fn a_new_password_revokes_the_keys() {
        let live = Live::start(Config::default());
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let mut events = live.connect();
        events
            .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_until_state(&mut events, "live");
        live.server.restart("new".into(), Look::default());
        read_until_state(&mut events, "restarting");
        read_until_state(&mut events, "password");
        let mut rest = Vec::new();
        events.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty(), "closed after password");
        assert_eq!(status(&live.get(&format!("/api/events?k={key}")).0), "403");
        assert_eq!(live.key("new").len(), 22);
        live.server.stop();
    }

    #[test]
    fn minimized_reaches_the_pages() {
        let live = Live::start(Config::default());
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let mut events = live.connect();
        events
            .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_until_state(&mut events, "live");
        live.server.set_minimized(true);
        read_until_state(&mut events, "minimized");
        let (_, body) = live.get("/api/status");
        assert!(String::from_utf8(body).unwrap().contains(r#""state":"minimized""#));
        live.server.set_minimized(false);
        read_until_state(&mut events, "live");
        live.server.stop();
    }

    #[test]
    fn stop_sends_ended_and_closes_every_stream_within_a_second() {
        let live = Live::start(Config::default());
        live.server.input()(STREAM);
        live.wait_for(ServerEvent::Serving);
        let key = live.key("");
        let mut events = live.connect();
        events
            .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_until_state(&mut events, "live");
        let mut watching = live.connect();
        watching
            .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        read_stream(&mut watching, 8);
        // A reader that stopped reading: its socket buffers fill.
        let mut stalled = live.connect();
        stalled
            .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        for _ in 0..20 {
            live.server.input()(&STREAM[STREAM.len() / 2..]);
        }

        let port = live.port;
        let started = Instant::now();
        live.server.stop();
        assert!(
            started.elapsed() <= STOP_WAIT + Duration::from_millis(50),
            "{:?}",
            started.elapsed()
        );
        read_until_state(&mut events, "ended");
        let mut rest = Vec::new();
        assert_eq!(events.read_to_end(&mut rest).unwrap_or(0), 0);
        let _ = watching.read_to_end(&mut rest);
        stalled.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let _ = stalled.read_to_end(&mut rest);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn the_time_route_answers_only_when_debugging() {
        let live = Live::start(Config {
            debug_time: true,
            ..Config::default()
        });
        let (head, body) = live.get("/api/time");
        assert_eq!(status(&head), "200");
        let body = String::from_utf8(body).unwrap();
        let ms: u128 = body
            .strip_prefix(r#"{"t":"#)
            .unwrap()
            .strip_suffix('}')
            .unwrap()
            .parse()
            .unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        assert!(now.abs_diff(ms) < 5_000);
        live.server.stop();
        let live = Live::start(Config::default());
        assert_eq!(status(&live.get("/api/time").0), "404");
        live.server.stop();
    }
}
