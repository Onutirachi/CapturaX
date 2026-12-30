//! Single instance (FR-013, contracts/single-instance.md): one running instance per settings
//! location. The first start claims a local channel named from the location and listens on a
//! thread; a later start finds the name taken, sends `show` and exits.
//!
//! The channel is a named pipe on Windows and an abstract Unix socket on Linux (research R10);
//! this module holds the shared part: the name, the protocol and the listener thread.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::os::instance as os;

/// How long a second start waits for the running instance, which answers only once it has loaded:
/// Chromium's `kTimeoutInSeconds` (process_singleton_posix.cc).
pub const ANSWER_WAIT: Duration = Duration::from_secs(20);

/// How long the running instance waits for a request line once connected (where the OS allows it),
/// and a stop for the listener's thread.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(1);

/// How long the listener waits after a failed accept before it listens again.
const ACCEPT_PAUSE: Duration = Duration::from_secs(1);

/// How long a start waits to claim the name again after the running instance went.
const CLAIM_PAUSE: Duration = Duration::from_millis(50);

/// The only request the listener accepts.
const SHOW: &[u8] = b"show";

/// Longest line read before giving up on a connection: longer than any valid line.
const MAX_LINE: usize = 32;

/// The channel name for a settings location (or, with settings in memory, the executable):
/// `capturax-` and the FNV-1a 64-bit hash of the resolved path as 16 hex digits.
///
/// The path is resolved first (its folder made canonical, so a file that does not exist yet
/// gives the same name as once it does), and on Windows compared without case, so two starts
/// through differently written paths share one instance.
pub fn instance_name(path: &Path) -> String {
    let resolved = resolve(path);
    let text = resolved.to_string_lossy();
    let text = if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.into_owned()
    };
    format!("capturax-{:016x}", fnv1a(text.as_bytes()))
}

fn resolve(path: &Path) -> PathBuf {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    match (parent, path.file_name()) {
        (Some(parent), Some(name)) => match parent.canonicalize() {
            Ok(parent) => parent.join(name),
            Err(_) => path.to_path_buf(),
        },
        _ => path.canonicalize().unwrap_or_else(|_| path.to_path_buf()),
    }
}

/// FNV-1a, 64 bits: a few lines, and stable across Rust versions (unlike `DefaultHasher`).
fn fnv1a(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes
        .iter()
        .fold(OFFSET, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(PRIME))
}

/// The running instance's answer to `show`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The window was shown and brought to the front.
    Raised,
    /// The window was shown, but the platform did not let it take focus (Wayland).
    ShownNotRaised,
}

impl Answer {
    fn line(self) -> &'static [u8] {
        match self {
            Answer::Raised => b"raised\n",
            Answer::ShownNotRaised => b"shown-not-raised\n",
        }
    }

    fn parse(line: &[u8]) -> Option<Self> {
        match line {
            b"raised" => Some(Answer::Raised),
            b"shown-not-raised" => Some(Answer::ShownNotRaised),
            _ => None,
        }
    }
}

/// The result of claiming the instance name.
pub enum Claim {
    /// This is the only instance: start listening with [`Listener::serve`].
    First(Listener),
    /// Another instance runs: ask it to show its window with [`Client::show`].
    Running(Client),
}

/// Claims the instance `name` (from [`instance_name`]). An error means the channel could not be
/// created for another reason than a running instance.
pub fn claim_instance(name: &str) -> io::Result<Claim> {
    Ok(match os::bind(name)? {
        Some(listener) => Claim::First(Listener {
            name: name.to_owned(),
            os: listener,
        }),
        None => Claim::Running(Client { name: name.to_owned() }),
    })
}

/// What a start found.
pub enum Start {
    /// It is the only instance: its listener.
    First(Listener),
    /// Another instance runs and showed its window.
    Shown(Answer),
    /// Another instance has the name and gave no answer in time.
    NoAnswer,
}

/// Claims the instance `name`, or asks the running one to show its window, for up to `wait`. When
/// that one closes or dies meanwhile, this start takes its place (Chromium's
/// `NotifyOtherProcessWithTimeoutOrCreate`).
pub fn claim_or_show(name: &str, wait: Duration) -> io::Result<Start> {
    let until = Instant::now() + wait;
    loop {
        let client = match claim_instance(name)? {
            Claim::First(listener) => return Ok(Start::First(listener)),
            Claim::Running(client) => client,
        };
        match client.show(until.saturating_duration_since(Instant::now())) {
            Reply::Answered(answer) => return Ok(Start::Shown(answer)),
            // The name is free a moment after its last connection ends.
            Reply::Gone if Instant::now() + CLAIM_PAUSE < until => thread::sleep(CLAIM_PAUSE),
            Reply::Gone | Reply::Silent => return Ok(Start::NoAnswer),
        }
    }
}

/// The claimed name, not listening yet.
pub struct Listener {
    name: String,
    os: os::Listener,
}

