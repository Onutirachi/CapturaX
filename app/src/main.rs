//! CapturaX: watch and hear capture cards with the lowest possible latency.

mod app;
mod cli;
mod core;
mod features;
mod icon;
mod log;
mod panels;
mod present_log;
mod render;
mod services;
mod shadows;
mod stats;
mod ui;

use std::time::{Duration, Instant};

use slint::Global;
use winit::event_loop::EventLoop;

use crate::features::appearance;
use crate::features::appearance::logic::i18n;
use crate::features::notices::logic as notices;

fn main() {
    std::process::exit(run());
}

/// The startup sequence (plan): command line, settings and log, UI, window and video thread.
fn run() -> i32 {
    let process_start = Instant::now();
    let options = match cli::parse(std::env::args_os()) {
        Ok(options) => options,
        Err(exit) => {
            if exit.info {
                print!("{}", exit.message);
            } else {
                eprint!("{}", exit.message);
            }
            return exit.code;
        }
    };
    if options.list_devices {
        return list_devices();
    }

    // Plan step 2: where settings and log are kept (FR-026–FR-028), then the settings (FR-030).
    let location = settings_location();
    if let Err(err) = log::Logger::new(location.folder(), ::log::LevelFilter::Info).install() {
        eprintln!("log: {err}");
    }
    log::log_panics();
    ::log::info!(
        "CapturaX {} starting, settings: {:?}",
        env!("CARGO_PKG_VERSION"),
        location.kind
    );
    let mut notices = Vec::new();
    match &location.kind {
        settings::LocationKind::AppFolder(_) => {}
        settings::LocationKind::UserFolder(folder) => notices.push(notices::settings_fallback(folder)),
        settings::LocationKind::Memory => notices.push(notices::settings_not_kept()),
    }
    // Where changes are saved: nowhere once the file could not be read (source fixes FR-005).
    let mut save_to = location.file();
    // One instance per settings location (FR-013), claimed before the settings are read (source fixes
    // FR-005, FR-007): a later start hands over and exits before it writes anything. In memory the name
    // comes from the app folder's file.
    let instance_file = location
        .file()
        .unwrap_or_else(|| platform::app_folder().join(settings::FILE_NAME));
    let instance = match platform::claim_or_show(&platform::instance_name(&instance_file), platform::ANSWER_WAIT) {
        Ok(platform::Start::First(listener)) => Some(listener),
        Ok(platform::Start::Shown(answer)) => {
            handed_over(answer, || {
                let table = location.load_path().map(|path| settings::file::peek(&path));
                language(&options, &table.unwrap_or_default())
            });
            ::log::logger().flush();
            return 0;
        }
        Ok(platform::Start::NoAnswer) => {
            ::log::warn!("another start has the name and does not answer; not opening a second one");
            ::log::logger().flush();
            return 0;
        }
        Err(err) => {
            ::log::warn!("single instance: cannot claim the channel, starting anyway: {err}");
            None
        }
    };
    if let Some(path) = &location.read_from {
        ::log::info!("settings read from {}", path.display());
    }
    let (table, write_now) = match location.load() {
        Some(settings::LoadOutcome::Loaded(table)) => (table, false),
        Some(settings::LoadOutcome::NoFile) => (Default::default(), true),
        Some(settings::LoadOutcome::Damaged { kept_as }) => {
            notices.push(notices::settings_damaged(&kept_as));
            (Default::default(), true)
        }
        Some(settings::LoadOutcome::Unreadable) => {
            notices.push(notices::settings_held());
            save_to = None;
            (Default::default(), false)
        }
        None => (Default::default(), false),
    };
    let language = language(&options, &table);
    ::log::info!("language {language}");
    // No other instance saves in this folder now: the temporary files of interrupted saves can go
    // (contracts/settings-file.md rule 6).
    if let Some(folder) = location.folder() {
        let removed = settings::file::remove_temps(folder);
        if removed > 0 {
            ::log::info!("removed {removed} temporary files of interrupted saves");
        }
    }
    let store = settings::Store::new(table, save_to, &i18n::codes());
    if write_now {
        store.save_soon();
    }
    follow_autostart();
    // After the instance claim: no other instance on these settings is copying there.
    features::recording::io::clean_parts(&store.get().recording.folder);
    log_cards();
    // The PC's sleeps count from the first call.
    platform::suspended();
    // After the instance claim: a second start must not empty the running one's log.
    if let Some(path) = &options.present_log
        && let Err(err) = present_log::start(path)
    {
        let message = format!("present log {}: {err}", path.display());
        ::log::error!("{message}");
        eprintln!("{message}");
        ::log::logger().flush();
        return cli::EXIT_USAGE;
    }

    let code = match start(options, process_start, store, instance, language, notices) {
        Ok(code) => code,
        Err(err) => {
            ::log::error!("{err:#}");
            eprintln!("{err:#}");
            1
        }
    };
    // Both clipboards were dropped with the app: what they hold is handed over (source fixes FR-022).
    platform::finish_clipboards(Duration::from_secs(1));
    render::flush_stats(Duration::from_secs(1));
    ::log::logger().flush();
    code
}

