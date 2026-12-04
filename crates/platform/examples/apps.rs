//! Prints the apps the watcher reports for ten seconds, or the seconds given (recording T046): key, state, name and
//! icon size. Play or pause a sound meanwhile to see the states change.

use std::time::{Duration, Instant};

use capturax_platform::apps::{AppWatcher, app_icon};

fn main() {
    let started = Instant::now();
    let _watcher = AppWatcher::start(move |apps| {
        println!("--- {:.1} s, {} apps", started.elapsed().as_secs_f32(), apps.len());
        for app in apps {
            let icon = app.icon.map(|icon| format!("{}x{}", icon.width, icon.height));
            println!(
                "{:<28} {:<8} {:<32} {}",
                app.key,
                format!("{:?}", app.state),
                app.name,
                icon.unwrap_or("-".into())
            );
        }
    });
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    std::thread::sleep(Duration::from_secs(seconds));
    for key in ["chrome", "msedge", "notepad", "nothing-here"] {
        println!("app_icon({key}): {:?}", app_icon(key));
    }
}