impl Listener {
    /// Listens on a thread until the returned [`Serving`] drops. For each `show` it calls
    /// `on_show`, which shows the window (through the event loop) and returns whether the
    /// platform lets it come to the front ([`crate::can_raise_window`]).
    pub fn serve(self, on_show: impl Fn() -> bool + Send + 'static) -> io::Result<Serving> {
        let stop = Arc::new(AtomicBool::new(false));
        let leaving = Arc::new(AtomicBool::new(false));
        let (done_tx, done) = mpsc::channel();
        let listener = self.os;
        let thread_stop = Arc::clone(&stop);
        let thread_leaving = Arc::clone(&leaving);
        thread::Builder::new().name("single-instance".into()).spawn(move || {
            serve(
                || listener.accept(),
                &on_show,
                &thread_stop,
                &thread_leaving,
                ACCEPT_PAUSE,
            );
            drop(listener);
            let _ = done_tx.send(());
        })?;
        Ok(Serving {
            name: self.name,
            stop,
            leaving,
            done,
        })
    }
}

/// Serves the connections `accept` gives until `stop`. Only that ends it, and so releases the name:
/// after an error it listens again (source fixes FR-007).
fn serve<C: Read + Write>(
    accept: impl Fn() -> io::Result<C>,
    on_show: &dyn Fn() -> bool,
    stop: &AtomicBool,
    leaving: &AtomicBool,
    pause: Duration,
) {
    let mut failing = false;
    while !stop.load(Ordering::Acquire) {
        match accept() {
            Ok(_) if stop.load(Ordering::Acquire) => break,
            // Closed without an answer: the other start waits for the name.
            Ok(_) if leaving.load(Ordering::Acquire) => {}
            Ok(mut conn) => {
                failing = false;
                if let Err(e) = serve_one(&mut conn, on_show) {
                    log::debug!("single instance: connection dropped: {e}");
                }
            }
            Err(e) => {
                if !failing {
                    log::warn!("single instance: cannot listen, trying again: {e}");
                }
                failing = true;
                // In steps: a stop meanwhile does not wait for the whole pause.
                let until = Instant::now() + pause;
                while !stop.load(Ordering::Acquire) && Instant::now() < until {
                    thread::sleep(Duration::from_millis(20).min(pause));
                }
            }
        }
    }
}

/// Answers one connection: reads one line and answers it, or closes the connection on anything
/// but `show`.
fn serve_one(conn: &mut (impl Read + Write), on_show: &dyn Fn() -> bool) -> io::Result<()> {
    let Some(line) = read_line(conn)? else {
        return Ok(());
    };
    if line != SHOW {
        log::warn!("single instance: unknown request ignored");
        return Ok(());
    }
    log::info!("single instance: another start asked to show the window");
    let answer = if on_show() {
        Answer::Raised
    } else {
        Answer::ShownNotRaised
    };
    conn.write_all(answer.line())?;
    conn.flush()
}

/// Reads up to a newline. None when the line is too long, is not finished, or the peer closed
/// first.
fn read_line(conn: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::with_capacity(MAX_LINE);
    let mut byte = [0u8; 1];
    while line.len() < MAX_LINE {
        if conn.read(&mut byte)? == 0 {
            return Ok(None);
        }
        if byte[0] == b'\n' {
            return Ok(Some(line));
        }
        line.push(byte[0]);
    }
    Ok(None)
}

/// The listening instance. Dropping it stops the thread and releases the name (quit sequence).
pub struct Serving {
    name: String,
    stop: Arc<AtomicBool>,
    leaving: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
}

impl Serving {
    /// The app is quitting: no start is told that the window was shown any more. The name stays taken
    /// until this drops.
    pub fn leave(&self) {
        self.leaving.store(true, Ordering::Release);
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // Wakes the thread from its accept; it then sees the flag and closes the channel.
        drop(os::connect(&self.name, TIMEOUT));
        if self.done.recv_timeout(TIMEOUT).is_err() {
            log::warn!("single instance: listener did not stop; released at exit");
        }
    }
}

/// What came of a `show`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Answered(Answer),
    /// The running instance closed or died, or is quitting.
    Gone,
    /// No answer in time, or it may not be asked.
    Silent,
}

/// A connection to the running instance.
pub struct Client {
    name: String,
}

impl Client {
    /// Sends `show` and waits up to `wait` for the answer.
    pub fn show(&self, wait: Duration) -> Reply {
        let (tx, rx) = mpsc::channel();
        let name = self.name.clone();
        // A thread, so the wait is bounded on Windows too, where pipe reads have no timeout.
        let spawned = thread::Builder::new()
            .name("single-instance-client".into())
            .spawn(move || {
                let _ = tx.send(exchange(&name, wait));
            });
        if let Err(e) = spawned {
            log::warn!("single instance: {e}");
            return Reply::Silent;
        }
        reply_of(rx.recv_timeout(wait).unwrap_or(Err(io::ErrorKind::TimedOut.into())))
    }
}