/// The language for this start (FR-022): `--lang` (never saved), else the one saved in `table`;
/// automatic follows the system.
fn language(options: &cli::StartupOptions, table: &settings::Table) -> &'static str {
    let saved = settings::Settings::read(table, &i18n::codes()).general.language;
    i18n::resolve(
        options.lang.as_deref().unwrap_or(i18n::setting(&saved)),
        appearance::io::system_locale().as_deref(),
    )
}

/// Resolves the settings location (data-model.md "Settings location"): the per-user folder is
/// probed, and so created, only when the app folder is not writable.
fn settings_location() -> settings::Location {
    let app_folder = platform::app_folder();
    let app_writable = platform::is_writable(&app_folder);
    let user_folder = if app_writable {
        None
    } else {
        platform::user_config_folder()
    };
    let user_writable = user_folder.as_deref().is_some_and(platform::is_writable);
    let times = settings::FileTimes {
        app: file_time(&app_folder),
        user: user_folder.as_deref().and_then(file_time),
    };
    settings::location::resolve(&app_folder, app_writable, user_folder.as_deref(), user_writable, times)
}

/// When the settings file in `folder` was last changed, if it exists: also while another program
/// holds it, when it cannot be opened.
fn file_time(folder: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(folder.join(settings::FILE_NAME))
        .and_then(|meta| meta.modified())
        .ok()
}

/// Every graphics card in the log (compatibility FR-004), on a thread of its own: listing them
/// asks the drivers, and the window does not wait for that.
fn log_cards() {
    if !platform::IS_WINDOWS {
        return;
    }
    let listing = std::thread::Builder::new().name("cards".into()).spawn(|| {
        let cards = platform::cards();
        if cards.is_empty() {
            ::log::info!("graphics cards: none");
        }
        for card in cards {
            ::log::info!(
                "graphics card {:#x}: {} (maker {:#06x})",
                card.luid,
                card.name,
                card.vendor
            );
        }
    });
    if let Err(err) = listing {
        ::log::warn!("graphics cards: cannot be listed: {err}");
    }
}

/// With Start with the system on, points the entry to this executable when it starts another one,
/// so a moved portable folder keeps starting (FR-014b). An entry turned off in the system's own
/// tools is left as it is.
fn follow_autostart() {
    use platform::autostart;
    if !autostart::state() {
        return;
    }
    let exe = match autostart::executable() {
        Ok(exe) => exe,
        Err(err) => {
            ::log::warn!("start with the system: {err}");
            return;
        }
    };
    if autostart::target().as_deref() == Some(exe.as_path()) {
        return;
    }
    match autostart::set(true, &exe) {
        Ok(()) => ::log::info!("start with the system: entry now points to {}", exe.display()),
        Err(err) => ::log::warn!("start with the system: {err}"),
    }
}

