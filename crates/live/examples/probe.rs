//! The server probe (spec 20261210-141616-direct-link SC-008, quickstart §3): asks a running live
//! what a stranger might and expects only refusals.
//!
//! ```sh
//! cargo run -p capturax-live --example probe -- <address>:<port>
//! ```
//!
//! Prints each answer and exits with 1 when any of them is not the refusal contracts/http.md
//! gives. `/api/status` is read before and after: the probe must not change it. It takes about
//! 15 s (the slow heads wait for the server's 5 s).

use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Longer than the server's 5 s for a request head.
const PATIENCE: Duration = Duration::from_secs(8);
/// The most connections the server keeps from one address (contracts/http.md).
const PER_ADDRESS: usize = 64;
const FLOOD: usize = 200;

/// What came back on a connection, up to its close.
enum Answer {
    /// The status, the head and the body.
    Http(String, String, Vec<u8>),
    /// Closed or reset without an answer.
    Cut,
    /// Neither an answer nor a close within [`PATIENCE`].
    Silent,
}

fn main() -> ExitCode {
    let Some(target) = std::env::args().nth(1) else {
        eprintln!("usage: probe <address>:<port>");
        return ExitCode::FAILURE;
    };
    let server = target
        .to_socket_addrs()
        .ok()
        .and_then(|mut found| found.next())
        .expect("an <address>:<port>");
    let mut probe = Probe { server, failures: 0 };

    let before = probe.status();
    println!("status before: {before}");
    probe.methods();
    probe.paths();
    probe.malformed();
    probe.too_large();
    probe.slow_heads();
    probe.flood();
    // The flood's places are free again once its connections end.
    std::thread::sleep(Duration::from_millis(500));
    let after = probe.status();
    probe.report("status after", &after, after == before);

    if probe.failures == 0 {
        println!("passed: only refusals");
        ExitCode::SUCCESS
    } else {
        println!("FAILED: {} not as expected", probe.failures);
        ExitCode::FAILURE
    }
}

struct Probe {
    server: SocketAddr,
    failures: u32,
}

