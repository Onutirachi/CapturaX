//! Records a screen or a window through a `ScreenSession` (task T036, research R7), to check by
//! hand on Windows:
//!
//! ```sh
//! cargo run --release -p capturax-record --example screen_record -- <folder> <encoder> <seconds> screen [<model>]
//! cargo run --release -p capturax-record --example screen_record -- <folder> <encoder> <seconds> window <title part> [title-bar]
//! ```
//!
//! A screen (the first listed whose model contains `<model>`, else the first) or the first window
//! whose title contains `<title part>` (or `hwnd:<handle>`), at its native size and refresh rate, for `<seconds>` into
//! `<folder>` with `<encoder>` (`nvh264enc`, `x264enc`, …). Prints the session's events and the
//! feeder's counts; a window that closes stops the recording. The process is not DPI aware: on a
//! scaled screen a window's listed size is scaled too (the picture keeps its aspect in bars).

fn main() {
    #[cfg(windows)]
    run();
}

#[cfg(windows)]
struct Stderr;

#[cfg(windows)]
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

#[cfg(windows)]
fn run() {
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use capturax_record::encoders::{Codec, Encoder, Vendor};
    use capturax_record::pipeline::{InputMemory, Plan, RecordEvent, Recorder};
    use capture::{ScreenEvent, ScreenSession, ScreenSource};
    use platform::capture as listing;

    let _ = log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Info));
    // As the app: 1 ms timers, else the capture comes in bursts every 15.6 ms.
    let _timers = platform::precise_timers();
    gst::init().unwrap();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "<folder> <encoder> <seconds> screen [<model>] | window <title part> [title-bar]";
    let [folder, encoder, seconds, kind, rest @ ..] = args.as_slice() else {
        panic!("usage: {usage}");
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let element: &'static str = Box::leak(encoder.clone().into_boxed_str());
    let seconds: f64 = seconds.parse().unwrap();
    let even = |n: u32| n & !1;

    let (source, width, height, fps, name) = match kind.as_str() {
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
        path: folder.join(&file),
        width,
        height,
        fps,
        input_format: capture::PixelFormat::Nv12,
        input_memory: InputMemory::D3d12,
        input_range: capture::Range::Limited,
        encoder: Encoder {
            codec,
            element,
            vendor: Vendor::Software,
        },
        bitrate_kbps: capturax_record::bitrate::auto_bitrate_kbps(codec, height, fps),
        sources: Vec::new(),
    };
    let path = plan.path.clone();
    let (sender, events) = mpsc::channel::<String>();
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