/// A second start: the running instance showed its window (contracts/single-instance.md).
fn handed_over(answer: platform::Answer, language: impl FnOnce() -> &'static str) {
    match answer {
        platform::Answer::Raised => ::log::info!("already running: its window was brought to the front"),
        platform::Answer::ShownNotRaised => {
            ::log::info!("already running: its window was shown but could not come to the front");
            show_already_open(language());
        }
    }
}

/// The system message `already-open`, its text read from `Texts` (research R7).
fn show_already_open(language: &str) {
    match ui::Ui::new(language) {
        Ok(ui) => {
            let texts = ui::Texts::get(&ui.app);
            platform::show_system_message(
                platform::MessageKind::Warning,
                &texts.get_app_name(),
                &texts.get_already_open(),
            );
        }
        Err(err) => ::log::warn!("already-open message: {err:#}"),
    }
}

fn start(
    options: cli::StartupOptions,
    process_start: Instant,
    store: settings::Store,
    instance: Option<platform::Listener>,
    language: &'static str,
    notices: Vec<notices::Notice>,
) -> anyhow::Result<i32> {
    let ui = ui::Ui::new(language)?;
    let event_loop = EventLoop::<core::Msg>::with_user_event().build()?;
    // Before any window: on Windows it sets the app id the toasts are shown under (research R15).
    // A system notification's button reaches the main loop with the notice's tag.
    let icon = icon::at_least(64);
    let proxy = core::Proxy::new(event_loop.create_proxy());
    platform::init_notifications(
        platform::NoticeIcon {
            size: icon.size,
            rgba: icon.rgba,
        },
        move |tag| {
            let _ = proxy.send_event(features::notices::Event::Action { tag, system: true });
        },
    );
    // The listener thread hands `show` to the main loop and answers whether the platform lets the
    // window come to the front.
    let instance = instance.and_then(|listener| {
        let proxy = core::Proxy::new(event_loop.create_proxy());
        listener
            .serve(move || {
                let _ = proxy.send_event(core::Shell::ShowWindow);
                platform::can_raise_window()
            })
            .inspect_err(|err| ::log::warn!("single instance: cannot listen: {err}"))
            .ok()
    });
    let mut app = app::App::new(
        options,
        process_start,
        store,
        ui,
        core::Proxy::new(event_loop.create_proxy()),
        instance,
    );
    for notice in notices {
        app.notify(notice);
    }
    ::log::debug!("options: {:?}", app.options());
    app.clean_router();
    if !app.options().audio() {
        ::log::info!("preview audio off for this start");
    }
    event_loop.run_app(&mut app)?;
    if app.exit_code == app::EXIT_NO_RENDERER {
        let (title, text) = app.renderer_unavailable();
        platform::show_system_message(platform::MessageKind::Error, &title, &text);
    }
    Ok(app.exit_code)
}

/// `--list-devices` (contracts/cli.md): every device with its id, the automatic modes it shows and
/// what they open, and its modes; exit 69 when GStreamer cannot start. Then the audio devices and
/// each device's audio input (preview audio contracts/cli.md).
fn list_devices() -> i32 {
    let (sender, receiver) = std::sync::mpsc::channel();
    let sender = std::sync::Mutex::new(sender);
    let monitor = capture::Monitor::start(features::preview::io::current_format, move |event| {
        if let capture::MonitorEvent::Listed(devices) = event
            && let Ok(sender) = sender.lock()
        {
            let _ = sender.send(devices);
        }
    });
    let mut monitor = match monitor {
        Ok(monitor) => monitor,
        Err(err) => {
            eprintln!("devices unavailable: {err}");
            return app::EXIT_NO_TEST_VIDEO;
        }
    };
    let devices = receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap_or_default();
    monitor.stop();
    if devices.is_empty() {
        println!("No capture device found.");
    }
    for device in &devices {
        println!("{}", device.name);
        println!("  id: {}", device.id);
        let automatic = capture::mode::shown_automatic(&device.modes, device.signal);
        // Aligned columns; the settings text first, so a line can be copied into the settings
        // file (contracts/cli.md).
        let width = device.modes.iter().map(|m| m.text().len()).max().unwrap_or(0);
        let choices = automatic.iter().map(|(c, _)| c.to_string().len()).max().unwrap_or(0);
        println!("  automatic:");
        for (choice, mode) in &automatic {
            let choice = choice.to_string();
            println!("    {choice:<choices$} -> {}", mode_line(mode, width));
        }
        println!("  modes:");
        for mode in &device.modes {
            println!("    {}", mode_line(mode, width));
        }
    }
    list_audio(&devices);
    0
}

