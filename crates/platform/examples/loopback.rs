//! System and app capture check (spec 20261126-171330-recording, research R10, T049): opens
//! `capturax_platform::audio::Capture` on System or one app and prints its events with the time
//! since the open, then each second every part's frames, peak and how old its capture times are
//! when delivered (a QPC position the stream does not give shows as about 0 ms).
//!
//! `cargo run -p capturax-platform --example loopback -- system [--exclude <key>,<key>] [--seconds <n>]`
//! `cargo run -p capturax-platform --example loopback -- app <key> [--seconds <n>]`
//!
//! Prints when each part's first sound was captured. `--wav <folder>`: also writes each part's samples to `<folder>/part-<n>.wav` (32-bit float).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capturax_platform::audio::{Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format};

#[derive(Default)]
struct Part {
    format: Option<Format>,
    frames: u64,
    second_frames: u64,
    peak: f32,
    /// Most and least `now − captured` this second, in ms.
    age: Option<(f64, f64)>,
    samples: Vec<f32>,
    heard: bool,
}

struct Parts {
    parts: Mutex<BTreeMap<u64, Part>>,
    keep: bool,
    start: Instant,
}

impl CaptureSamples for Parts {
    fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant) {
        let age = Instant::now().saturating_duration_since(captured).as_secs_f64() * 1000.0;
        let mut parts = self.parts.lock().unwrap();
        let entry = parts.entry(part).or_default();
        entry.format = Some(format);
        let frames = (samples.len() / usize::from(format.channels)) as u64;
        entry.frames += frames;
        entry.second_frames += frames;
        entry.peak = samples.iter().fold(entry.peak, |peak, s| peak.max(s.abs()));
        if !entry.heard && entry.peak > 0.0 {
            entry.heard = true;
            let at = captured.saturating_duration_since(self.start).as_secs_f64() * 1000.0;
            println!("{at:8.1} ms  part {part}: first sound (capture time)");
        }
        entry.age = Some(entry.age.map_or((age, age), |(lo, hi)| (lo.min(age), hi.max(age))));
        if self.keep {
            entry.samples.extend_from_slice(samples);
        }
    }
}

fn db(peak: f32) -> String {
    if peak <= 0.0 {
        "-inf".into()
    } else {
        format!("{:.1}", 20.0 * peak.log10())
    }
}

fn write_wav(path: &PathBuf, samples: &[f32], format: Format) -> std::io::Result<()> {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let data = (samples.len() * 4) as u32;
    let channels = format.channels;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&3u16.to_le_bytes())?;
    file.write_all(&channels.to_le_bytes())?;
    file.write_all(&format.rate.to_le_bytes())?;
    file.write_all(&(format.rate * u32::from(channels) * 4).to_le_bytes())?;
    file.write_all(&(channels * 4).to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data.to_le_bytes())?;
    for sample in samples {
        file.write_all(&sample.to_le_bytes())?;
    }
    Ok(())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut target = None;
    let mut exclude = Vec::new();
    let mut seconds = 10u64;
    let mut wav = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "system" => target = Some(None),
            "app" => target = Some(Some(args.next().expect("app <key>"))),
            "--exclude" => {
                exclude = args
                    .next()
                    .expect("--exclude <keys>")
                    .split(',')
                    .map(str::to_owned)
                    .collect();
            }
            "--seconds" => seconds = args.next().and_then(|s| s.parse().ok()).expect("--seconds <n>"),
            "--wav" => wav = Some(PathBuf::from(args.next().expect("--wav <folder>"))),
            other => panic!("unknown argument {other}"),
        }
    }
    let target = match target.expect("usage: loopback system|app <key> [...]") {
        None => CaptureTarget::System { exclude },
        Some(key) => CaptureTarget::App(key),
    };
    println!("target {target:?}");

    let start = Instant::now();
    let parts = Arc::new(Parts {
        parts: Mutex::new(BTreeMap::new()),
        keep: wav.is_some(),
        start,
    });
    let (sender, events) = std::sync::mpsc::channel();
    let sender = Mutex::new(sender);
    let mut capture = Capture::open(target, parts.clone(), move |event| {
        println!("{:8.1} ms  {event:?}", start.elapsed().as_secs_f64() * 1000.0);
        let _ = sender.lock().unwrap().send(event);
    });

    for second in 1..=seconds {
        std::thread::sleep(Duration::from_secs(1));
        let mut parts = parts.parts.lock().unwrap();
        for (id, part) in parts.iter_mut() {
            let (lo, hi) = part.age.unwrap_or((0.0, 0.0));
            println!(
                "[{second:3}s] part {id}: {} frames/s, peak {} dBFS, age {lo:.1}..{hi:.1} ms",
                part.second_frames,
                db(part.peak)
            );
            part.second_frames = 0;
            part.peak = 0.0;
            part.age = None;
        }
    }

    let closing = Instant::now();
    capture.close();
    while let Ok(event) = events.recv_timeout(Duration::from_secs(5)) {
        if event == CaptureEvent::Closed {
            println!("closed {:.1} ms after close", closing.elapsed().as_secs_f64() * 1000.0);
            break;
        }
    }

    if let Some(folder) = wav {
        std::fs::create_dir_all(&folder).unwrap();
        for (id, part) in parts.parts.lock().unwrap().iter() {
            if let Some(format) = part.format {
                let path = folder.join(format!("part-{id}.wav"));
                write_wav(&path, &part.samples, format).unwrap();
                println!("{} ({} frames, {format})", path.display(), part.frames);
            }
        }
    }
}
