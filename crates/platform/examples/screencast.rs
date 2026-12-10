//! The screen sharing portal (spec 20261126-171330-recording, research R9, T037), to check on
//! Linux:
//!
//! ```sh
//! cargo run -p capturax-platform --example screencast                     # the picker
//! cargo run -p capturax-platform --example screencast -- --token <token>  # the saved source
//! cargo run -p capturax-platform --example screencast -- --gst            # and 60 frames of it
//! cargo run -p capturax-platform --example screencast -- --hold 30        # stop it from the system
//! cargo run -p capturax-platform --example screencast -- --wait 3         # close with the picker open
//! ```
//!
//! Prints every event, then closes the cast after `--hold` seconds (5 by default), or when no
//! event came in `--wait` seconds (120 by default), and lists the
//! threads left. With `--gst`, `gst-launch-1.0 pipewiresrc` reads 60 frames from the cast's fd.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use capturax_platform::screencast::{CastEvent, ScreenCast};

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut token, mut gst, mut hold, mut wait) = (None, false, 5u64, 120u64);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--token" => token = args.next(),
            "--gst" => gst = true,
            "--hold" => hold = args.next().and_then(|text| text.parse().ok()).unwrap_or(hold),
            "--wait" => wait = args.next().and_then(|text| text.parse().ok()).unwrap_or(wait),
            other => panic!("unknown argument {other}"),
        }
    }
    let _ = env_logger_init();

    let started = Instant::now();
    println!("available: {}", ScreenCast::available());
    println!("available took {:?}", started.elapsed());

    let (send, events) = mpsc::channel();
    let started = Instant::now();
    let mut cast = ScreenCast::start(token, move |event| {
        let _ = send.send(event);
    });
    let mut closed_by_system = false;
    match events.recv_timeout(Duration::from_secs(wait)) {
        Ok(CastEvent::Started { cast: stream, token }) => {
            println!(
                "started after {:?}: node {} {:?} {:?} {}x{}",
                started.elapsed(),
                stream.node,
                stream.kind,
                stream.name,
                stream.width,
                stream.height
            );
            println!("token: {}", token.as_deref().unwrap_or("-"));
            if gst {
                read_frames(&stream);
            }
            match events.recv_timeout(Duration::from_secs(hold)) {
                Ok(event) => {
                    println!("event after {:?}: {event:?}", started.elapsed());
                    closed_by_system = matches!(event, CastEvent::Closed);
                }
                Err(_) => println!("held {hold} s"),
            }
        }
        Ok(event) => println!("event after {:?}: {event:?}", started.elapsed()),
        Err(_) => println!("no event in {wait} s"),
    }
    let closing = Instant::now();
    cast.close();
    println!(
        "closed in {:?} (by the system first: {closed_by_system})",
        closing.elapsed()
    );
    std::thread::sleep(Duration::from_millis(300));
    if let Ok(event) = events.try_recv() {
        println!("event after close: {event:?}");
    }
    print_threads();
}

fn env_logger_init() -> Result<(), log::SetLoggerError> {
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Debug
        }
        fn log(&self, record: &log::Record) {
            if record.target().starts_with("capturax") {
                eprintln!("{} {}", record.level(), record.args());
            }
        }
        fn flush(&self) {}
    }
    log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Debug))
}

#[cfg(target_os = "linux")]
fn read_frames(stream: &capturax_platform::screencast::Cast) {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    let fd = stream.fd.as_raw_fd();
    let started = Instant::now();
    let mut command = Command::new("gst-launch-1.0");
    command.args([
        "-q",
        "pipewiresrc",
        "fd=3",
        &format!("path={}", stream.node),
        "always-copy=true",
        "num-buffers=60",
        "!",
        "videoconvert",
        "!",
        "video/x-raw,format=NV12",
        "!",
        "fakesink",
    ]);
    // SAFETY: only async-signal-safe calls between fork and exec.
    unsafe {
        command.pre_exec(move || {
            if libc::dup2(fd, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    match command.status() {
        Ok(status) => println!("gst-launch read 60 frames: {status} in {:?}", started.elapsed()),
        Err(err) => println!("gst-launch failed: {err}"),
    }
}

#[cfg(not(target_os = "linux"))]
fn read_frames(_stream: &capturax_platform::screencast::Cast) {
    println!("--gst: Linux only");
}

fn print_threads() {
    #[cfg(target_os = "linux")]
    {
        let mut names: Vec<String> = std::fs::read_dir("/proc/self/task")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|task| std::fs::read_to_string(task.path().join("comm")).ok())
            .map(|name| name.trim().to_string())
            .collect();
        names.sort();
        println!("threads: {names:?}");
    }
}