/// The audio part of `--list-devices` (preview audio contracts/cli.md): the audio inputs and
/// outputs with id, link and format, the system default output marked, then each video device's
/// link and the input pairing gives it (research R5). Audio that cannot be listed is said on
/// stderr and does not change the exit code.
fn list_audio(devices: &[capture::Device]) {
    use platform::audio::{AudioEvent, Monitor};

    let (sender, receiver) = std::sync::mpsc::channel();
    let sender = std::sync::Mutex::new(sender);
    let monitor = Monitor::start(move |event| {
        let listed = match event {
            AudioEvent::Listed {
                inputs,
                outputs,
                default_output,
            } => Some((inputs, outputs, default_output)),
            AudioEvent::Connected(false) => None,
            _ => return,
        };
        if let Ok(sender) = sender.lock() {
            let _ = sender.send(listed);
        }
    });
    let monitor = match monitor {
        Ok(monitor) => monitor,
        Err(err) => {
            eprintln!("audio devices unavailable: {err}");
            return;
        }
    };
    let listed = receiver.recv_timeout(std::time::Duration::from_secs(10));
    drop(monitor);
    let (inputs, outputs, default_output) = match listed {
        Ok(Some(listed)) => listed,
        Ok(None) => {
            eprintln!("audio devices unavailable: PipeWire is not running");
            return;
        }
        Err(_) => {
            eprintln!("audio devices unavailable: the system did not answer");
            return;
        }
    };

    println!();
    println!("Audio inputs:");
    print_endpoints(&inputs, None);
    println!("Audio outputs:");
    print_endpoints(&outputs, default_output.as_deref());

    if devices.is_empty() {
        return;
    }
    // Pairing reads the system's names: a numbered name's " (2)" would be taken for a device part.
    let candidates: Vec<_> = inputs
        .iter()
        .map(|input| ::audio::pairing::Endpoint {
            id: input.id.clone(),
            name: input.base_name.clone(),
            link: input.link.clone(),
        })
        .collect();
    println!("Pairing:");
    for device in devices {
        let video = ::audio::pairing::VideoKey {
            link: platform::audio::video_link(&device.id),
            name: device.base_name.clone(),
        };
        let paired =
            ::audio::pairing::pair(&video, &candidates).and_then(|id| inputs.iter().find(|input| input.id == id));
        println!("  {}", device.name);
        println!("    link: {}", video.link.as_deref().unwrap_or("none"));
        match paired {
            Some(input) => println!("    audio: {} ({})", input.name, input.id),
            None => println!("    audio: none"),
        }
    }
}

/// One audio flow's endpoints, the one with the id `default` marked.
fn print_endpoints(endpoints: &[platform::audio::Endpoint], default: Option<&str>) {
    if endpoints.is_empty() {
        println!("  none");
    }
    for endpoint in endpoints {
        let mark = if default == Some(endpoint.id.as_str()) {
            " [default]"
        } else {
            ""
        };
        println!("  {}{mark}", endpoint.name);
        println!("    id: {}", endpoint.id);
        println!("    link: {}", endpoint.link.as_deref().unwrap_or("none"));
        match endpoint.format {
            Some(format) => println!("    format: {format}"),
            None => println!("    format: unknown"),
        }
    }
}

/// `1920x1080@60   NV12  [Full HD] [16:9]`, the settings text padded to `width`.
fn mode_line(mode: &capture::Mode, width: usize) -> String {
    let tags = mode.tags();
    format!(
        "{:<width$}  {:<4}  [{}] [{}]",
        mode.text(),
        mode.format.name(),
        tags.name.unwrap_or("Custom"),
        tags.aspect
    )
}
