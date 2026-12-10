//! Preview images of every screen and window (spec 20261126-171330-recording, research R21), to
//! check by hand on Windows:
//!
//! ```sh
//! cargo run -p capturax-platform --example thumbnails -- <folder>
//! ```
//!
//! Asks for every screen's and window's image for 5 s, prints when each image comes (the first
//! within 1 s, SC-008, then about every 2 s), then stops (an empty list) and checks that nothing
//! comes for 3 s more. The last image of each item is saved in the folder.

fn main() {
    #[cfg(windows)]
    run();
}

#[cfg(windows)]
fn run() {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use capturax_platform::capture::{self, Rgba, Thumbnail, Thumbnails};

    // SAFETY: no preconditions; the app is per-monitor aware too (winit), so sizes match it.
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let folder = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "thumbnails".into()));
    std::fs::create_dir_all(&folder).unwrap();

    let mut names = HashMap::new();
    for screen in capture::screens() {
        let name = format!("screen {} {}", screen.model, screen.handle);
        names.insert(Thumbnail::Screen(screen.path), name);
    }
    for window in capture::windows() {
        let state = if window.minimized { " (minimized)" } else { "" };
        names.insert(
            Thumbnail::Window(window.handle),
            format!("window {}{state}: {}", window.app, window.title),
        );
    }
    let items: Vec<Thumbnail> = names.keys().cloned().collect();

    let started = Instant::now();
    type Images = HashMap<Thumbnail, (Rgba, Vec<Duration>)>;
    let images: Arc<Mutex<Images>> = Arc::default();
    let sink = Arc::clone(&images);
    let thumbnails = Thumbnails::start(move |item, image| {
        let mut images = sink.lock().unwrap();
        let entry = images.entry(item).or_insert_with(|| (image.clone(), Vec::new()));
        entry.0 = image;
        entry.1.push(started.elapsed());
    });
    thumbnails.set(items.clone());
    std::thread::sleep(Duration::from_secs(5));
    thumbnails.set(Vec::new());
    let stopped = started.elapsed();
    std::thread::sleep(Duration::from_millis(600));
    let settled = images
        .lock()
        .unwrap()
        .values()
        .map(|(_, times)| times.len())
        .sum::<usize>();
    std::thread::sleep(Duration::from_secs(3));

    let images = images.lock().unwrap();
    let after = images.values().map(|(_, times)| times.len()).sum::<usize>() - settled;
    for (index, item) in items.iter().enumerate() {
        let name = &names[item];
        match images.get(item) {
            Some((image, times)) => {
                let file = folder.join(format!("{index:02}.png"));
                save(image, &file);
                println!(
                    "{index:02} {name}\n   {}x{} at {times:.0?} -> {}",
                    image.width,
                    image.height,
                    file.display()
                );
            }
            None => println!("{index:02} {name}\n   no image"),
        }
    }
    let late = images
        .values()
        .filter(|(_, times)| times[0] > Duration::from_secs(1))
        .count();
    println!(
        "{} of {} items gave an image, {late} after 1 s; stopped at {stopped:.0?}, {after} images in the 3 s after",
        images.len(),
        items.len()
    );
}

#[cfg(windows)]
fn save(image: &capturax_platform::capture::Rgba, path: &std::path::Path) {
    use resvg::tiny_skia::{IntSize, Pixmap};
    let size = IntSize::from_wh(image.width, image.height).unwrap();
    Pixmap::from_vec(image.pixels.clone(), size)
        .unwrap()
        .save_png(path)
        .unwrap();
}
