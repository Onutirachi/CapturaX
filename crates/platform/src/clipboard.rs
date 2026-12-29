//! The clipboard (screenshot FR-001, research R4): a `clipboard` thread that owns one
//! `arboard::Clipboard` for the app's lifetime. On Linux the owner serves the image to the apps
//! that paste it (the X11 selection, or the Wayland data-control protocol), so it must live as
//! long as the image should stay pasteable (spec Edge Cases); on Windows arboard writes
//! `CF_DIBV5` and the registered `PNG` format. Text goes the same way (the live's link, direct
//! link FR-012).
//!
//! What was copied is handed over when the owner is dropped: on X11 arboard gives it to the clipboard
//! manager then, and on Wayland a manager reads it only while the owner lives. So the app, before it
//! quits, waits for these threads with [`finish`] (source fixes FR-022).

use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// How long after the last copy its owner stays, so that a Wayland clipboard manager has read it.
const HOLD: Duration = if cfg!(target_os = "linux") {
    Duration::from_millis(500)
} else {
    Duration::ZERO
};

/// What to put on the clipboard.
enum Content {
    Image { width: u32, height: u32, rgba: Arc<[u8]> },
    Text(String),
}

/// One thing to put on the clipboard, and where its answer goes (None: logged instead).
struct Job {
    content: Content,
    answer: Option<mpsc::Sender<Result<(), String>>>,
}

/// The `clipboard` threads running.
#[derive(Default)]
struct Threads {
    running: Mutex<usize>,
    ended: Condvar,
}

static THREADS: Threads = Threads {
    running: Mutex::new(0),
    ended: Condvar::new(),
};

impl Threads {
    /// Counts one more, until what it gives is dropped.
    fn enter(&'static self) -> Running {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Running(self)
    }

    /// Waits until none runs; false after `limit`.
    fn finish(&self, limit: Duration) -> bool {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self.ended.wait_timeout_while(running, limit, |running| *running > 0);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }
}

/// One thread's place in [`Threads`].
struct Running(&'static Threads);

impl Drop for Running {
    fn drop(&mut self) {
        *self.0.running.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.ended.notify_all();
    }
}

/// Waits, at the app's end and once every [`Clipboard`] was dropped, until what they copied is handed over, for
/// `limit` at most.
pub fn finish(limit: Duration) {
    if !THREADS.finish(limit) {
        log::warn!("clipboard: not handed over within {limit:?}");
    }
}

/// The `clipboard` thread. Dropping it lets the thread end once its last job is done.
pub struct Clipboard {
    /// None when the thread could not start.
    jobs: Option<mpsc::Sender<Job>>,
}

impl Clipboard {
    /// Starts the thread; the system clipboard is opened on it at the first image.
    pub fn start() -> Clipboard {
        let mut clipboard = None;
        Self::start_in(&THREADS, HOLD, move |content| set(&mut clipboard, content))
    }

    /// [`start`](Self::start) counted in `threads`, with `set` in place of the system's clipboard.
    fn start_in(
        threads: &'static Threads,
        hold: Duration,
        set: impl FnMut(&Content) -> Result<(), String> + Send + 'static,
    ) -> Clipboard {
        let (jobs, queue) = mpsc::channel::<Job>();
        // Counted before it runs: an app that quits right away waits for it too.
        let running = threads.enter();
        let spawned = std::thread::Builder::new().name("clipboard".into()).spawn(move || {
            // Dropped last, after the clipboard that `set` owns.
            let _running = running;
            serve(queue, hold, set);
        });
        match spawned {
            Ok(_) => Clipboard { jobs: Some(jobs) },
            Err(err) => {
                log::warn!("clipboard: cannot start its thread: {err}");
                Clipboard { jobs: None }
            }
        }
    }

    /// Puts an RGBA image (`width × height`, rows of `width × 4` bytes) on the clipboard; blocks
    /// the caller (the screenshot worker) until done or `timeout`. Err carries a short reason for
    /// the log. An image still being set when `timeout` passes is set anyway, later.
    pub fn set_image(&self, width: u32, height: u32, rgba: Arc<[u8]>, timeout: Duration) -> Result<(), String> {
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(format!("{} bytes for {width}x{height}", rgba.len()));
        }
        let jobs = self.jobs.as_ref().ok_or("no clipboard thread")?;
        let (answer, result) = mpsc::channel();
        jobs.send(Job {
            content: Content::Image { width, height, rgba },
            answer: Some(answer),
        })
        .map_err(|_| "clipboard thread gone")?;
        match result.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!("timed out after {} ms", timeout.as_millis())),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("clipboard thread gone".into()),
        }
    }
}

impl Clipboard {
    /// Puts `text` on the clipboard without waiting; a failure is logged. Err only when the
    /// thread is gone.
    pub fn set_text(&self, text: String) -> Result<(), String> {
        let jobs = self.jobs.as_ref().ok_or("no clipboard thread")?;
        jobs.send(Job {
            content: Content::Text(text),
            answer: None,
        })
        .map_err(|_| "clipboard thread gone".into())
    }
}

