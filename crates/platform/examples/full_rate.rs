//! The full-rate capture alone (spec 20261210-141616-direct-link FR-043, research R21), to check
//! by hand on Windows with a moving picture on the screen (testufo.com):
//!
//! ```sh
//! cargo run -p capturax-platform --example full_rate -- screen 27G2G4 144 10
//! cargo run -p capturax-platform --example full_rate -- window "TestUFO" 144 10
//! cargo run -p capturax-platform --example full_rate -- window "TestUFO" 144 10 title-bar
//! cargo run -p capturax-platform --example full_rate -- window "TestUFO" 144 10 no-interval
//! ```
//!
//! Captures the screen with that model (or the window whose title holds the text) for a `fps`
//! output for the given seconds, and prints the pictures each second (Windows sends one only when
//! the picture changed: on a 144 Hz screen with the UFOs moving, about 144) and their sizes.
//! `no-interval` leaves `MinUpdateInterval` out, as before Windows 11 24H2 (source fixes FR-010).

fn main() {
    #[cfg(windows)]
    run();
}

#[cfg(windows)]
fn run() {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use capturax_platform::capture::{self, GpuCapture, GpuDevice, GpuTarget};

    // SAFETY: no preconditions; the app is per-monitor aware too (winit), so sizes match it.
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (kind, name) = (
        args.first().map_or("screen", String::as_str),
        args.get(1).cloned().unwrap_or_default(),
    );
    let fps: u32 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(144);
    let seconds: u64 = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(10);
    let has = |option: &str| args.iter().skip(4).any(|a| a == option);
    let title_bar = has("title-bar");
    let interval = !has("no-interval");
    let target = if kind == "window" {
        let window = capture::windows()
            .into_iter()
            .find(|w| w.title.contains(&name))
            .expect("no window with that title");
        println!(
            "window {:?} ({}) {}x{}",
            window.title, window.app, window.width, window.height
        );
        GpuTarget::Window {
            handle: window.handle,
            title_bar,
        }
    } else {
        let screen = capture::screens()
            .into_iter()
            .find(|s| s.model.contains(&name))
            .expect("no screen with that model");
        println!(
            "screen {:?} {}x{} {} Hz",
            screen.model, screen.width, screen.height, screen.refresh_hz
        );
        GpuTarget::Monitor { handle: screen.handle }
    };
    println!("full rate (MinUpdateInterval): {}", GpuCapture::full_rate());

    #[derive(Default)]
    struct Seen {
        count: u32,
        sizes: Vec<(u32, u32)>,
        late_ms: f64,
    }
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let sink = Arc::clone(&seen);
    let capture = GpuCapture::start(
        GpuDevice::new(None).expect("no device"),
        target,
        interval.then_some(fps),
        move |_buffer, size, arrived| {
            let mut seen = sink.lock().unwrap();
            seen.count += 1;
            seen.late_ms += arrived.elapsed().as_secs_f64() * 1000.0;
            if seen.sizes.last() != Some(&size) {
                seen.sizes.push(size);
            }
        },
        || println!("closed"),
    )
    .expect("cannot start");
    let started = Instant::now();
    let mut counts = Vec::new();
    for second in 1..=seconds {
        std::thread::sleep((started + Duration::from_secs(second)).saturating_duration_since(Instant::now()));
        let mut seen = seen.lock().unwrap();
        let late = if seen.count > 0 {
            seen.late_ms / f64::from(seen.count)
        } else {
            0.0
        };
        println!(
            "{second:>3} s: {:>4} pictures, {late:.2} ms after composition, sizes {:?}",
            seen.count, seen.sizes
        );
        counts.push(seen.count);
        *seen = Seen {
            sizes: seen.sizes.last().copied().into_iter().collect(),
            ..Seen::default()
        };
    }
    drop(capture);
    // The first second includes the start.
    let steady = &counts[1.min(counts.len())..];
    let mean = f64::from(steady.iter().sum::<u32>()) / steady.len().max(1) as f64;
    println!("mean after the first second: {mean:.1} pictures/s");
}
