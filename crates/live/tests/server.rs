//! The live server end to end (quickstart §1, contracts/http.md): a real server on 127.0.0.1 and
//! `::1`, fed the recorded stream `data/stream-x264.mp4` at real speed, asked by plain sockets.
//! Every answer read here is checked for the five headers every answer carries.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use capturax_live::assets;
use capturax_live::chunks::{Bytes, Chunk, Chunker, Piece};
use capturax_live::server::{Config, Input, Look, Server, ServerEvent};
use socket2::{Domain, SockAddr, SockRef, Socket, Type};

/// 10 s of the live pipeline's output: x264 640×360 at 30 fps, a key frame every second, AAC.
const STREAM: &[u8] = include_bytes!("data/stream-x264.mp4");

const V4: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const V6: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

/// contracts/http.md "General rules": on every answer.
const SECURITY_HEADERS: [&str; 5] = [
    "Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; \
     img-src 'self' data:; font-src 'self'; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; \
     base-uri 'none'; form-action 'none'",
    "X-Content-Type-Options: nosniff",
    "Referrer-Policy: no-referrer",
    "Cross-Origin-Resource-Policy: same-origin",
    "Cache-Control: no-store",
];

/// How long `ServerEvent::Viewers` may take after a change (FR-025).
const VIEWERS_WITHIN: Duration = Duration::from_secs(2);

// --- The recorded stream

struct Stream {
    init: Bytes,
    timescale: u32,
    chunks: Vec<Chunk>,
}

fn stream() -> Stream {
    let mut pieces = Chunker::new().push(STREAM).into_iter();
    let Some(Piece::Init { bytes, timescale, .. }) = pieces.next() else {
        panic!("the stream starts with its init segment");
    };
    let chunks = pieces
        .map(|p| match p {
            Piece::Chunk(c) => c,
            Piece::Init { .. } => panic!("one init segment"),
        })
        .collect();
    Stream {
        init: bytes,
        timescale,
        chunks,
    }
}

/// Splits bytes a viewer received after the init segment into chunks.
fn chunks_of(init: &[u8], body: &[u8]) -> Vec<Chunk> {
    let mut chunker = Chunker::new();
    let mut pieces = chunker.push(init).into_iter();
    assert!(matches!(pieces.next(), Some(Piece::Init { .. })));
    chunker
        .push(body)
        .into_iter()
        .map(|p| match p {
            Piece::Chunk(c) => c,
            Piece::Init { .. } => panic!("one init segment in a stream"),
        })
        .collect()
}

/// Feeds a server's input like the live pipeline: the init segment, then each chunk when its time
/// comes, the recorded chunks over and over, until dropped.
struct Feeder {
    stop: Arc<AtomicBool>,
    fed: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl Feeder {
    fn start(input: Input) -> Feeder {
        let stop = Arc::new(AtomicBool::new(false));
        let fed = Arc::new(AtomicU64::new(0));
        let thread = {
            let (stop, fed) = (Arc::clone(&stop), Arc::clone(&fed));
            thread::spawn(move || {
                let stream = stream();
                input(&stream.init);
                let mut due = Instant::now();
                for chunk in stream.chunks.iter().cycle() {
                    let wait = due.saturating_duration_since(Instant::now());
                    if !wait.is_zero() {
                        thread::sleep(wait);
                    }
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    input(&chunk.bytes);
                    fed.fetch_add(chunk.bytes.len() as u64, Ordering::SeqCst);
                    due += Duration::from_nanos(chunk.duration * 1_000_000_000 / u64::from(stream.timescale));
                }
            })
        };
        Feeder {
            stop,
            fed,
            thread: Some(thread),
        }
    }

    /// Chunk bytes given to the input so far.
    fn fed(&self) -> u64 {
        self.fed.load(Ordering::SeqCst)
    }
}

impl Drop for Feeder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

// --- Answers

/// Reads an answer's head and checks the five headers and nothing that reveals the server.
fn read_head(stream: &mut TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut byte = [0u8];
    while !bytes.ends_with(b"\r\n\r\n") {
        let n = stream.read(&mut byte).expect("the answer comes in time");
        assert_eq!(n, 1, "the answer ended early: {}", String::from_utf8_lossy(&bytes));
        bytes.push(byte[0]);
    }
    let head = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = head.split("\r\n").collect();
    for wanted in SECURITY_HEADERS {
        assert_eq!(lines.iter().filter(|l| **l == wanted).count(), 1, "{wanted} in {head}");
    }
    for line in &lines[1..] {
        let name = line.split(':').next().unwrap().to_ascii_lowercase();
        assert!(
            name != "server" && !name.starts_with("access-control-"),
            "{line} in {head}"
        );
    }
    head
}

fn status(head: &str) -> &str {
    &head[9..12]
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.split("\r\n")
        .find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(": ")))
}

/// Reads one answer: its head and the body of its `Content-Length`.
fn read_answer(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let head = read_head(stream);
    let length = header(&head, "Content-Length").map_or(0, |v| v.parse().unwrap());
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).unwrap();
    (head, body)
}