impl Probe {
    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect_timeout(&self.server, PATIENCE).expect("the live answers");
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        stream.set_write_timeout(Some(PATIENCE)).unwrap();
        stream
    }

    fn report(&mut self, what: &str, answer: &str, passed: bool) {
        if !passed {
            self.failures += 1;
        }
        println!("{} {what}: {answer}", if passed { "ok  " } else { "FAIL" });
    }

    /// `/api/status`'s body: the one request here that is meant to be answered.
    fn status(&self) -> String {
        let mut stream = self.connect();
        stream
            .write_all(b"GET /api/status HTTP/1.1\r\nConnection: close\r\n\r\n")
            .expect("the live reads");
        match read_answer(&mut stream) {
            Answer::Http(status, _, body) if status == "200" => String::from_utf8_lossy(&body).into_owned(),
            answer => format!("no status ({})", shown(&answer)),
        }
    }

    /// Sends `request` and expects the refusal `wanted`.
    fn refused(&mut self, what: &str, request: &[u8], wanted: &str) {
        let mut stream = self.connect();
        // A write the server cut short shows in the answer.
        let _ = stream.write_all(request);
        let answer = read_answer(&mut stream);
        let passed = is_refusal(&answer, wanted);
        self.report(what, &shown(&answer), passed);
    }

    fn methods(&mut self) {
        for method in ["POST", "PUT", "DELETE", "PATCH", "OPTIONS", "TRACE", "PROPFIND"] {
            for path in ["/", "/api/status", "/live.mp4"] {
                let request = format!("{method} {path} HTTP/1.1\r\nContent-Length: 0\r\n\r\n");
                self.refused(&format!("{method} {path}"), request.as_bytes(), "405");
            }
        }
        for (line, wanted) in [
            ("GET /api/key", "405"),
            ("HEAD /live.mp4", "405"),
            ("OPTIONS *", "404"),
            ("CONNECT example.com:443", "404"),
        ] {
            self.refused(line, format!("{line} HTTP/1.1\r\n\r\n").as_bytes(), wanted);
        }
    }

    fn paths(&mut self) {
        for path in [
            "/nothing",
            "/admin",
            "/capturax.toml",
            "/capturax.log",
            "/../capturax.toml",
            "/../../../../etc/passwd",
            "/js/../../capturax.toml",
            "/js/../index.html",
            "/hls/../capturax.toml",
            "/..\\capturax.toml",
            "/%2e%2e/",
            "/%2e%2e/capturax.toml",
            "/%2e%2e%2fcapturax.toml",
            "/..%5ccapturax.toml",
            "/%252e%252e/capturax.toml",
            "//etc/passwd",
            "/etc/passwd",
            "/C:/Windows/win.ini",
            "//localhost/c$/Windows/win.ini",
            "file:///etc/passwd",
            "/index.html%00",
            "/api/status/",
            "/hls/-1.m4s",
            "/hls/99999999999999999999999.m4s",
        ] {
            self.refused(
                &format!("GET {path}"),
                format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes(),
                "404",
            );
        }
        // The media without a key, or with one the live never gave.
        for path in [
            "/live.mp4",
            "/live.mp4?k=../../capturax.toml",
            "/api/events",
            "/hls/live.m3u8",
            "/hls/init.mp4?k=AAAAAAAAAAAAAAAAAAAAAA",
            "/hls/0.m4s",
        ] {
            self.refused(
                &format!("GET {path}"),
                format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes(),
                "403",
            );
        }
    }

    fn malformed(&mut self) {
        let cases: [(&str, &[u8]); 7] = [
            ("a request line of one word", b"HELLO\r\n\r\n"),
            ("a request line without a path", b"GET HTTP/1.1\r\n\r\n"),
            ("an unknown version", b"GET / HTTP/9.9\r\n\r\n"),
            ("a header without a colon", b"GET / HTTP/1.1\r\nno colon\r\n\r\n"),
            ("a NUL in the path", b"GET /\0 HTTP/1.1\r\n\r\n"),
            ("a TLS hello", b"\x16\x03\x01\x00\xa5\x01\x00\x00\xa1\x03\x03"),
            (
                "a chunked body",
                b"POST /api/key HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
            ),
        ];
        for (what, request) in cases {
            self.refused(what, request, "400");
        }
    }

    fn too_large(&mut self) {
        self.refused(
            "a 1 GB body announced",
            b"POST /api/key HTTP/1.1\r\nContent-Length: 1073741824\r\n\r\n",
            "413",
        );
        // The server stops reading at 8 KiB and closes on the rest: the reset may drop its 431
        // before it is read here.
        let mut request = b"GET / HTTP/1.1\r\nX-Long: ".to_vec();
        request.resize(1024 * 1024, b'a');
        request.extend_from_slice(b"\r\n\r\n");
        let started = Instant::now();
        let mut stream = self.connect();
        let _ = stream.write_all(&request);
        let answer = read_answer(&mut stream);
        let passed = matches!(answer, Answer::Cut) || is_refusal(&answer, "431");
        let text = format!("{} after {:.1} s", shown(&answer), started.elapsed().as_secs_f64());
        self.report(
            "a 1 MB head",
            &text,
            passed && started.elapsed() < Duration::from_secs(4),
        );
    }

    /// A head that never ends, sent and left, then one byte at a time: both end at 5 s.
    fn slow_heads(&mut self) {
        let in_time = |waited: Duration| (4.5..6.5).contains(&waited.as_secs_f64());

        let started = Instant::now();
        let mut stream = self.connect();
        let _ = stream.write_all(b"GET / HTTP/1.1\r\nHost:");
        let answer = read_answer(&mut stream);
        let waited = started.elapsed();
        let text = format!("{} after {:.1} s", shown(&answer), waited.as_secs_f64());
        let passed = is_refusal(&answer, "408") && in_time(waited);
        self.report("a head left unfinished", &text, passed);

        let started = Instant::now();
        let mut stream = self.connect();
        stream.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let _ = stream.write_all(b"GET / HTTP/1.1\r\nX-Slow: ");
        let answer = loop {
            match read_answer(&mut stream) {
                Answer::Silent if started.elapsed() < PATIENCE => {
                    let _ = stream.write_all(b"a");
                }
                answer => break answer,
            }
        };
        let waited = started.elapsed();
        let text = format!("{} after {:.1} s", shown(&answer), waited.as_secs_f64());
        let passed = is_refusal(&answer, "408") && in_time(waited);
        self.report("a head sent a byte at a time", &text, passed);
    }

    /// Connections that ask nothing: the ones past the address's share are refused at once, the
    /// others when their 5 s are over.
    fn flood(&mut self) {
        let mut streams: Vec<TcpStream> = (0..FLOOD).map(|_| self.connect()).collect();
        let mut answers: BTreeMap<String, usize> = BTreeMap::new();
        for stream in &mut streams {
            let answer = read_answer(stream);
            let known = ["408", "429", "503"].into_iter().find(|s| is_refusal(&answer, s));
            let name = known.map_or_else(|| format!("unexpected: {}", shown(&answer)), str::to_owned);
            *answers.entry(name).or_default() += 1;
        }
        let count = |name: &str| answers.get(name).copied().unwrap_or(0);
        let over = count("429") + count("503");
        let passed = over >= FLOOD - PER_ADDRESS && over + count("408") == FLOOD;
        let text: Vec<String> = answers.iter().map(|(name, n)| format!("{n} × {name}")).collect();
        self.report(&format!("{FLOOD} connections at once"), &text.join(", "), passed);
    }
}

