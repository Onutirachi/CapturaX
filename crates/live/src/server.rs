//! The HTTP server of the live (research R6, contracts/http.md): std threads and `httparse` on the
//! one dual-stack listener the app bound with `platform::net::listen` (the bind is an OS call,
//! constitution IV). An acceptor thread admits connections within the limits; each connection
//! gets a thread that reads heads with a deadline, answers the fixed routes and closes on any
//! error. Nothing a request carries ever reaches the file system: the routes are a fixed table
//! compared exactly.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::assets::{self, Asset};

/// A request head must be complete within this long (`408`).
const HEAD_TIMEOUT: Duration = Duration::from_secs(5);
/// The longest request head (`431`).
const MAX_HEAD: usize = 8 * 1024;
/// The most header lines in a head (`431` past it).
const MAX_HEADERS: usize = 64;
/// The longest request body (`413`): a password.
const MAX_BODY: usize = 256;
/// Connections open at once, all addresses (`503` past it).
const MAX_CONNECTIONS: usize = 64;
/// Connections open at once from one address (`429` past it).
const MAX_PER_ADDRESS: u32 = 12;
/// Requests a second from one address, and the burst it may spend at once (`429` past it).
const REQUESTS_PER_SECOND: f64 = 30.0;
/// An address's record is forgotten this long after its last connection or request.
const ADDRESS_FORGOTTEN: Duration = Duration::from_secs(10 * 60);
/// The most addresses remembered at once; a new address past it is refused (`503`) until older
/// records are forgotten. Keeps the table bounded when many addresses (an IPv6 prefix) connect.
const MAX_ADDRESSES: usize = 4096;
/// The `Retry-After` of a refusal over a limit, in seconds.
const RETRY_AFTER: &str = "2";
/// A blocked read wakes this often to see whether the server stops.
const READ_SLICE: Duration = Duration::from_millis(100);
/// How long one write may block (research R6).
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How often the acceptor looks for a connection when none is waiting.
const ACCEPT_POLL: Duration = Duration::from_millis(10);
/// A refused connection is kept this long after its answer (or until the client closes) so the
/// answer is read before the close; closing with the request unread would reset it.
const REFUSED_LINGER: Duration = Duration::from_secs(1);
/// The most refused connections lingering at once; past it the oldest closes.
const MAX_LINGERING: usize = 64;
/// How long [`Server::stop`] waits for the connection threads (FR-020).
const STOP_WAIT: Duration = Duration::from_secs(1);