/// The server closed the connection: nothing more comes.
fn assert_closed(stream: &mut TcpStream) {
    let mut rest = Vec::new();
    match stream.read_to_end(&mut rest) {
        Ok(_) => assert!(rest.is_empty(), "{}", String::from_utf8_lossy(&rest)),
        // A reset after the answer is a close too.
        Err(e) => assert_ne!(e.kind(), io::ErrorKind::WouldBlock, "still open"),
    }
}

/// A connection from `source` (a loopback address of its own) to `to`.
fn connect_from(source: IpAddr, to: SocketAddr) -> TcpStream {
    let socket = Socket::new(Domain::for_address(to), Type::STREAM, None).unwrap();
    socket.bind(&SockAddr::from(SocketAddr::new(source, 0))).unwrap();
    socket.connect(&SockAddr::from(to)).unwrap();
    let stream: TcpStream = socket.into();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream
}

// --- A live

struct Live {
    server: Server,
    address: SocketAddr,
    events: Arc<Mutex<Vec<ServerEvent>>>,
}

impl Live {
    fn start(ip: IpAddr, config: Config) -> Live {
        Live::on(TcpListener::bind(SocketAddr::new(ip, 0)).unwrap(), config)
    }

    fn on(listener: TcpListener, config: Config) -> Live {
        let address = listener.local_addr().unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&events);
        let server = Server::start(listener, config, move |e| sink.lock().unwrap().push(e)).unwrap();
        Live {
            server,
            address,
            events,
        }
    }

    /// Started and fed until the first key chunk is served.
    fn serving(ip: IpAddr, config: Config) -> (Live, Feeder) {
        let live = Live::start(ip, config);
        let feeder = Feeder::start(live.server.input());
        live.wait_for(ServerEvent::Serving);
        (live, feeder)
    }

    fn events(&self) -> Vec<ServerEvent> {
        self.events.lock().unwrap().clone()
    }

    fn viewer_counts(&self) -> Vec<u32> {
        self.events()
            .into_iter()
            .filter_map(|e| match e {
                ServerEvent::Viewers(n) => Some(n),
                ServerEvent::Serving => None,
            })
            .collect()
    }

    fn wait_until(&self, what: &str, within: Duration, done: impl Fn(&Live) -> bool) {
        let deadline = Instant::now() + within;
        while !done(self) {
            assert!(Instant::now() < deadline, "no {what} in {:?}", self.events());
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_for(&self, event: ServerEvent) {
        self.wait_until(&format!("{event:?}"), Duration::from_secs(2), |l| {
            l.events().contains(&event)
        });
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(self.address).unwrap();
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

    fn post_key(&self, password: &str) -> (String, Vec<u8>) {
        self.ask(format!(
            "POST /api/key HTTP/1.1\r\nContent-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\n\r\n{password}",
            password.len()
        ))
    }

    fn key(&self, password: &str) -> String {
        let (head, body) = self.post_key(password);
        assert_eq!(status(&head), "200", "{head}");
        let body = String::from_utf8(body).unwrap();
        let key = body
            .strip_prefix(r#"{"key":""#)
            .and_then(|b| b.strip_suffix(r#""}"#))
            .unwrap()
            .to_owned();
        assert_eq!(key.len(), 22);
        key
    }

    /// A streamed route (`/live.mp4`, `/api/events`) opened; its head read.
    fn open(&self, target: &str) -> (TcpStream, String) {
        let mut stream = self.connect();
        stream
            .write_all(format!("GET {target} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        let head = read_head(&mut stream);
        (stream, head)
    }

    fn watch(&self, key: &str) -> TcpStream {
        let (stream, head) = self.open(&format!("/live.mp4?k={key}"));
        assert_eq!(status(&head), "200", "{head}");
        stream
    }

    fn listen_events(&self, key: &str) -> TcpStream {
        let (stream, head) = self.open(&format!("/api/events?k={key}"));
        assert_eq!(status(&head), "200", "{head}");
        assert_eq!(header(&head, "Content-Type"), Some("text/event-stream"));
        stream
    }
}

/// Reads an event stream until `data: <state>`.
fn read_until_state(stream: &mut TcpStream, state: &str) {
    let wanted = format!("event: state\ndata: {state}\n\n");
    let mut seen = Vec::new();
    let mut byte = [0u8];
    while !seen.ends_with(wanted.as_bytes()) {
        let n = stream.read(&mut byte).unwrap();
        assert_eq!(n, 1, "closed before {state}: {}", String::from_utf8_lossy(&seen));
        seen.push(byte[0]);
    }
}

// --- Static routes and the general rules

#[test]
fn every_static_route_has_its_type_on_both_families() {
    for ip in [V4, V6] {
        let live = Live::start(ip, Config::default());
        let mut stream = live.connect();
        for path in assets::paths() {
            let asset = assets::lookup(path).unwrap();
            stream
                .write_all(format!("GET {path}?v=2 HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .unwrap();
            let (head, body) = read_answer(&mut stream);
            assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{path}: {head}");
            assert_eq!(header(&head, "Content-Type"), Some(asset.content_type), "{path}");
            assert_eq!(body, asset.bytes, "{path}");

            stream
                .write_all(format!("HEAD {path} HTTP/1.1\r\n\r\n").as_bytes())
                .unwrap();
            let head = read_head(&mut stream);
            assert_eq!(status(&head), "200", "{path}");
            assert_eq!(
                header(&head, "Content-Length"),
                Some(asset.bytes.len().to_string().as_str())
            );
        }
        live.server.stop();
    }
}

#[test]
fn errors_answer_and_close() {
    for ip in [V4, V6] {
        let live = Live::start(ip, Config::default());
        let many_lines: String = (0..65).map(|i| format!("X-{i}: y\r\n")).collect();
        let long_line = format!("X-Long: {}\r\n", "y".repeat(9 * 1024));
        let cases: Vec<(String, &str, Option<&str>)> = vec![
            ("GET /nothing HTTP/1.1\r\n\r\n".into(), "404", None),
            ("GET /../capturax.toml HTTP/1.1\r\n\r\n".into(), "404", None),
            ("GET /%2e%2e/ HTTP/1.1\r\n\r\n".into(), "404", None),
            ("GET //etc/passwd HTTP/1.1\r\n\r\n".into(), "404", None),
            ("GET /hls/007.m4s HTTP/1.1\r\n\r\n".into(), "404", None),
            ("DELETE / HTTP/1.1\r\n\r\n".into(), "405", Some("GET, HEAD")),
            (
                "POST /live.mp4 HTTP/1.1\r\nContent-Length: 0\r\n\r\n".into(),
                "405",
                Some("GET"),
            ),
            ("HEAD /api/status HTTP/1.1\r\n\r\n".into(), "405", Some("GET")),
            ("GET /api/key HTTP/1.1\r\n\r\n".into(), "405", Some("POST")),
            ("NOT HTTP\r\n\r\n".into(), "400", None),
            ("GET / HTTP/1.1\r\nno colon\r\n\r\n".into(), "400", None),
            (
                "POST /api/key HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n".into(),
                "400",
                None,
            ),
            (
                "POST /api/key HTTP/1.1\r\nContent-Length: 300\r\n\r\n".into(),
                "413",
                None,
            ),
            (format!("GET / HTTP/1.1\r\n{many_lines}\r\n"), "431", None),
            (format!("GET / HTTP/1.1\r\n{long_line}\r\n"), "431", None),
        ];
        for (request, wanted, allow) in cases {
            let mut stream = live.connect();
            stream.write_all(request.as_bytes()).unwrap();
            let (head, body) = read_answer(&mut stream);
            let shown = request.lines().next().unwrap();
            assert_eq!(status(&head), wanted, "{shown}: {head}");
            assert_eq!(header(&head, "Allow"), allow, "{shown}");
            assert_eq!(header(&head, "Connection"), Some("close"), "{shown}");
            assert!(body.is_empty(), "{shown}");
            assert_closed(&mut stream);
        }
        live.server.stop();
    }
}

#[test]
fn a_head_not_complete_in_5_s_gets_408() {
    let live = Live::start(V4, Config::default());
    let mut stream = live.connect();
    stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    let started = Instant::now();
    stream.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
    let head = read_head(&mut stream);
    let waited = started.elapsed();
    assert_eq!(status(&head), "408", "{head}");
    assert!(
        (Duration::from_millis(4900)..Duration::from_millis(6000)).contains(&waited),
        "{waited:?}"
    );
    assert_closed(&mut stream);
    live.server.stop();
}

#[test]
fn requests_past_the_burst_are_told_to_wait() {
    for ip in [V4, V6] {
        let live = Live::start(ip, Config::default());
        let mut stream = live.connect();
        let started = Instant::now();
        let mut served = 0;
        let head = loop {
            stream.write_all(b"GET /favicon.svg HTTP/1.1\r\n\r\n").unwrap();
            let (head, _) = read_answer(&mut stream);
            if status(&head) != "200" {
                break head;
            }
            served += 1;
        };
        // The burst of 400, plus what refilled while they were answered.
        let most = 401 + (started.elapsed().as_secs_f64() * 30.0) as u32;
        assert!((400..=most).contains(&served), "{served} of {most}");
        assert_eq!(status(&head), "429", "{head}");
        assert_eq!(header(&head, "Retry-After"), Some("2"));
        assert_closed(&mut stream);
        live.server.stop();
    }
}

#[test]
fn connections_past_64_from_one_address_are_told_to_wait() {
    for ip in [V4, V6] {
        let live = Live::start(ip, Config::default());
        // Each held connection answered once: the server counts it.
        let held: Vec<TcpStream> = (0..64)
            .map(|_| {
                let mut stream = live.connect();
                stream.write_all(b"GET /x.svg HTTP/1.1\r\n\r\n").unwrap();
                read_answer(&mut stream);
                stream
            })
            .collect();
        let mut extra = live.connect();
        extra.write_all(b"GET /x.svg HTTP/1.1\r\n\r\n").unwrap();
        let (head, body) = read_answer(&mut extra);
        assert_eq!(status(&head), "429", "{head}");
        assert_eq!(header(&head, "Retry-After"), Some("2"));
        assert!(body.is_empty());
        assert_closed(&mut extra);
        drop(held);
        live.server.stop();
    }
}

/// The `n`th connection of a crowd, spread over loopback addresses to stay within one's limit.
fn crowd_connect(live: &Live, n: u8) -> TcpStream {
    connect_from(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2 + n % 6)), live.address)
}

/// `count` event streams of `key`: connections with a request in progress.
fn hold_events(live: &Live, key: &str, count: u8) -> Vec<TcpStream> {
    (0..count)
        .map(|n| {
            let mut stream = crowd_connect(live, n);
            stream
                .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
                .unwrap();
            let head = read_head(&mut stream);
            assert_eq!(status(&head), "200", "connection {n}: {head}");
            stream
        })
        .collect()
}

/// `target` asked on a connection from an address of its own; the answer's head.
fn ask_from_another(live: &Live, target: &str) -> (TcpStream, String) {
    let mut stream = connect_from(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 9)), live.address);
    stream
        .write_all(format!("GET {target} HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    let head = read_head(&mut stream);
    (stream, head)
}

#[test]
fn the_last_16_places_serve_only_valid_keys() {
    let live = Live::start(V4, Config::default());
    let key = live.key("");
    let _held = hold_events(&live, &key, 111);
    // The 112th.
    let (stream, head) = ask_from_another(&live, "/x.svg");
    assert_eq!(status(&head), "200", "{head}");
    drop(stream);
    let _last = hold_events(&live, &key, 1);

    for target in ["/x.svg", "/api/status", "/x.svg?k=AAAAAAAAAAAAAAAAAAAAAA", "/nothing"] {
        // The connection before it may still be closing: it takes one of the 16 places.
        let (mut stream, head) = ask_from_another(&live, target);
        assert_eq!(status(&head), "503", "{target}: {head}");
        assert_eq!(header(&head, "Retry-After"), Some("2"));
        assert_closed(&mut stream);
    }
    let (_stream, head) = ask_from_another(&live, &format!("/x.svg?k={key}"));
    assert_eq!(status(&head), "200", "{head}");
    live.server.stop();
}

#[test]
fn a_head_has_1_s_past_96_connections() {
    let live = Live::start(V4, Config::default());
    let key = live.key("");
    let mut early = live.connect();
    early.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
    let started = Instant::now();
    let _held = hold_events(&live, &key, 96);
    let head = read_head(&mut early);
    assert_eq!(status(&head), "408", "{head}");
    let waited = started.elapsed();
    assert!(
        (Duration::from_millis(900)..Duration::from_millis(3000)).contains(&waited),
        "{waited:?}"
    );
    live.server.stop();
}

#[test]
fn a_full_server_closes_the_connection_waiting_the_longest() {
    let live = Live::start(V4, Config::default());
    let key = live.key("");
    let _held = hold_events(&live, &key, 126);
    let mut first = live.connect();
    // Only a part of a request: still waiting.
    first.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
    thread::sleep(Duration::from_millis(100));
    let mut second = live.connect();
    thread::sleep(Duration::from_millis(100));

    let (_viewer, head) = ask_from_another(&live, &format!("/api/events?k={key}"));
    assert_eq!(status(&head), "200", "{head}");
    // Closed without an answer: not its own 1 s limit, which gives `408`.
    assert_closed(&mut first);
    second
        .write_all(format!("GET /api/events?k={key} HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    let head = read_head(&mut second);
    assert_eq!(status(&head), "200", "the second one stayed: {head}");

    // All 128 have a request in progress.
    let (mut refused, head) = ask_from_another(&live, &format!("/x.svg?k={key}"));
    assert_eq!(status(&head), "503", "{head}");
    assert_eq!(header(&head, "Retry-After"), Some("2"));
    assert_closed(&mut refused);
    live.server.stop();
}

/// Runs `step` over and over on a thread of its own until `done`.
fn repeat(done: &Arc<AtomicBool>, mut step: impl FnMut() + Send + 'static) -> JoinHandle<()> {
    let done = Arc::clone(done);
    thread::spawn(move || {
        while !done.load(Ordering::SeqCst) {
            step();
        }
    })
}

/// A connection of the attack. Dropping it resets it: closed the usual way, thousands of them would
/// hold the system's ports for minutes and leave none to the other tests.
fn attack_from(source: Ipv4Addr, to: SocketAddr) -> TcpStream {
    let stream = connect_from(IpAddr::V4(source), to);
    SockRef::from(&stream).set_linger(Some(Duration::ZERO)).unwrap();
    stream
}

/// The `n`th address of 127.1.0.0/16.
fn nth_address(n: u16) -> Ipv4Addr {
    let [high, low] = n.to_be_bytes();
    Ipv4Addr::new(127, 1, high, low)
}

/// A wrong password, gone without waiting for a late answer.
fn guess_from(source: Ipv4Addr, to: SocketAddr) {
    let mut stream = attack_from(source, to);
    // The server may refuse it at any point.
    let _ = stream.write_all(b"POST /api/key HTTP/1.1\r\nContent-Length: 4\r\n\r\nopen");
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.read_to_end(&mut Vec::new());
}

/// Connections from `source` that never finish their request, brought back to `count`.
fn refill_unfinished(held: &mut Vec<TcpStream>, count: usize, source: Ipv4Addr, to: SocketAddr) {
    held.retain(|mut stream| matches!(stream.read(&mut [0u8]), Err(e) if e.kind() == io::ErrorKind::WouldBlock));
    while held.len() < count {
        let mut stream = attack_from(source, to);
        let _ = stream.write_all(b"GET / HTTP/1.1\r\nHost:");
        stream.set_nonblocking(true).unwrap();
        held.push(stream);
    }
}

/// SC-006 and rule 5 of contracts/server-limits.md. The addresses are IPv4 ones: a PC has only one
/// IPv6 loopback address, so a /64 counted as one client is tested on the limits alone.
#[test]
fn a_viewer_joins_and_another_sees_no_gap_during_an_attack() {
    /// More addresses than the 4,096 clients the server remembers.
    const ADDRESSES: u16 = 4200;
    let recorded = stream();
    let (live, _feeder) = Live::serving(
        V4,
        Config {
            password: "sesame".into(),
            ..Config::default()
        },
    );
    let to = live.address;
    let done = Arc::new(AtomicBool::new(false));

    // The viewer already watching.
    let mut watching = live.watch(&live.key("sesame"));
    let (played, longest_wait) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Duration::ZERO)));
    let watcher = {
        let (played, longest_wait) = (Arc::clone(&played), Arc::clone(&longest_wait));
        let mut buffer = [0u8; 16 * 1024];
        let mut last = Instant::now();
        repeat(&done, move || {
            let n = watching.read(&mut buffer).unwrap();
            assert_ne!(n, 0, "the stream ended");
            played.lock().unwrap().extend_from_slice(&buffer[..n]);
            let mut longest = longest_wait.lock().unwrap();
            *longest = last.elapsed().max(*longest);
            last = Instant::now();
        })
    };

    // The table full.
    thread::scope(|scope| {
        for first in 0..16 {
            scope.spawn(move || {
                for n in (first..ADDRESSES).step_by(16) {
                    let mut stream = attack_from(nth_address(n), to);
                    stream.write_all(b"GET /nothing HTTP/1.1\r\n\r\n").unwrap();
                    assert_eq!(status(&read_answer(&mut stream).0), "404");
                    assert_closed(&mut stream);
                }
            });
        }
    });
    // Wrong passwords past the limit, each from another address; then more of them all along.
    for n in 0..21 {
        guess_from(nth_address(n), to);
    }
    let mut n = 21;
    let guessing = repeat(&done, move || {
        guess_from(nth_address(n), to);
        n += 1;
        thread::sleep(Duration::from_millis(50));
    });

    // Nearly every place taken: one client keeps its 64 taken, another takes the rest once.
    let mut held = Vec::new();
    refill_unfinished(&mut held, 64, Ipv4Addr::new(127, 0, 0, 2), to);
    let mut once = Vec::new();
    refill_unfinished(&mut once, 62, Ipv4Addr::new(127, 0, 0, 3), to);
    let refilling = repeat(&done, move || {
        refill_unfinished(&mut held, 64, Ipv4Addr::new(127, 0, 0, 2), to);
        thread::sleep(Duration::from_millis(20));
    });

    // A friend opens the link: the page, its state, the password, the stream. Asked again while
    // the last places are kept for keys, as a reload does.
    let opened = Instant::now();
    let mut refused = 0;
    let mut ask = |request: &str| loop {
        let mut stream = connect_from(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 9)), to);
        stream.write_all(request.as_bytes()).unwrap();
        let (head, body) = read_answer(&mut stream);
        if status(&head) == "200" {
            break String::from_utf8(body).unwrap();
        }
        assert_eq!(status(&head), "503", "{head}");
        assert!(opened.elapsed() < Duration::from_secs(5), "still refused: {request}");
        refused += 1;
        thread::sleep(Duration::from_millis(100));
    };
    ask("GET / HTTP/1.1\r\nConnection: close\r\n\r\n");
    ask("GET /api/status HTTP/1.1\r\nConnection: close\r\n\r\n");
    let asked = Instant::now();
    let answer = ask("POST /api/key HTTP/1.1\r\nConnection: close\r\nContent-Length: 6\r\n\r\nsesame");
    let late = asked.elapsed();
    let key = answer.split('"').nth(3).unwrap();
    let (mut joined, head) = ask_from_another(&live, &format!("/live.mp4?k={key}"));
    assert_eq!(status(&head), "200", "{head}");
    let mut start = vec![0u8; recorded.init.len()];
    joined.read_exact(&mut start).unwrap();
    assert_eq!(start, &recorded.init[..]);
    let mut body = Vec::new();
    let mut buffer = [0u8; 16 * 1024];
    while chunks_of(&recorded.init, &body).is_empty() {
        let n = joined.read(&mut buffer).unwrap();
        assert_ne!(n, 0, "the stream ended");
        body.extend_from_slice(&buffer[..n]);
    }
    let playing = opened.elapsed();
    assert!(chunks_of(&recorded.init, &body)[0].key, "starts with a key chunk");

    done.store(true, Ordering::SeqCst);
    watcher.join().unwrap();
    guessing.join().unwrap();
    refilling.join().unwrap();
    let longest_wait = *longest_wait.lock().unwrap();
    eprintln!(
        "playing after {playing:?}, {refused} times refused, the password answered in {late:?}; \
         the other viewer waited {longest_wait:?} at most"
    );
    assert!(playing < Duration::from_secs(5), "{playing:?}");
    // The attack was on: the places were nearly gone and the wrong passwords past their limit.
    assert!(refused > 0, "never refused");
    assert!(late >= Duration::from_secs(2), "{late:?}");

    // The viewer already watching: every chunk in order, none late enough to stop the picture.
    let played = played.lock().unwrap();
    let got = chunks_of(&recorded.init, &played[recorded.init.len()..]);
    let first = recorded.chunks.iter().position(|c| c.bytes == got[0].bytes).unwrap();
    for (i, chunk) in got.iter().enumerate() {
        let wanted = &recorded.chunks[(first + i) % recorded.chunks.len()];
        assert_eq!(chunk.bytes, wanted.bytes, "chunk {i} of {}", got.len());
    }
    assert!(longest_wait < Duration::from_secs(1), "{longest_wait:?}");
    assert_eq!(live.server.stats().skips, 0);
    live.server.stop();
}

// --- Keys, the password and the limit

#[test]
fn no_media_byte_before_a_key() {
    for ip in [V4, V6] {
        let (live, feeder) = Live::serving(ip, Config::default());
        let old = live.key("");
        live.server.restart("new".into(), Look::default());
        drop(feeder);
        let _feeder = Feeder::start(live.server.input());
        live.wait_until("a second Serving", Duration::from_secs(2), |l| {
            l.events().iter().filter(|e| **e == ServerEvent::Serving).count() == 2
        });
        let revoked = format!("?k={old}");
        for path in [
            "/live.mp4",
            "/hls/live.m3u8",
            "/hls/init.mp4",
            "/hls/1.m4s",
            "/api/events",
        ] {
            for query in ["", "?k=", "?x=1", "?k=AAAAAAAAAAAAAAAAAAAAAA", revoked.as_str()] {
                let (head, body) = live.get(&format!("{path}{query}"));
                assert_eq!(status(&head), "403", "{path}{query}: {head}");
                assert!(body.is_empty(), "{path}{query}");
            }
        }
        live.server.stop();
    }
}

#[test]
fn the_password_is_checked_then_throttled() {
    let (live, _feeder) = Live::serving(
        V6,
        Config {
            password: "sesame".into(),
            ..Config::default()
        },
    );
    let (head, body) = live.get("/api/status");
    assert_eq!(header(&head, "Content-Type"), Some("application/json"));
    assert!(String::from_utf8(body).unwrap().contains(r#""password":true"#));

    let key = live.key("sesame");
    let mut watching = live.watch(&key);
    let mut first = [0u8; 8];
    watching.read_exact(&mut first).unwrap();

    for _ in 0..4 {
        let (head, body) = live.post_key("open");
        assert_eq!(status(&head), "401", "{head}");
        assert!(body.is_empty());
    }
    // The fourth failure starts a 1 s wait; the right password waits too.
    let (head, body) = live.post_key("sesame");
    assert_eq!(status(&head), "429", "{head}");
    assert_eq!(header(&head, "Retry-After"), Some("1"));
    assert!(body.is_empty());
    thread::sleep(Duration::from_millis(1050));
    live.key("sesame");
    live.server.stop();
}

#[test]
fn a_second_key_past_a_limit_of_one_is_refused() {
    let (live, _feeder) = Live::serving(
        V4,
        Config {
            viewer_limit: 1,
            ..Config::default()
        },
    );
    let first = live.key("");
    let mut watching = live.watch(&first);
    let mut bytes = [0u8; 8];
    watching.read_exact(&mut bytes).unwrap();
    live.wait_for(ServerEvent::Viewers(1));
    let second = live.key("");
    for path in ["/live.mp4", "/hls/live.m3u8"] {
        let (head, body) = live.get(&format!("{path}?k={second}"));
        assert_eq!(status(&head), "403", "{path}: {head}");
        assert_eq!(header(&head, "Content-Type"), Some("application/json"));
        assert_eq!(body, br#"{"full":true}"#);
    }
    // A place freed lets the second key in.
    drop(watching);
    live.wait_for(ServerEvent::Viewers(0));
    let mut again = live.watch(&second);
    again.read_exact(&mut bytes).unwrap();
    live.server.stop();
}

// --- The stream

#[test]
fn a_third_stream_of_a_key_closes_the_oldest() {
    let (live, _feeder) = Live::serving(V4, Config::default());
    let (key, other) = (live.key(""), live.key(""));
    let mut bystander = live.watch(&other);
    let mut first = live.watch(&key);
    let mut second = live.watch(&key);
    // Two of one key play together.
    let mut some = vec![0u8; 64 * 1024];
    first.read_exact(&mut some).unwrap();
    second.read_exact(&mut some).unwrap();
    live.wait_until("two viewers", Duration::from_secs(5), |l| l.server.stats().viewers == 2);

    let mut third = live.watch(&key);
    // What was already sent may still arrive, then the end.
    let asked = Instant::now();
    loop {
        match first.read(&mut some) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset => break,
            Err(e) => panic!("the oldest stream is still open: {e}"),
        }
        assert!(
            asked.elapsed() < Duration::from_secs(2),
            "the oldest stream still plays"
        );
    }
    for stream in [&mut second, &mut third, &mut bystander] {
        stream.read_exact(&mut some).unwrap();
    }
    assert_eq!(live.server.stats().viewers, 2);
    live.server.stop();
}

#[test]
fn a_stream_starts_with_the_init_segment_then_a_key_chunk() {
    let recorded = stream();
    for ip in [V4, V6] {
        let (live, _feeder) = Live::serving(ip, Config::default());
        // Somewhere inside a key window.
        thread::sleep(Duration::from_millis(1400));
        let key = live.key("");
        let (mut watching, head) = live.open(&format!("/live.mp4?k={key}"));
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
        assert_eq!(header(&head, "Content-Type"), Some("video/mp4"));
        assert!(header(&head, "X-Codecs").unwrap().starts_with("avc1."), "{head}");
        assert_eq!(header(&head, "Connection"), Some("close"));
        assert_eq!(header(&head, "Content-Length"), None);

        let mut init = vec![0u8; recorded.init.len()];
        watching.read_exact(&mut init).unwrap();
        assert_eq!(init, &recorded.init[..]);
        let mut body = Vec::new();
        let until = Instant::now() + Duration::from_millis(1500);
        let mut buffer = [0u8; 16 * 1024];
        while Instant::now() < until {
            let n = watching.read(&mut buffer).unwrap();
            assert_ne!(n, 0, "the stream ended");
            body.extend_from_slice(&buffer[..n]);
        }
        let got = chunks_of(&recorded.init, &body);
        assert!(got.len() >= 10, "{} chunks in 1.5 s", got.len());
        assert!(got[0].key, "the first chunk is a key chunk");
        // The recorded chunks in their order, none left out.
        let start = recorded.chunks.iter().position(|c| c.bytes == got[0].bytes).unwrap();
        for (i, chunk) in got.iter().enumerate() {
            let wanted = &recorded.chunks[(start + i) % recorded.chunks.len()];
            assert_eq!(chunk.bytes, wanted.bytes, "chunk {i}");
        }
        live.server.stop();
    }
}

#[test]
fn a_reader_that_stops_reading_skips_without_slowing_another() {
    let recorded = stream();
    // A small send buffer, inherited by every accepted connection. Linux grows a connection's
    // send buffer with its window, and on loopback (64 KiB segments) a stalled reader's grows to
    // about a megabyte: half a minute of this stream before the server's queue even fills. Over
    // a network (1460-byte segments) the kernel holds far less.
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    socket.set_send_buffer_size(16 * 1024).unwrap();
    socket.bind(&SockAddr::from(SocketAddr::new(V4, 0))).unwrap();
    socket.listen(128).unwrap();
    let live = Live::on(socket.into(), Config::default());
    let feeder = Feeder::start(live.server.input());
    live.wait_for(ServerEvent::Serving);
    let key = live.key("");

    // The reader that keeps up, from its own thread.
    let mut watching = live.watch(&key);
    let received = Arc::new(AtomicU64::new(0));
    let body = Arc::new(Mutex::new(Vec::new()));
    let done = Arc::new(AtomicBool::new(false));
    let reader = {
        let (received, body, done) = (Arc::clone(&received), Arc::clone(&body), Arc::clone(&done));
        thread::spawn(move || {
            let mut buffer = [0u8; 16 * 1024];
            while !done.load(Ordering::SeqCst) {
                let n = watching.read(&mut buffer).unwrap();
                assert_ne!(n, 0, "the stream ended");
                body.lock().unwrap().extend_from_slice(&buffer[..n]);
                received.fetch_add(n as u64, Ordering::SeqCst);
            }
        })
    };

    // The reader that stops: small socket buffers so its queue fills soon.
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    socket.connect(&SockAddr::from(live.address)).unwrap();
    let mut stalled: TcpStream = socket.into();
    stalled
        .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();

    let started = Instant::now();
    let (fed_before, received_before) = (feeder.fed(), received.load(Ordering::SeqCst));
    live.wait_until("a skip", Duration::from_secs(30), |l| l.server.stats().skips >= 1);
    let first_skip = started.elapsed();
    thread::sleep(Duration::from_secs(2));
    let (fed_after, received_after) = (feeder.fed(), received.load(Ordering::SeqCst));
    let elapsed = started.elapsed();
    done.store(true, Ordering::SeqCst);
    reader.join().unwrap();

    // It got what was fed while the other stalled, at the feed's rate: at most the largest
    // chunk in flight apart.
    let largest = recorded.chunks.iter().map(|c| c.bytes.len()).max().unwrap() as u64;
    let fed = fed_after - fed_before;
    let got = received_after - received_before;
    eprintln!(
        "first skip after {first_skip:?}; in {elapsed:?} fed {fed} bytes, the reader got {got}, \
         skips {}",
        live.server.stats().skips
    );
    assert!(fed.abs_diff(got) <= 2 * largest, "fed {fed}, got {got}");
    // And no skip of its own: every recorded chunk in order after its init segment.
    let body = body.lock().unwrap();
    let got = chunks_of(&recorded.init, &body[recorded.init.len()..]);
    let start = recorded.chunks.iter().position(|c| c.bytes == got[0].bytes).unwrap();
    for (i, chunk) in got.iter().enumerate() {
        let wanted = &recorded.chunks[(start + i) % recorded.chunks.len()];
        assert_eq!(chunk.bytes, wanted.bytes, "chunk {i} of {}", got.len());
    }
    // The stalled connection stays open (R6: the viewer skips, it is not closed).
    stalled.set_nonblocking(true).unwrap();
    let mut probe = [0u8; 1];
    assert!(
        matches!(stalled.read(&mut probe), Ok(1)),
        "the stalled stream is still open"
    );
    live.server.stop();
}

#[test]
fn a_reader_that_stops_reading_skips_with_the_systems_own_buffers() {
    // T088: no send buffer set on the listener: the server bounds each stream viewer's own, so
    // the kernel does not hold tens of seconds before the 2 s queue fills.
    let (live, _feeder) = Live::serving(V4, Config::default());
    let key = live.key("");
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    socket.connect(&SockAddr::from(live.address)).unwrap();
    let mut stalled: TcpStream = socket.into();
    stalled
        .write_all(format!("GET /live.mp4?k={key} HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    let started = Instant::now();
    live.wait_until("a skip", Duration::from_secs(8), |l| l.server.stats().skips >= 1);
    eprintln!("first skip after {:?}", started.elapsed());
    live.server.stop();
}

// --- Restart, stop and the viewer count

#[test]
fn a_restart_says_restarting_then_live_and_serves_a_new_init() {
    let recorded = stream();
    for ip in [V4, V6] {
        let (live, feeder) = Live::serving(ip, Config::default());
        let key = live.key("");
        let mut events = live.listen_events(&key);
        read_until_state(&mut events, "live");
        let mut watching = live.watch(&key);
        let mut init = vec![0u8; recorded.init.len()];
        watching.read_exact(&mut init).unwrap();

        live.server.restart(String::new(), Look::default());
        drop(feeder);
        read_until_state(&mut events, "restarting");
        // The stream of the old run ends.
        watching.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut rest = Vec::new();
        watching.read_to_end(&mut rest).unwrap();
        let (head, body) = live.get(&format!("/live.mp4?k={key}"));
        assert_eq!(status(&head), "503", "{head}");
        assert!(body.is_empty());

        let _feeder = Feeder::start(live.server.input());
        read_until_state(&mut events, "live");
        let mut watching = live.watch(&key);
        watching.read_exact(&mut init).unwrap();
        assert_eq!(init, &recorded.init[..], "the new run starts with its init segment");
        live.server.stop();
    }
}

#[test]
fn stop_sends_ended_returns_within_1_s_and_refuses_new_connections() {
    for ip in [V4, V6] {
        let (live, _feeder) = Live::serving(ip, Config::default());
        let key = live.key("");
        let mut pages: Vec<TcpStream> = (0..2).map(|_| live.listen_events(&key)).collect();
        for page in &mut pages {
            read_until_state(page, "live");
        }
        let mut watching = live.watch(&key);
        let mut bytes = [0u8; 8];
        watching.read_exact(&mut bytes).unwrap();

        let address = live.address;
        let started = Instant::now();
        live.server.stop();
        let took = started.elapsed();
        assert!(took <= Duration::from_millis(1050), "{took:?}");
        for page in &mut pages {
            read_until_state(page, "ended");
            assert_closed(page);
        }
        watching.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut rest = Vec::new();
        let _ = watching.read_to_end(&mut rest);
        assert!(TcpStream::connect(address).is_err(), "connection refused after stop");
    }
}

#[test]
fn the_viewer_count_follows_viewers_coming_and_going() {
    let (live, _feeder) = Live::serving(V6, Config::default());
    let key = live.key("");
    let changed = |n: u32| {
        live.wait_until(&format!("Viewers({n})"), VIEWERS_WITHIN, |l| {
            l.viewer_counts().last() == Some(&n)
        });
    };
    let mut bytes = [0u8; 8];
    let mut first = live.watch(&key);
    first.read_exact(&mut bytes).unwrap();
    changed(1);
    let mut second = live.watch(&live.key(""));
    second.read_exact(&mut bytes).unwrap();
    changed(2);
    drop(first);
    changed(1);
    drop(second);
    changed(0);
    assert_eq!(live.viewer_counts(), [1, 2, 1, 0]);
    assert_eq!(live.server.stats().viewers, 0);
    live.server.stop();
}

#[test]
fn a_page_stopped_in_the_background_is_still_a_viewer_until_it_closes() {
    let (live, _feeder) = Live::serving(
        V4,
        Config {
            viewer_limit: 1,
            ..Config::default()
        },
    );
    let key = live.key("");
    let mut events = live.listen_events(&key);
    read_until_state(&mut events, "live");
    let mut bytes = [0u8; 8];
    let mut media = live.watch(&key);
    media.read_exact(&mut bytes).unwrap();
    live.wait_for(ServerEvent::Viewers(1));
    drop(media);
    thread::sleep(Duration::from_secs(5));
    assert_eq!(live.viewer_counts(), [1], "the media stopped, the page did not leave");
    let (head, _) = live.get(&format!("/live.mp4?k={}", live.key("")));
    assert_eq!(status(&head), "403", "its place is kept: {head}");

    // Back in front.
    let mut media = live.watch(&key);
    media.read_exact(&mut bytes).unwrap();
    drop(media);
    assert_eq!(live.viewer_counts(), [1]);

    drop(events);
    live.wait_until("Viewers(0)", VIEWERS_WITHIN, |l| l.viewer_counts() == [1, 0]);
    live.server.stop();
}
