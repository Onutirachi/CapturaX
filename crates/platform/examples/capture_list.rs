//! The screens and windows a recording can capture (spec 20261126-171330-recording, research R7),
//! to check by hand on Windows:
//!
//! ```sh
//! cargo run -p capturax-platform --example capture_list                 # prints both lists
//! cargo run -p capturax-platform --example capture_list -- icons.png    # and a sheet of the icons
//! ```

use capturax_platform::capture;

fn main() {
    #[cfg(windows)]
    // SAFETY: no preconditions; the app is per-monitor aware too (winit), so sizes match it.
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let started = std::time::Instant::now();
    let screens = capture::screens();
    let screens_took = started.elapsed();
    for screen in &screens {
        println!(
            "screen {:?} at ({}, {}) {}x{} {} Hz handle {:#x}\n       {}",
            screen.model,
            screen.left,
            screen.top,
            screen.width,
            screen.height,
            screen.refresh_hz,
            screen.handle,
            screen.path
        );
    }
    let started = std::time::Instant::now();
    let windows = capture::windows();
    let windows_took = started.elapsed();
    for window in &windows {
        println!(
            "window {:#x} [{}] {:?} {}x{}{} icon {:?} state {:?}",
            window.handle,
            window.app,
            window.title,
            window.width,
            window.height,
            if window.minimized { " minimized" } else { "" },
            window.icon,
            capture::window_state(window.handle)
        );
    }
    println!(
        "{} screens in {screens_took:?}, {} windows in {windows_took:?}; gone window: {:?}",
        screens.len(),
        windows.len(),
        capture::window_state(0)
    );
    if let Some(path) = std::env::args().nth(1) {
        save_sheet(&windows, &path);
    }
}

/// The icons side by side over a checkerboard, so their alpha shows.
fn save_sheet(windows: &[capture::Window], path: &str) {
    use resvg::tiny_skia::{IntSize, Pixmap};
    const CELL: u32 = 40;
    let count = windows.len().max(1) as u32;
    let mut sheet = vec![0u8; (CELL * count * CELL * 4) as usize];
    let width = CELL * count;
    for y in 0..CELL {
        for x in 0..width {
            let gray = if (x / 8 + y / 8) % 2 == 0 { 200 } else { 120 };
            let at = ((y * width + x) * 4) as usize;
            sheet[at..at + 4].copy_from_slice(&[gray, gray, gray, 255]);
        }
    }
    for (i, icon) in windows
        .iter()
        .enumerate()
        .filter_map(|(i, w)| Some((i as u32, w.icon.as_ref()?)))
    {
        for y in 0..icon.height {
            for x in 0..icon.width {
                let from = ((y * icon.width + x) * 4) as usize;
                let to = (((y + 4) * width + i * CELL + x + 4) * 4) as usize;
                let alpha = u32::from(icon.pixels[from + 3]);
                for c in 0..3 {
                    let over = u32::from(icon.pixels[from + c]) * alpha + u32::from(sheet[to + c]) * (255 - alpha);
                    sheet[to + c] = (over / 255) as u8;
                }
            }
        }
    }
    let pixmap = Pixmap::from_vec(sheet, IntSize::from_wh(width, CELL).unwrap()).unwrap();
    pixmap.save_png(path).unwrap();
    println!("icons saved to {path}");
}