/// The thread's loop: opens the clipboard at the first job (again at the next one when that
/// failed) and keeps it until the [`Clipboard`] is dropped, and for `hold` after the last copy.
fn serve(queue: mpsc::Receiver<Job>, hold: Duration, mut set: impl FnMut(&Content) -> Result<(), String>) {
    let mut copied: Option<Instant> = None;
    for job in queue {
        let result = set(&job.content);
        if result.is_ok() {
            copied = Some(Instant::now());
        }
        match job.answer {
            // The caller may have stopped waiting.
            Some(answer) => {
                let _ = answer.send(result);
            }
            None => {
                if let Err(err) = result {
                    log::warn!("clipboard: {err}");
                }
            }
        }
    }
    if let Some(left) = copied.and_then(|at| hold.checked_sub(at.elapsed())) {
        std::thread::sleep(left);
    }
}

fn set(clipboard: &mut Option<arboard::Clipboard>, content: &Content) -> Result<(), String> {
    if clipboard.is_none() {
        match arboard::Clipboard::new() {
            Ok(opened) => *clipboard = Some(opened),
            Err(err) => return Err(format!("no clipboard: {err}")),
        }
    }
    let Some(clipboard) = clipboard.as_mut() else {
        return Err("no clipboard".into());
    };
    match content {
        Content::Image { width, height, rgba } => clipboard.set_image(arboard::ImageData {
            width: *width as usize,
            height: *height as usize,
            bytes: std::borrow::Cow::Borrowed(rgba),
        }),
        Content::Text(text) => clipboard.set_text(text.as_str()),
    }
    .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_size_is_refused_before_the_clipboard() {
        let clipboard = Clipboard { jobs: None };
        let rgba: Arc<[u8]> = vec![0u8; 15].into();
        let err = clipboard.set_image(2, 2, rgba, Duration::from_millis(10)).unwrap_err();
        assert_eq!(err, "15 bytes for 2x2");
    }

    #[test]
    fn no_thread_is_an_error_not_a_wait() {
        let clipboard = Clipboard { jobs: None };
        let rgba: Arc<[u8]> = vec![0u8; 16].into();
        assert_eq!(
            clipboard.set_image(2, 2, rgba, Duration::from_secs(5)),
            Err("no clipboard thread".into())
        );
    }

    #[test]
    fn text_without_thread_is_an_error() {
        let clipboard = Clipboard { jobs: None };
        assert_eq!(clipboard.set_text("x".into()), Err("no clipboard thread".into()));
    }

    fn threads() -> &'static Threads {
        Box::leak(Box::default())
    }

    /// Tells when it is dropped, as arboard's object hands over what was copied.
    struct Owner(mpsc::Sender<&'static str>);

    impl Drop for Owner {
        fn drop(&mut self) {
            let _ = self.0.send("handed over");
        }
    }

    /// A clipboard whose copies take `slow`, and what it did.
    fn slow(threads: &'static Threads, slow: Duration, hold: Duration) -> (Clipboard, mpsc::Receiver<&'static str>) {
        let (told, did) = mpsc::channel();
        let owner = Owner(told);
        let clipboard = Clipboard::start_in(threads, hold, move |_| {
            std::thread::sleep(slow);
            let _ = owner.0.send("copied");
            Ok(())
        });
        (clipboard, did)
    }

    #[test]
    fn quitting_waits_until_every_copy_is_handed_over() {
        let threads = threads();
        let hold = Duration::from_millis(100);
        let two = [10, 60].map(|ms| slow(threads, Duration::from_millis(ms), hold));
        for (clipboard, _) in &two {
            clipboard.set_text("x".into()).unwrap();
        }
        let start = Instant::now();
        let did = two.map(|(_dropped, did)| did);
        assert!(threads.finish(Duration::from_secs(20)));
        assert!(start.elapsed() >= hold, "read by a clipboard manager first");
        for did in did {
            assert_eq!(did.try_iter().collect::<Vec<_>>(), ["copied", "handed over"]);
        }
    }

    #[test]
    fn quitting_does_not_wait_for_a_stuck_clipboard_nor_for_an_unused_one() {
        let stuck = threads();
        let (clipboard, _did) = slow(stuck, Duration::from_secs(5), Duration::ZERO);
        clipboard.set_text("x".into()).unwrap();
        drop(clipboard);
        let start = Instant::now();
        assert!(!stuck.finish(Duration::from_millis(200)));
        assert!(start.elapsed() < Duration::from_secs(3), "{:?}", start.elapsed());

        let unused = threads();
        drop(slow(unused, Duration::ZERO, Duration::from_secs(60)));
        assert!(unused.finish(Duration::from_secs(20)));
    }

    #[test]
    fn timeout_answers_while_the_thread_is_busy() {
        // A thread that takes the job and never answers in time.
        let (jobs, queue) = mpsc::channel::<Job>();
        let busy = std::thread::spawn(move || {
            let job = queue.recv().unwrap();
            std::thread::sleep(Duration::from_millis(200));
            let _ = job.answer.unwrap().send(Ok(()));
        });
        let clipboard = Clipboard { jobs: Some(jobs) };
        let rgba: Arc<[u8]> = vec![0u8; 4].into();
        let err = clipboard.set_image(1, 1, rgba, Duration::from_millis(20)).unwrap_err();
        assert_eq!(err, "timed out after 20 ms");
        busy.join().unwrap();
    }
}