/// Every answer carries these (contracts/http.md "General rules"). No `Server`, no CORS.
const SECURITY_HEADERS: &[(&str, &str)] = &[
    (
        "Content-Security-Policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; \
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

/// The live's server: an acceptor thread and a thread per connection (research R6).
pub struct Server {
    shared: Arc<Shared>,
    acceptor: Option<JoinHandle<()>>,
}

impl Server {
    /// Serves on `listener` until [`Server::stop`]. `on_event` is called from the server's
    /// threads.
    pub fn start(
        listener: TcpListener,
        config: Config,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
    ) -> Server {
        listener
            .set_nonblocking(true)
            .expect("a bound listener can be made nonblocking");
        let shared = Arc::new(Shared {
            config: Mutex::new(config),
            on_event: Box::new(on_event),
            stopping: AtomicBool::new(false),
            connections: Mutex::new(Connections::default()),
            closed: Condvar::new(),
        });
        let acceptor = {
            let shared = Arc::clone(&shared);
            thread::Builder::new()
                .name("live-accept".into())
                .spawn(move || accept(&listener, &shared))
                .expect("the OS starts the acceptor thread")
        };
        Server {
            shared,
            acceptor: Some(acceptor),
        }
    }

    /// Stop (FR-020): the listening socket and every connection close; returns once the
    /// connection threads ended, or after 1 s.
    pub fn stop(self) {
        drop(self);
    }

    fn shut_down(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        if let Some(acceptor) = self.acceptor.take()
            && acceptor.join().is_err()
        {
            log::error!("[live] the acceptor thread panicked");
        }
        let deadline = Instant::now() + STOP_WAIT;
        let mut connections = self.shared.lock_connections();
        for stream in connections.open.values() {
            // The thread sees its socket closed at its next read or write.
            let _ = stream.shutdown(Shutdown::Both);
        }
        while !connections.open.is_empty() {
            let now = Instant::now();
            if now >= deadline {
                log::warn!(
                    "[live] {} connection threads still running at stop",
                    connections.open.len()
                );
                break;
            }
            connections = self
                .shared
                .closed
                .wait_timeout(connections, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// What the server's threads share.
struct Shared {
    config: Mutex<Config>,
    #[expect(dead_code, reason = "T022 sends the viewer count and Serving")]
    on_event: Box<dyn Fn(ServerEvent) + Send + Sync>,
    stopping: AtomicBool,
    connections: Mutex<Connections>,
    /// Signalled when a connection closes.
    closed: Condvar,
}

impl Shared {
    fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn lock_connections(&self) -> MutexGuard<'_, Connections> {
        self.connections.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn debug_time(&self) -> bool {
        self.config.lock().unwrap_or_else(|e| e.into_inner()).debug_time
    }
}

/// The open connections and the per-address limits.
#[derive(Default)]
struct Connections {
    /// A handle on each open connection, to close it at stop.
    open: HashMap<u64, TcpStream>,
    next_id: u64,
    limits: Limits,
}

// --- Limits -------------------------------------------------------------------------------------

/// A token bucket: `REQUESTS_PER_SECOND` tokens a second, holding at most as many.
#[derive(Debug, Clone, Copy)]
struct TokenBucket {
    tokens: f64,
    last: Instant,
}

impl TokenBucket {
    fn full(now: Instant) -> Self {
        Self {
            tokens: REQUESTS_PER_SECOND,
            last: now,
        }
    }

    /// Takes a token; false when none is left.
    fn take(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.tokens = (self.tokens + elapsed * REQUESTS_PER_SECOND).min(REQUESTS_PER_SECOND);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// One address's record.
#[derive(Debug)]
struct Address {
    open: u32,
    bucket: TokenBucket,
    last_seen: Instant,
}

/// Why a connection is refused at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// `503`: the server is full.
    Full,
    /// `429`: the address holds its share.
    Address,
}

/// The connection limits (contracts/http.md "General rules"). Pure: the clock comes in.
#[derive(Debug, Default)]
struct Limits {
    total: usize,
    addresses: HashMap<IpAddr, Address>,
}

impl Limits {
    /// A new connection from `ip`; counted when admitted.
    fn connect(&mut self, ip: IpAddr, now: Instant) -> Result<(), Refusal> {
        self.forget(now);
        if self.total >= MAX_CONNECTIONS {
            return Err(Refusal::Full);
        }
        if !self.addresses.contains_key(&ip) && self.addresses.len() >= MAX_ADDRESSES {
            return Err(Refusal::Full);
        }
        let address = self.addresses.entry(ip).or_insert_with(|| Address {
            open: 0,
            bucket: TokenBucket::full(now),
            last_seen: now,
        });
        address.last_seen = now;
        if address.open >= MAX_PER_ADDRESS {
            return Err(Refusal::Address);
        }
        address.open += 1;
        self.total += 1;
        Ok(())
    }

    /// A connection from `ip` closed.
    fn disconnect(&mut self, ip: IpAddr) {
        if let Some(address) = self.addresses.get_mut(&ip)
            && address.open > 0
        {
            address.open -= 1;
            self.total -= 1;
        }
    }

    /// A request from `ip`; false past the address's rate (`429`).
    fn request(&mut self, ip: IpAddr, now: Instant) -> bool {
        match self.addresses.get_mut(&ip) {
            Some(address) => {
                address.last_seen = now;
                address.bucket.take(now)
            }
            None => false,
        }
    }

    /// Drops the records of addresses with nothing open and no activity for 10 minutes.
    fn forget(&mut self, now: Instant) {
        self.addresses
            .retain(|_, a| a.open > 0 || now.saturating_duration_since(a.last_seen) < ADDRESS_FORGOTTEN);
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

// --- Requests and answers -----------------------------------------------------------------------

/// An answer's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    BadRequest,
    NotFound,
    MethodNotAllowed,
    RequestTimeout,
    ContentTooLarge,
    TooManyRequests,
    HeadTooLarge,
    Unavailable,
}

impl Status {
    fn line(self) -> &'static str {
        match self {
            Status::Ok => "200 OK",
            Status::BadRequest => "400 Bad Request",
            Status::NotFound => "404 Not Found",
            Status::MethodNotAllowed => "405 Method Not Allowed",
            Status::RequestTimeout => "408 Request Timeout",
            Status::ContentTooLarge => "413 Content Too Large",
            Status::TooManyRequests => "429 Too Many Requests",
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
    while !shared.stopping() {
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
    let ip = peer.ip().to_canonical();
    let mut connections = shared.lock_connections();
    if let Err(refusal) = connections.limits.connect(ip, Instant::now()) {
        drop(connections);
        let status = match refusal {
            Refusal::Full => Status::Unavailable,
            Refusal::Address => Status::TooManyRequests,
        };
        return refuse(stream, status);
    }
    let id = connections.next_id;
    connections.next_id += 1;
    let handle = stream.try_clone();
    let Ok(handle) = handle else {
        connections.limits.disconnect(ip);
        return None;
    };
    connections.open.insert(id, handle);
    drop(connections);

    let thread_shared = Arc::clone(shared);
    let spawned = thread::Builder::new().name("live-conn".into()).spawn(move || {
        let _open = Open {
            shared: &thread_shared,
            id,
            ip,
        };
        if stream.set_nonblocking(false).is_ok() && stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_ok() {
            let _ = stream.set_nodelay(true);
            Connection {
                stream,
                ip,
                shared: &thread_shared,
                buffer: Vec::new(),
            }
            .serve();
        }
    });
    if let Err(e) = spawned {
        log::warn!("[live] no thread for a connection: {e}");
        let mut connections = shared.lock_connections();
        connections.open.remove(&id);
        connections.limits.disconnect(ip);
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
    ip: IpAddr,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        let mut connections = self.shared.lock_connections();
        connections.open.remove(&self.id);
        connections.limits.disconnect(self.ip);
        drop(connections);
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
    ip: IpAddr,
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
        }
    }

    /// Answers one request; false when the connection closes after it.
    fn answer(&mut self, head: &Head, _body: &[u8]) -> bool {
        let allowed = self.shared.lock_connections().limits.request(self.ip, Instant::now());
        if !allowed {
            let answer = refusal_head(Status::TooManyRequests, &[("Retry-After", RETRY_AFTER)]);
            self.send(&answer, &[]);
            return false;
        }
        let (path, _key) = split_target(&head.target);
        match route(&head.method, path, self.shared.debug_time()) {
            Err(Miss::NotFound) => {
                self.send(&refusal_head(Status::NotFound, &[]), &[]);
                false
            }
            Err(Miss::Method(allow)) => {
                let answer = refusal_head(Status::MethodNotAllowed, &[("Allow", allow)]);
                self.send(&answer, &[]);
                false
            }
            Ok(Route::Static { asset, head: no_body }) => {
                let close = head.close;
                let text = self::head(
                    Status::Ok,
                    &[("Content-Type", asset.content_type)],
                    Some(asset.bytes.len()),
                    close,
                );
                let body = if no_body { &[][..] } else { asset.bytes };
                self.send(&text, body) && !close
            }
            // The API and media routes come with T022.
            Ok(_) => {
                self.send(&refusal_head(Status::NotFound, &[]), &[]);
                false
            }
        }
    }

    /// Writes an answer; false when the write failed.
    fn send(&mut self, head: &str, body: &[u8]) -> bool {
        let written = self
            .stream
            .write_all(head.as_bytes())
            .and_then(|()| self.stream.write_all(body))
            .and_then(|()| self.stream.flush());
        written.is_ok()
    }

    /// Reads the next request head and its body within `HEAD_TIMEOUT`. A connection that sends
    /// nothing after an answered request closes quietly; on its first request it gets `408`.
    fn next_request(&mut self, first: bool) -> Next {
        let deadline = Instant::now() + HEAD_TIMEOUT;
        let head = loop {
            if !self.buffer.is_empty() {
                match parse_head(&self.buffer) {
                    Ok(Some(head)) => break head,
                    Ok(None) => {}
                    Err(status) => return Next::Refuse(status),
                }
            }
            match self.fill(deadline) {
                Fill::More => {}
                Fill::Closed => return Next::Close,
                Fill::TimedOut if self.buffer.is_empty() && !first => return Next::Close,
                Fill::TimedOut => return Next::Refuse(Status::RequestTimeout),
            }
        };
        let end = head.length + head.body;
        while self.buffer.len() < end {
            match self.fill(deadline) {
                Fill::More => {}
                Fill::Closed => return Next::Close,
                Fill::TimedOut => return Next::Refuse(Status::RequestTimeout),
            }
        }
        let body = self.buffer[head.length..end].to_vec();
        self.buffer.drain(..end);
        Next::Request { head, body }
    }

    /// Reads what comes before `deadline`, waking every `READ_SLICE` to see whether the server
    /// stops.
    fn fill(&mut self, deadline: Instant) -> Fill {
        let mut scratch = [0u8; 4096];
        loop {
            if self.shared.stopping() {
                return Fill::Closed;
            }
            let now = Instant::now();
            if now >= deadline {
                return Fill::TimedOut;
            }
            let slice = (deadline - now).min(READ_SLICE).max(Duration::from_millis(1));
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
    use std::net::Ipv4Addr;

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(192, 0, 2, last))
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
    fn the_bucket_allows_a_burst_of_30_then_30_a_second() {
        let start = Instant::now();
        let mut bucket = TokenBucket::full(start);
        for i in 0..30 {
            assert!(bucket.take(start), "request {i}");
        }
        assert!(!bucket.take(start));
        // One token comes back every 1/30 s.
        let later = start + Duration::from_millis(34);
        assert!(bucket.take(later));
        assert!(!bucket.take(later));
        // A second refills it, no further.
        let much_later = later + Duration::from_secs(10);
        for i in 0..30 {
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

        // 10 s at 60 a second: the burst, then 30 a second.
        let mut bucket = TokenBucket::full(start);
        let passed = (0..600)
            .filter(|&i| {
                let at = start + Duration::from_secs_f64(f64::from(i) / 60.0);
                bucket.take(at)
            })
            .count();
        assert!((329..=331).contains(&passed), "{passed}");
    }

    #[test]
    fn twelve_connections_per_address() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for _ in 0..12 {
            assert_eq!(limits.connect(ip(1), now), Ok(()));
        }
        assert_eq!(limits.connect(ip(1), now), Err(Refusal::Address));
        assert_eq!(limits.connect(ip(2), now), Ok(()));
        limits.disconnect(ip(1));
        assert_eq!(limits.connect(ip(1), now), Ok(()));
        assert_eq!(limits.total, 13);
    }

    #[test]
    fn sixty_four_connections_in_total() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for i in 0..64u8 {
            assert_eq!(limits.connect(ip(i / 8), now), Ok(()), "{i}");
        }
        assert_eq!(limits.connect(ip(200), now), Err(Refusal::Full));
        assert_eq!(limits.connect(ip(0), now), Err(Refusal::Full));
        limits.disconnect(ip(3));
        assert_eq!(limits.connect(ip(200), now), Ok(()));
        assert_eq!(limits.total, 64);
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
        for _ in 0..30 {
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

        limits.forget(last + ADDRESS_FORGOTTEN - Duration::from_secs(1));
        assert!(limits.addresses.contains_key(&ip(1)));
        limits.forget(last + ADDRESS_FORGOTTEN);
        assert!(!limits.addresses.contains_key(&ip(1)));
    }

    #[test]
    fn an_address_with_a_connection_open_is_kept() {
        let start = Instant::now();
        let mut limits = Limits::default();
        limits.connect(ip(1), start).unwrap();
        limits.forget(start + ADDRESS_FORGOTTEN * 3);
        assert!(limits.addresses.contains_key(&ip(1)));
    }

    #[test]
    fn the_address_table_is_bounded() {
        let now = Instant::now();
        let mut limits = Limits::default();
        for i in 0..MAX_ADDRESSES {
            let address = IpAddr::V6(std::net::Ipv6Addr::from(i as u128));
            limits.connect(address, now).unwrap();
            limits.disconnect(address);
        }
        let new = IpAddr::V6(std::net::Ipv6Addr::from(u128::MAX));
        assert_eq!(limits.connect(new, now), Err(Refusal::Full));
        // A known address still comes in; once the old records are forgotten, a new one too.
        let known = IpAddr::V6(std::net::Ipv6Addr::from(7u128));
        assert_eq!(limits.connect(known, now), Ok(()));
        assert_eq!(limits.connect(new, now + ADDRESS_FORGOTTEN), Ok(()));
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
             media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; \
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
        (Server::start(listener, Config::default(), |_| {}), port)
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
    fn the_thirteenth_connection_of_an_address_is_told_to_wait() {
        let (server, port) = start();
        let held: Vec<TcpStream> = (0..12)
            .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
            .collect();
        while server.shared.lock_connections().open.len() < 12 {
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
}