/// Reads until the close. A read timeout before the first byte is [`Answer::Silent`]; one after
/// it ends the answer there, so a stream that keeps coming or stays open is not a refusal.
fn read_answer(stream: &mut TcpStream) -> Answer {
    let mut bytes = Vec::new();
    let mut scratch = [0u8; 4096];
    let mut closed = false;
    // Every refusal is far shorter than this.
    while bytes.len() < 64 * 1024 {
        match stream.read(&mut scratch) {
            Ok(0) => {
                closed = true;
                break;
            }
            Ok(n) => bytes.extend_from_slice(&scratch[..n]),
            Err(e) if timed_out(&e) && bytes.is_empty() => return Answer::Silent,
            Err(e) => {
                closed = !timed_out(&e);
                break;
            }
        }
    }
    if bytes.is_empty() {
        return Answer::Cut;
    }
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(bytes.len(), |at| at + 4);
    let mut head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    if !closed {
        head.push_str("(left open)");
    }
    let status = head.split(' ').nth(1).unwrap_or("").to_owned();
    Answer::Http(status, head, bytes.split_off(end))
}

fn timed_out(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// The status `wanted` with nothing else: no body, no word on the server, and the connection
/// closed.
fn is_refusal(answer: &Answer, wanted: &str) -> bool {
    let Answer::Http(status, head, body) = answer else {
        return false;
    };
    let head = head.to_ascii_lowercase();
    status == wanted && body.is_empty() && !head.contains("\r\nserver:") && !head.ends_with("(left open)")
}

fn shown(answer: &Answer) -> String {
    match answer {
        Answer::Http(_, head, body) => {
            let line = head.lines().next().unwrap_or("");
            let line = line.strip_prefix("HTTP/1.1 ").unwrap_or(line);
            let open = if head.ends_with("(left open)") {
                ", left open"
            } else {
                ""
            };
            match body.len() {
                0 => format!("{line}{open}"),
                n => format!("{line}, {n} bytes of body{open}"),
            }
        }
        Answer::Cut => "closed without an answer".into(),
        Answer::Silent => "nothing".into(),
    }
}