fn reply_of(exchanged: io::Result<Option<Answer>>) -> Reply {
    use io::ErrorKind as K;
    match exchanged {
        Ok(Some(answer)) => Reply::Answered(answer),
        Ok(None) => Reply::Gone,
        // It runs, out of this one's reach (as administrator, say): trying again changes nothing.
        Err(e) if e.kind() == K::PermissionDenied => {
            log::warn!("single instance: the running instance cannot be asked: {e}");
            Reply::Silent
        }
        // Linux's read timeout is `WouldBlock`.
        Err(e) if matches!(e.kind(), K::TimedOut | K::WouldBlock) => {
            log::warn!("single instance: no answer from the running instance in time");
            Reply::Silent
        }
        Err(e) => {
            log::debug!("single instance: the running instance went: {e}");
            Reply::Gone
        }
    }
}

/// None when the other side closed without an answer.
fn exchange(name: &str, wait: Duration) -> io::Result<Option<Answer>> {
    let mut conn = os::connect(name, wait.max(Duration::from_millis(1)))?;
    conn.write_all(SHOW)?;
    conn.write_all(b"\n")?;
    conn.flush()?;
    Ok(read_line(&mut conn)?.and_then(|line| Answer::parse(&line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One side of a connection in memory: reads `input`, collects what is written.
    struct Fake {
        input: io::Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Fake {
        fn new(input: &[u8]) -> Self {
            Self {
                input: io::Cursor::new(input.to_vec()),
                output: Vec::new(),
            }
        }
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn answer_to(input: &[u8], raised: bool) -> (Vec<u8>, bool) {
        let called = std::cell::Cell::new(false);
        let mut conn = Fake::new(input);
        serve_one(&mut conn, &|| {
            called.set(true);
            raised
        })
        .unwrap();
        (conn.output, called.get())
    }

    #[test]
    fn fnv1a_matches_the_reference_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn name_is_prefix_and_sixteen_hex_digits() {
        let name = instance_name(Path::new("/no/such/folder/capturax.toml"));
        let hash = name.strip_prefix("capturax-").unwrap();
        assert_eq!(hash.len(), 16);
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }

    #[test]
    fn missing_file_and_existing_file_share_a_name() {
        let dir = tempfile_dir();
        let file = dir.join("capturax.toml");
        let before = instance_name(&file);
        std::fs::write(&file, "").unwrap();
        assert_eq!(instance_name(&file), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn different_folders_have_different_names() {
        assert_ne!(
            instance_name(Path::new("/one/capturax.toml")),
            instance_name(Path::new("/two/capturax.toml"))
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_names_ignore_case() {
        assert_eq!(
            instance_name(Path::new(r"D:\No\Such\capturax.toml")),
            instance_name(Path::new(r"d:\no\such\CAPTURAX.toml"))
        );
    }

    #[test]
    fn show_is_answered_from_the_callback() {
        assert_eq!(answer_to(b"show\n", true), (b"raised\n".to_vec(), true));
        assert_eq!(answer_to(b"show\n", false), (b"shown-not-raised\n".to_vec(), true));
    }

    #[test]
    fn an_accept_error_does_not_end_the_listening() {
        // Three errors, a `show`, an error, a `show`; then the stop.
        let stop = AtomicBool::new(false);
        let turn = std::cell::Cell::new(0);
        let shows = std::cell::Cell::new(0);
        let accept = || {
            turn.set(turn.get() + 1);
            match turn.get() {
                4 | 6 => Ok(Fake::new(b"show\n")),
                7 => {
                    stop.store(true, Ordering::Release);
                    Ok(Fake::new(b"show\n"))
                }
                _ => Err(io::Error::other("invented")),
            }
        };
        let on_show = || {
            shows.set(shows.get() + 1);
            true
        };
        serve(
            accept,
            &on_show,
            &stop,
            &AtomicBool::new(false),
            Duration::from_millis(1),
        );
        assert_eq!((turn.get(), shows.get()), (7, 2));
    }

    #[test]
    fn anything_else_closes_without_acting() {
        for input in [
            &b"show"[..],
            b"",
            b"Show\n",
            b"show \n",
            b"show\r\n",
            b"quit\n",
            &[b'x'; 100],
        ] {
            assert_eq!(answer_to(input, true), (Vec::new(), false), "{input:?}");
        }
    }

    #[test]
    fn only_an_instance_that_went_is_waited_for() {
        use io::ErrorKind as K;
        for (kind, reply) in [
            (K::NotFound, Reply::Gone),
            (K::BrokenPipe, Reply::Gone),
            (K::TimedOut, Reply::Silent),
            (K::WouldBlock, Reply::Silent),
            (K::PermissionDenied, Reply::Silent),
        ] {
            assert_eq!(reply_of(Err(kind.into())), reply, "{kind:?}");
        }
        assert_eq!(reply_of(Ok(None)), Reply::Gone);
    }

    #[test]
    fn answers_parse() {
        assert_eq!(Answer::parse(b"raised"), Some(Answer::Raised));
        assert_eq!(Answer::parse(b"shown-not-raised"), Some(Answer::ShownNotRaised));
        assert_eq!(Answer::parse(b"ok"), None);
        for answer in [Answer::Raised, Answer::ShownNotRaised] {
            let line = answer.line();
            assert_eq!(Answer::parse(&line[..line.len() - 1]), Some(answer));
        }
    }

    fn tempfile_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capturax-instance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}
