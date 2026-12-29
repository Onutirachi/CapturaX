//! Plays a capture device with no window, as the app does, to check by hand a device the tests
//! cannot have (compatibility T022): its picture, a recording and a live's stream at once.
//!
//! ```sh
//! cargo run --release -p capturax-record --example device_record -- <folder> <seconds> <name> [<mode>]
//! ```
//!
//! The first listed device whose name contains `<name>`, in `<mode>` as the settings write it
//! (`1280x720@30`; without it, the mode the app would open). Prints the devices listed, what the
//! monitor and the session report with their times, and the frames; writes into `<folder>` the
//! preview's picture after 2 s (`preview.png`), the recording (`recording.mp4`) and the live's
//! bytes (`live.mp4`). An error ends the session, and the list goes on being watched.

use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use capturax_record::bitrate::{auto_bitrate_kbps, live_auto_kbps};
use capturax_record::encoders::{Codec, Encoder, Vendor};
use capturax_record::pipeline::{InputMemory, Output, Plan, RECORDING_AUDIO_KBPS, RecordEvent, Recorder, Tracks};
use capture::{Access, ColorChoice, ErrorContext, ModeChoice, Monitor, MonitorEvent, Session, SessionEvent};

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

fn main() {
    let _ = log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Info));
    let _timers = platform::precise_timers();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "<folder> <seconds> <name> [<mode>]";
    let [folder, seconds, name, rest @ ..] = args.as_slice() else {
        panic!("usage: {usage}");
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let seconds: f64 = seconds.parse().expect(usage);

    let started = Instant::now();
    let at = move || format!("{:>6} ms", started.elapsed().as_millis());
    let (sender, listed) = mpsc::channel();
    let sender = Mutex::new(sender);
    let current_format = |id: &str| {
        platform::camera_current_format(id).map(|format| capture::mode::Signal {
            width: format.width,
            height: format.height,
            fps: (10_000_000, format.interval_100ns),
        })
    };
    let _monitor = Monitor::start(current_format, move |event| match event {
        MonitorEvent::Listed(devices) => {
            let _ = sender.lock().unwrap().send(devices);
        }
        MonitorEvent::Added(device) => println!("{} added: {} ({})", at(), device.name, device.id),
        MonitorEvent::Removed(id) => println!("{} removed: {id}", at()),
    })
    .unwrap();
    let devices = listed.recv_timeout(Duration::from_secs(20)).expect("the device list");
    for device in &devices {
        println!("listed: {} ({}), {} modes", device.name, device.id, device.modes.len());
    }
    let device = devices
        .iter()
        .find(|d| d.name.contains(name.as_str()))
        .expect("a device with that name");
    let choice = match rest.first() {
        Some(text) => ModeChoice::parse(text).expect("a mode as 1280x720@30"),
        None => capture::mode::default_choice(device.signal, &device.modes),
    };
    let mode = capture::mode::resolve(&choice, &device.modes, device.signal).expect("a mode");
    println!(
        "{} opening {} in {} {}",
        at(),
        device.name,
        mode.text(),
        mode.format.name()
    );

    let (playing, format) = mpsc::channel();
    let playing = Mutex::new(playing);
    let frames = Arc::new(AtomicU32::new(0));
    let picture = folder.join("preview.png");
    let context = ErrorContext {
        windows: platform::IS_WINDOWS,
        access: Box::new(|| Access::Unknown),
        used_by_others: Box::new(platform::camera_used_by_others),
    };
    let opened = Instant::now();
    let session = Session::open(
        device,
        &mode,
        ColorChoice::default(),
        1,
        context,
        {
            let frames = Arc::clone(&frames);
            let saved = AtomicU32::new(0);
            move |frame| {
                frames.fetch_add(1, Ordering::Relaxed);
                if opened.elapsed() >= Duration::from_secs(2) && saved.swap(1, Ordering::Relaxed) == 0 {
                    std::fs::write(&picture, capture::still(&frame).png().unwrap()).unwrap();
                }
            }
        },
        move |event| {
            println!("{} session: {event:?}", at());
            let _ = playing.lock().unwrap().send(event);
        },
    );
    // The recording and the live need the format the device plays in, as in the app.
    let started = loop {
        match format.recv_timeout(Duration::from_secs(10)) {
            Ok(SessionEvent::Playing { format, matrix }) => break Some((format, matrix)),
            Ok(SessionEvent::Error(_)) | Err(_) => break None,
            Ok(_) => {}
        }
    };
    let Some((input_format, matrix)) = started else {
        // The list is still watched: a device that failed may leave or come back.
        std::thread::sleep(Duration::from_secs_f64(seconds));
        return;
    };

    let fps = mode.fps_f64().round() as u32;
    let plan = |output: Output, live: bool| Plan {
        output,
        tracks: if live { Tracks::MixOnly } else { Tracks::Separate },
        audio_kbps: RECORDING_AUDIO_KBPS,
        width: mode.width,
        height: mode.height,
        fps,
        input_size: None,
        input_format,
        input_memory: InputMemory::System,
        input_range: capture::Range::Limited,
        input_matrix: Some(matrix),
        encoder: Encoder::new(Codec::H264, "nvh264enc", Vendor::Nvidia),
        bitrate_kbps: if live {
            live_auto_kbps(mode.height, fps)
        } else {
            auto_bitrate_kbps(Codec::H264, mode.height, fps)
        },
        live,
        sources: Vec::new(),
    };
    let bytes = Mutex::new(std::fs::File::create(folder.join("live.mp4")).unwrap());
    let outputs = [
        ("recording", plan(Output::File(folder.join("recording.mp4")), false)),
        (
            "live",
            plan(
                Output::Stream {
                    on_bytes: Arc::new(move |chunk| bytes.lock().unwrap().write_all(chunk).unwrap()),
                },
                true,
            ),
        ),
    ];
    let mut running = Vec::new();
    for (label, plan) in outputs {
        let (ended, end) = mpsc::channel();
        let ended = Mutex::new(ended);
        let recorder = Recorder::start(plan, move |event| {
            if !matches!(event, RecordEvent::Size(_)) {
                println!("{} {label}: {event:?}", at());
            }
            if matches!(event, RecordEvent::Finished | RecordEvent::Failed(_)) {
                let _ = ended.lock().unwrap().send(());
            }
        })
        .unwrap();
        let input = recorder.video();
        let tap = session.tap(2, move |buffer, captured| input.push(buffer, captured));
        running.push((label, recorder, tap, end));
    }

    std::thread::sleep(Duration::from_secs_f64(seconds));
    let count = frames.load(Ordering::Relaxed);
    println!(
        "{} preview: {count} frames, {:.1} a second",
        at(),
        f64::from(count) / opened.elapsed().as_secs_f64()
    );
    for (label, recorder, tap, end) in running {
        println!("{label}: {:?}, tap dropped {}", recorder.stats(), tap.dropped());
        drop(tap);
        recorder.stop();
        if end.recv_timeout(Duration::from_secs(5)).is_err() {
            println!("{label}: no end within 5 s");
        }
    }
    session.close();
}
