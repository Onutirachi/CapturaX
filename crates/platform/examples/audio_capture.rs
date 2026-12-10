//! Capture-only input check for the recording (spec 20261126-171330-recording, research R2, R12):
//! opens `capturax_platform::audio::Capture` on an input and prints its events, the delivered
//! rate each second, how far the packets' capture times stray from the frames counted at the
//! format's rate, and how long the close takes to report `Closed`.
//!
//! `cargo run -p capturax-platform --example audio_capture -- <input id> [--seconds <n>]`
//!
//! Ids as `audio_endpoints` prints them. `--seconds`: how long to capture (default 10).

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capturax_platform::audio::{Capture, CaptureEvent, CaptureSamples, CaptureTarget, Format};

/// What the capture delivered so far.
#[derive(Default)]
struct Counts {
    frames: u64,
    packets: u64,
    format: Option<Format>,
    /// The first packet's capture time.
    first: Option<Instant>,
    /// The capture time minus the time the frames before it last at the rate, in ms: least, most.
    stray: Option<(f64, f64)>,
    /// A packet's capture time earlier than the one before it.
    backwards: u64,
    last: Option<Instant>,
    /// Most `captured` behind the call's own time, in ms.
    age_ms: f64,
}

#[derive(Default)]
struct Counter(Mutex<Counts>);

impl CaptureSamples for Counter {
    fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant) {
        let now = Instant::now();
        let mut counts = self.0.lock().unwrap();
        assert_eq!(part, 0);
        if counts.format.is_some_and(|f| f != format) {
            println!("format changed: {format}");
            *counts = Counts::default();
        }
        counts.format = Some(format);
        let first = *counts.first.get_or_insert(captured);
        let expected = counts.frames as f64 / f64::from(format.rate);
        let stray = (captured.saturating_duration_since(first).as_secs_f64() - expected) * 1000.0;
        counts.stray = Some(
            counts
                .stray
                .map_or((stray, stray), |(lo, hi)| (lo.min(stray), hi.max(stray))),
        );
        if counts.last.is_some_and(|last| captured < last) {
            counts.backwards += 1;
        }
        counts.last = Some(captured);
        counts.age_ms = counts
            .age_ms
            .max(now.saturating_duration_since(captured).as_secs_f64() * 1000.0);
        counts.frames += (samples.len() / usize::from(format.channels)) as u64;
        counts.packets += 1;
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut input = None;
    let mut seconds = 10u64;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seconds" => seconds = args.next().and_then(|s| s.parse().ok()).expect("--seconds <n>"),
            _ => input = Some(arg),
        }
    }
    let input = input.expect("usage: audio_capture <input id> [--seconds <n>]");

    let counter = Arc::new(Counter::default());
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let opened_at = Instant::now();
    let mut capture = Capture::open(CaptureTarget::Input(input), counter.clone(), move |event| {
        let _ = sender.lock().unwrap().send((Instant::now(), event));
    });
    println!("open returned after {:?}", opened_at.elapsed());

    let mut before = 0u64;
    for second in 1..=seconds {
        let until = opened_at + Duration::from_secs(second);
        while let Ok((at, event)) = events.recv_timeout(until.saturating_duration_since(Instant::now())) {
            println!("{:>8.1} ms  {event:?}", (at - opened_at).as_secs_f64() * 1000.0);
        }
        let counts = counter.0.lock().unwrap();
        let (lo, hi) = counts.stray.unwrap_or_default();
        println!(
            "{second:>3} s  frames/s={:<6} packets={:<6} stray={lo:+.2}..{hi:+.2} ms  age<={:.1} ms  backwards={}",
            counts.frames - before,
            counts.packets,
            counts.age_ms,
            counts.backwards
        );
        before = counts.frames;
    }

    let closing = Instant::now();
    capture.close();
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok((at, CaptureEvent::Closed)) => {
                println!("Closed {:.1} ms after close", (at - closing).as_secs_f64() * 1000.0);
                break;
            }
            Ok((_, event)) => println!("{event:?}"),
            Err(_) => {
                println!("no Closed within 5 s");
                break;
            }
        }
    }
}
