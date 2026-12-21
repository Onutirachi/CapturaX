//! Records a screen or a window through a `ScreenSession` (tasks T036 and T038, research R7, R9),
//! to check by hand:
//!
//! ```sh
//! cargo run --release -p capturax-record --example screen_record -- <folder> <encoder> <seconds> screen [<model>]
//! cargo run --release -p capturax-record --example screen_record -- <folder> <encoder> <seconds> window <title part> [title-bar]
//! cargo run --release -p capturax-record --example screen_record -- <folder> <encoder> <seconds> portal [<token>]
//! ```
//!
//! `screen` and `window` are Windows'. `portal` is Linux': the system's picker (skipped with a
//! saved `<token>`, printed after each start), recorded at the cast's size (a window, whose size
//! the portal does not give, into 1920 × 1080) and at its maximum rate; the cast's `Closed` stops
//! the recording.
//!
//! A screen (the first listed whose model contains `<model>`, else the first) or the first window
//! whose title contains `<title part>` (or `hwnd:<handle>`), at its native size and refresh rate, for `<seconds>` into
//! `<folder>` with `<encoder>` (`nvh264enc`, `x264enc`, …). Prints the session's events and the
//! feeder's counts; a window that closes stops the recording. The process is not DPI aware: on a
//! scaled screen a window's listed size is scaled too (the picture keeps its aspect in bars).

use std::time::Instant;

use capture::ScreenSource;

fn main() {
    run();
}

struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!("{} {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

/// The chosen source, its size and rate, its name, where its frames are, and (Linux) the
/// portal's cast, kept open while recording.
struct Chosen {
    source: ScreenSource,
    width: u32,
    height: u32,
    fps: u32,
    name: String,
    memory: capturax_record::pipeline::InputMemory,
    cast: Option<platform::screencast::ScreenCast>,
}

#[cfg(windows)]
fn choose(kind: &str, rest: &[String], usage: &str, _events: std::sync::mpsc::Sender<String>) -> Chosen {
    use capturax_record::pipeline::InputMemory;
    use platform::capture as listing;

    let (source, width, height, fps, name) = match kind {
        "screen" => {
            let screens = listing::screens();
            let wanted = rest.first().map(String::as_str).unwrap_or("");
            let screen = screens
                .iter()
                .find(|s| s.model.contains(wanted))
                .or(screens.first())
                .expect("a screen");
            (
                ScreenSource::Monitor { handle: screen.handle },
                screen.width,
                screen.height,
                screen.refresh_hz,
                format!("screen {}", screen.model),
            )
        }
        "window" => {
            let wanted = rest.first().expect(usage);
            // `hwnd:<n>` picks a window by its handle.
            let handle: Option<u64> = wanted.strip_prefix("hwnd:").and_then(|h| h.parse().ok());
            let window = listing::windows()
                .into_iter()
                .find(|w| handle.map_or(w.title.contains(wanted.as_str()), |h| w.handle == h))
                .expect("a window with that title or handle");
            let title_bar = rest.get(1).is_some_and(|a| a == "title-bar");
            (
                ScreenSource::Window {
                    handle: window.handle,
                    title_bar,
                },
                window.width,
                window.height,
                60,
                format!("window \"{}\"", window.title),
            )
        }
        _ => panic!("usage: {usage}"),
    };
    Chosen {
        source,
        width,
        height,
        fps,
        name,
        memory: InputMemory::D3d12,
        cast: None,
    }
}

#[cfg(target_os = "linux")]
fn choose(kind: &str, rest: &[String], usage: &str, events: std::sync::mpsc::Sender<String>) -> Chosen {
    use std::os::fd::AsRawFd;
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    use capturax_record::pipeline::InputMemory;
    use platform::screencast::{CastEvent, ScreenCast};

    assert_eq!(kind, "portal", "usage: {usage}");
    let token = rest.first().cloned();
    let (sender, started) = mpsc::channel();
    let sender = Mutex::new(sender);
    let events = Mutex::new(events);
    let asked = Instant::now();
    let cast = ScreenCast::start(token, move |event| match event {
        CastEvent::Started { cast, token } => {
            let _ = sender.lock().unwrap().send(Ok((cast, token)));
        }
        CastEvent::Closed => {
            let _ = events.lock().unwrap().send("cast: Closed".into());
            let _ = events.lock().unwrap().send("lost".into());
        }
        other => {
            let _ = sender.lock().unwrap().send(Err(format!("{other:?}")));
        }
    });
    let (stream, token) = match started.recv_timeout(Duration::from_secs(120)) {
        Ok(Ok(started)) => started,
        Ok(Err(event)) => panic!("the cast did not start: {event}"),
        Err(_) => panic!("no answer from the picker in 120 s"),
    };
    println!(
        "cast started in {} ms: {:?} node {} {}x{} token {}",
        asked.elapsed().as_millis(),
        stream.kind,
        stream.node,
        stream.width,
        stream.height,
        token.as_deref().unwrap_or("-")
    );
    let (width, height) = if stream.width > 0 && stream.height > 0 {
        (stream.width, stream.height)
    } else {
        (1920, 1080)
    };
    let source = ScreenSource::Portal {
        fd: stream.fd.as_raw_fd(),
        node: stream.node,
    };
    // The fd stays open with the cast: `stream` is leaked for the run.
    std::mem::forget(stream);
    Chosen {
        source,
        width,
        height,
        fps: 60,
        name: format!("portal node {}", source_node(source)),
        memory: InputMemory::System,
        cast: Some(cast),
    }
}

#[cfg(target_os = "linux")]
fn source_node(source: ScreenSource) -> u32 {
    match source {
        ScreenSource::Portal { node, .. } => node,
        _ => 0,
    }
}

fn run() {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use capturax_record::encoders::{Codec, Encoder, Vendor};
    use capturax_record::pipeline::{Output, Plan, RECORDING_AUDIO_KBPS, RecordEvent, Recorder, Tracks};
    use capture::{ScreenEvent, ScreenSession};

    let _ = log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Info));
    // As the app: 1 ms timers, else the capture comes in bursts every 15.6 ms.
    let _timers = platform::precise_timers();
    gst::init().unwrap();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "<folder> <encoder> <seconds> screen [<model>] | window <title part> [title-bar] | portal [<token>]";
    let [folder, encoder, seconds, kind, rest @ ..] = args.as_slice() else {
        panic!("usage: {usage}");
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let element: &'static str = Box::leak(encoder.clone().into_boxed_str());
    let seconds: f64 = seconds.parse().unwrap();
    let even = |n: u32| n & !1;

    let (sender, events) = mpsc::channel::<String>();
    let Chosen {
        source,
        width,
        height,
        fps,
        name,
        memory,
        mut cast,
    } = choose(kind, rest, usage, sender.clone());
    let (width, height) = (even(width), even(height));
    println!("{name}: {width}x{height}@{fps} with {element}");

    let codec = if element.contains("265") {
        Codec::Hevc
    } else if element.contains("av1") {
        Codec::Av1
    } else {
        Codec::H264
    };
    let file = format!("{} {}.mp4", kind, element);
    let plan = Plan {
        output: Output::File(folder.join(&file)),
        tracks: Tracks::Separate,
        audio_kbps: RECORDING_AUDIO_KBPS,
        input_size: None,
        live: false,
        width,
        height,
        fps,
        input_format: capture::PixelFormat::Nv12,
        input_memory: memory,
        input_range: capture::Range::Limited,
        input_matrix: None,
        encoder: Encoder {
            codec,
            element,
            vendor: Vendor::Software,
        },
        bitrate_kbps: capturax_record::bitrate::auto_bitrate_kbps(codec, height, fps),
        sources: Vec::new(),
    };
    let path = plan.output.file().unwrap().to_path_buf();
    let record_events = Mutex::new(sender.clone());
    let recorder = Arc::new(
        Recorder::start(plan, move |event| {
            if !matches!(event, RecordEvent::Size(_)) {
                let _ = record_events.lock().unwrap().send(format!("record: {event:?}"));
            }
        })
        .unwrap(),
    );
    let opened = Instant::now();
    let screen_events = Mutex::new(sender);
    let session = ScreenSession::open(source, width, height, fps, 1, move |event| {
        let lost = event == ScreenEvent::Lost;
        let _ = screen_events
            .lock()
            .unwrap()
            .send(format!("screen at {} ms: {event:?}", opened.elapsed().as_millis()));
        if lost {
            let _ = screen_events.lock().unwrap().send("lost".into());
        }
    });
    let input = recorder.video();
    // Each frame's arrival and capture time, for the pacing's histograms.
    let times = Arc::new(Mutex::new(Vec::<(Instant, Instant)>::new()));
    let tap = {
        let times = times.clone();
        session.tap(2, move |buffer, captured| {
            let mut times = times.lock().unwrap();
            if times.is_empty() {
                println!("first frame {} ms after open", opened.elapsed().as_millis());
            }
            times.push((Instant::now(), captured));
            drop(times);
            input.push(buffer, captured);
        })
    };

    let until = Instant::now() + Duration::from_secs_f64(seconds);
    let mut last_stats = Instant::now();
    while Instant::now() < until {
        match events.recv_timeout(Duration::from_millis(100)) {
            Ok(text) if text == "lost" => break,
            Ok(text) => println!("{text}"),
            Err(_) => {}
        }
        if last_stats.elapsed() >= Duration::from_secs(5) {
            last_stats = Instant::now();
            println!("{:?}, tapdrop {}", recorder.stats(), tap.dropped());
        }
    }
    let stats = recorder.stats();
    drop(tap);
    session.close();
    if let Some(cast) = cast.as_mut() {
        cast.close();
    }
    recorder.stop();
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(text) => {
                println!("{text}");
                if text.contains("Finished") || text.contains("Failed") {
                    break;
                }
            }
            Err(_) => {
                println!("no Finished within 5 s");
                break;
            }
        }
    }
    println!("{stats:?}");
    let times = times.lock().unwrap();
    let histogram = |deltas: Vec<f64>| {
        let mut counts = std::collections::BTreeMap::<i64, u32>::new();
        for d in deltas {
            *counts.entry(d.round() as i64).or_default() += 1;
        }
        counts
            .iter()
            .map(|(ms, n)| format!("{ms}:{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let ms = |a: Instant, b: Instant| b.duration_since(a).as_secs_f64() * 1000.0;
    println!("{} frames", times.len());
    println!(
        "arrival deltas (ms:count): {}",
        histogram(times.windows(2).map(|w| ms(w[0].0, w[1].0)).collect())
    );
    println!(
        "capture deltas (ms:count): {}",
        histogram(times.windows(2).map(|w| ms(w[0].1, w[1].1)).collect())
    );
    println!(
        "arrival - capture (ms:count): {}",
        histogram(times.iter().map(|(a, c)| ms(*c, *a)).collect())
    );
    println!("{}", path.display());
}
