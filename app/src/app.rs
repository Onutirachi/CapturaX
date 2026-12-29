//! The winit application (plan, startup and quit sequences): the window, the event loop on the main
//! thread, the Slint UI drawn there and handed to the video thread with the scene.

use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::Global;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::Key;
use winit::window::{Window, WindowId};

use crate::cli::StartupOptions;
use crate::core::router::Router;
use crate::core::{Msg, Proxy, Shell, route};
use crate::features;
use crate::features::appearance;
use crate::features::appearance::logic::theme::SystemTheme;
use crate::features::hotkeys;
use crate::features::notices::logic::Notice;
use crate::features::preview;
use crate::features::recording::logic as recording;
use crate::features::window::{self, logic::Action, logic::Showing};
use crate::features::{backdrop, bubbles, preview_audio, view};
use crate::present_log::{self, Event as LogEvent};
use crate::render::{Inbox, Presentation, VideoThread};
use crate::services::screens::Consumer as ScreenConsumer;
use crate::ui::{Record, Stream, Texts, Ui};
use platform::tray;

/// Exit code when no renderer could start (contracts/cli.md).
pub const EXIT_NO_RENDERER: i32 = 2;
/// Exit code when `--test-video` cannot play: GStreamer or `videotestsrc` is missing.
pub const EXIT_NO_TEST_VIDEO: i32 = 69;

pub struct App {
    options: StartupOptions,
    process_start: Instant,
    store: settings::Store,
    ui: Ui,
    window: Option<Arc<Window>>,
    video: Option<VideoThread>,
    /// The video thread's inbox, kept across windows: the source sends to it (research R11).
    inbox: Arc<Inbox>,
    /// A video thread was started: only the first one logs the time to its first present.
    video_started: bool,
    /// The capture sessions, shared by the preview, the recording and the live (recording research
    /// R1); lent to the executors through `features::Shared`.
    sources: crate::services::sources::Hub<crate::services::sources::Sessions>,
    /// The screen and window sessions, shared by the recording and the live (direct link T045).
    screens: features::screen_source::ScreenHub,
    /// The single-instance listener; dropped in the quit sequence, which releases the name.
    instance: Option<platform::Serving>,
    /// The audio platform's shared part (the monitor, the preview's bridge, the sessions closing);
    /// lent to the executors through `features::Shared`.
    audio: crate::services::audio::Audio,
    /// The apps the panels' Audio lists offer (recording FR-017, direct link FR-009); lent to the
    /// executors through `features::Shared`.
    apps: crate::services::apps::Apps,
    /// The recording's and the live's pipelines that run; lent to the executors through
    /// `features::Shared`.
    pipelines: crate::services::pipelines::Pipelines,
    /// The portal sessions a panel's tab lends to the recording or the live, and those let go of
    /// while alive until the tab takes them back; lent to the executors through `features::Shared`.
    casts: crate::services::cast::Handover,
    /// The queue every message goes through (FR-008).
    router: Router<Msg>,
    /// The features, with their executors.
    features: features::All,
    proxy: Proxy,
    pub exit_code: i32,
}

impl App {
    pub fn new(
        options: StartupOptions,
        process_start: Instant,
        store: settings::Store,
        ui: Ui,
        proxy: Proxy,
        instance: Option<platform::Serving>,
    ) -> Self {
        let tray_available = tray::available();
        let preview_hidden = store.get().preview.hidden;
        let features = features::All::new(
            &ui,
            tray_available,
            options.screenshot_every,
            options.test_video.is_some(),
            preview_hidden,
            options.audio(),
            options.stats,
        );
        ui.app.set_privacy_settings(platform::IS_WINDOWS);
        crate::ui::AudioRow::get(&ui.app).set_windows(platform::IS_WINDOWS);
        let sender = proxy.clone();
        let on = sender.clone();
        ui.app.on_dismiss_notice(move || {
            let _ = on.send_event(features::notices::Event::Dismiss);
        });
        let on = sender.clone();
        ui.app.on_screenshot(move || {
            log::info!("screenshot: dock button");
            let _ = on.send_event(features::screenshot::Event::Take);
        });
        let on = sender.clone();
        ui.app.on_event_notice_action(move |tag| {
            let _ = on.send_event(features::notices::Event::Action {
                tag: tag.into(),
                system: false,
            });
        });
        features::source_tabs::ui::init(&Record::get(&ui.app), &Stream::get(&ui.app), &store.get());
        let settings = store.get();
        appearance::ui::bind(&ui.app, &sender, &settings);
        features::tray::ui::bind(&ui.app, &sender, &settings, tray_available);
        features::settings_panel::ui::bind(&ui.app, &sender, &settings);
        hotkeys::ui::bind(&ui.app, &sender);
        window::ui::bind(&ui.app, &sender);
        preview::ui::bind(&ui.app, &sender);
        bubbles::ui::bind(&ui.app, &sender, &settings);
        backdrop::ui::bind(&ui.app, &sender, &settings);
        preview_audio::ui::bind(&ui.app, &sender, &settings);
        features::recording::ui::bind(&ui.app, &sender, &settings);
        features::live::ui::bind(&ui.app, &sender, &settings);
        features::access::ui::bind(&ui.app, &sender, &settings);
        // The Presentation setting reaches the video thread before it starts (FR-022).
        let inbox = Arc::new(Inbox::default());
        inbox.set_presentation(store.get().preview.presentation);
        let sources = {
            let inbox = Arc::clone(&inbox);
            let proxy = sender.clone();
            crate::services::sources::Hub::new(crate::services::sources::Sessions {
                context: Box::new(|| capture::ErrorContext {
                    windows: platform::IS_WINDOWS,
                    access: Box::new(preview::io::camera_access),
                    used_by_others: Box::new(platform::camera_used_by_others),
                }),
                on_frame: Arc::new(move |frame| inbox.send_frame(frame)),
                on_event: Arc::new(move |number, event| {
                    let _ = proxy.send_event(Msg::Session { number, event });
                }),
            })
        };
        Self {
            options,
            process_start,
            store,
            ui,
            window: None,
            video: None,
            inbox,
            video_started: false,
            screens: crate::services::screens::Hub::new(features::screen_source::io::ScreenSessions::new(
                sender.clone(),
                sources.numbers(),
            )),
            sources,
            instance,
            audio: crate::services::audio::Audio::default(),
            apps: crate::services::apps::Apps::default(),
            pipelines: crate::services::pipelines::Pipelines::default(),
            casts: crate::services::cast::Handover::default(),
            router: Router::new(route::route),
            features,
            proxy: sender,
            exit_code: 0,
        }
    }

    /// The system message `renderer-unavailable` (FR-036): its title and text in the resolved
    /// language.
    pub fn renderer_unavailable(&self) -> (slint::SharedString, slint::SharedString) {
        let texts = Texts::get(&self.ui.app);
        (texts.get_app_name(), texts.get_renderer_unavailable())
    }

    /// The command line this run started with.
    pub fn options(&self) -> &StartupOptions {
        &self.options
    }

    /// Queues a settings notice; it shows at once if none is on screen.
    pub fn notify(&mut self, notice: Notice) {
        self.router.queue(features::notices::Event::Settings(notice).into());
    }

    /// At the app's start: the openings an earlier run left (a crash during a live) are closed
    /// (FR-016).
    pub fn clean_router(&mut self) {
        self.handle_now(features::live::Event::Clean.into());
    }

    fn request_redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Shows the window for another start (FR-013), out of the tray or the taskbar. Before the
    /// window exists there is nothing to do: it is about to be shown. A window destroyed to hide
    /// it is made again (research R11).
    fn show_window(&mut self, event_loop: &ActiveEventLoop) {
        self.router.queue(preview::Event::WindowShown.into());
        if self.window.is_none() && self.router.facts().window_gone {
            if self.open_window(event_loop).is_none() {
                return;
            }
            self.handle_now(window::Event::Show(Showing::Reopen).into());
            log::info!("window made again out of the tray");
            return;
        }
        if self.window.is_some() {
            self.handle_now(window::Event::Show(Showing::Again).into());
        }
    }

    /// Shows the window for the first time: at a start, or once no panel came.
    fn start_window(&mut self, event_loop: &ActiveEventLoop) {
        // The start mode (FR-012a): fullscreen on the monitor the window was placed on; leaving it
        // returns to that placement. The command line's choice is not saved.
        if self
            .options
            .starts_fullscreen(self.store.get().general.start_fullscreen)
        {
            self.handle_with(window::Event::Fullscreen(true).into(), Some(event_loop));
        }
        // Drawn first, so the window shows with its first image.
        self.handle_with(window::Event::Show(Showing::Start).into(), Some(event_loop));
        log::info!(
            "window shown {:.0} ms after start",
            self.process_start.elapsed().as_secs_f64() * 1e3
        );
    }

    /// The window's own keys, before Slint sees them: F11 and Esc (FR-007). Returns true when the
    /// key was used here.
    fn window_key(&mut self, event_loop: &ActiveEventLoop, w: &Window, key: &Key) -> bool {
        let Some(key) = window::ui::own_key(key) else {
            return false;
        };
        let (menu_open, panel_open) = window::ui::open(&self.ui.app);
        let sheet = window::ui::sheet(&self.ui.app);
        match window::logic::own_key(key, menu_open, sheet, panel_open, w.fullscreen().is_some()) {
            Some(event) => {
                self.dispatch(event_loop, event.into());
                true
            }
            None => false,
        }
    }

    /// Creates the window, hidden, at the saved placement and starts its video thread (plan.md,
    /// start sequence step 5). On failure the loop exits with its exit code and None returns.
    fn open_window(&mut self, event_loop: &ActiveEventLoop) -> Option<Arc<Window>> {
        let title = Texts::get(&self.ui.app).get_app_name();
        let window = match window::io::create_window(event_loop, &self.store.get().window, &title) {
            Ok(w) => w,
            Err(err) => {
                log::error!("window: {err:#}");
                self.exit_code = EXIT_NO_RENDERER;
                event_loop.exit();
                return None;
            }
        };
        // The window's executor attaches to it before its video thread starts (the monitor's
        // refresh reaches the thread's inbox first).
        self.window = Some(window.clone());
        self.handle_with(window::Event::Opened.into(), Some(event_loop));
        let presentation = Presentation {
            backend: self.options.backend,
            present: self.options.present,
        };
        let first = (!self.video_started).then_some(self.process_start);
        // The `[audio]` line's `t` counts from here, as the `[loop]` line's.
        self.handle_now(preview_audio::Event::VideoStarted.into());
        let proxy = self.proxy.clone();
        // The bubbles show after the window read its monitor's refresh, while unknown: the window's
        // answer is handled before the bubbles' second.
        let on_second = Box::new(move |summary| {
            let _ = proxy.send_event(window::Event::MonitorCheck);
            let _ = proxy.send_event(bubbles::Event::Second(summary));
        });
        match VideoThread::start(
            window.clone(),
            self.inbox.clone(),
            presentation,
            first,
            self.options.stats,
            on_second,
        ) {
            Ok(video) => {
                // Once per run, with the presenting GPU's vendor (recording research R4).
                self.handle_now(crate::features::recording::Event::Probe(video.vendor()).into());
                self.video = Some(video);
            }
            Err(err) => {
                // main.rs shows the system message `renderer-unavailable` once the loop ends.
                log::error!("no usable renderer: {err}");
                self.exit_code = EXIT_NO_RENDERER;
                event_loop.exit();
                return None;
            }
        }
        self.video_started = true;
        Some(window)
    }
}

impl App {
    /// Queues `msg` and drains the queue.
    fn dispatch(&mut self, event_loop: &ActiveEventLoop, msg: Msg) {
        self.router.queue(msg);
        self.drain(event_loop);
    }

    /// Handles every queued message in the queue's order (FR-008): a feature's goes to the router's
    /// features, the router's own ([`Shell`]) is done here.
    fn drain(&mut self, event_loop: &ActiveEventLoop) {
        while let Some(msg) = self.router.pop() {
            match msg {
                Msg::Shell(shell) => self.shell(event_loop, shell),
                msg => {
                    // A start from here on waits for the name, then opens (source fixes FR-007): the
                    // recording and the live may take seconds to end.
                    if let (Msg::Quit, Some(instance)) = (&msg, &self.instance) {
                        instance.leave();
                    }
                    self.handle_with(msg, Some(event_loop));
                }
            }
        }
    }

    /// Hands a message to the router now, outside a drain: in the start sequence and while the window
    /// is made, where what follows needs its answer first.
    fn handle_now(&mut self, msg: Msg) {
        self.handle_with(msg, None);
    }

    /// [`Self::handle_now`], with the event loop when the caller has it.
    fn handle_with(&mut self, msg: Msg, event_loop: Option<&ActiveEventLoop>) {
        let shared = features::Shared {
            ui: &mut self.ui,
            window: self.window.as_ref(),
            inbox: &self.inbox,
            proxy: &self.proxy,
            video: self.video.as_ref(),
            event_loop,
            stats: self.options.stats,
            sources: &mut self.sources,
            audio: &mut self.audio,
            screens: &mut self.screens,
            apps: &mut self.apps,
            pipelines: &mut self.pipelines,
            casts: &mut self.casts,
        };
        self.router.handle(msg, &mut self.features.bind(shared), &self.store);
    }

    /// What the router does itself with what it keeps: the window, its video thread, the settings
    /// file (FR-008).
    fn shell(&mut self, event_loop: &ActiveEventLoop, shell: Shell) {
        match shell {
            Shell::ShowWindow => self.show_window(event_loop),
            // Hidden since the start: the video thread presents again and the device opens.
            Shell::StartWindow => {
                self.router.queue(preview::Event::WindowShown.into());
                if let Some(video) = &self.video {
                    video.set_visible(true);
                }
                self.start_window(event_loop);
            }
            // The video thread holds the surface: it stops before the window goes. The hold lets go
            // of the window's surface; it keeps the window alive until then.
            Shell::WindowGone => {
                if let Some(mut video) = self.video.take() {
                    video.stop();
                }
                self.window = None;
            }
            Shell::FlushSettings => self.store.flush(),
        }
    }
}

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(window) = self.open_window(event_loop) else {
            return;
        };
        let system = platform::theme::current(&window).map(SystemTheme::from);
        self.dispatch(event_loop, appearance::Event::SystemTheme(system).into());
        let proxy = self.proxy.clone();
        platform::theme::watch(move |theme| {
            let _ = proxy.send_event(appearance::Event::SystemTheme(theme.map(SystemTheme::from)));
        });
        let proxy = self.proxy.clone();
        tray::watch(move |available| {
            let _ = proxy.send_event(features::tray::Event::Available(available));
        });
        if let Some(size) = self.options.test_video {
            if let Err(err) = capture::test_source::available() {
                let err = format!("test video unavailable: {err}");
                log::error!("{err}");
                eprintln!("{err}");
                self.exit_code = EXIT_NO_TEST_VIDEO;
                event_loop.exit();
                return;
            }
            // The GPU request only for comparison runs (contracts/platform.md).
            let video = view::logic::TestVideo {
                width: size.width,
                height: size.height,
                fps: size.fps,
                gpu_performance: self.options.stats,
            };
            self.handle_now(view::Event::TestVideo(video).into());
        } else {
            // The device monitor starts; a preview hidden by the user shows its state at once
            // (preview extras FR-011).
            self.dispatch(event_loop, preview::Event::Started.into());
            // After the video monitor (plan "Startup and quit").
            self.dispatch(event_loop, preview_audio::Event::Started.into());
        }
        self.dispatch(event_loop, hotkeys::Event::Started.into());
        self.dispatch(event_loop, features::tray::Event::Started.into());
        let (tray_shown, tray_waits) = (self.router.facts().tray_shown, self.router.facts().tray_waits);
        let start = window::logic::start(self.options.autostart, tray_shown, tray_waits);
        if start != window::logic::Start::Window {
            if let Some(video) = &self.video {
                video.set_visible(false);
            }
            // No device opens until the window is shown.
            self.dispatch(event_loop, preview::Event::WindowHidden.into());
            if start == window::logic::Start::AwaitTray {
                self.dispatch(event_loop, window::Event::AwaitTray.into());
                log::info!("started hidden, waiting for a panel");
            } else {
                log::info!("started hidden in the tray");
            }
            return;
        }
        self.start_window(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, msg: Msg) {
        // Slint starts an animation at its clock's time when a property changes, and the clock
        // moves only when timers are updated: after the app was idle it is old, so a change made
        // here would start an animation already partly or fully over. Move it to now first.
        self.ui.update_timers();
        self.dispatch(event_loop, msg);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // Slint starts an animation at its clock's time when a property changes, and the clock
        // moves only when timers are updated: after the app was idle it is old, so a change made
        // here would start an animation already partly or fully over. Move it to now first.
        self.ui.update_timers();
        match event {
            WindowEvent::CloseRequested => self.dispatch(event_loop, window::Event::Action(Action::Close).into()),
            WindowEvent::Focused(focused) => {
                present_log::event(LogEvent::Focus(focused));
                self.dispatch(event_loop, window::Event::Focused(focused).into());
            }
            WindowEvent::Resized(_) => self.dispatch(event_loop, window::Event::Resized.into()),
            WindowEvent::ThemeChanged(theme) => {
                let system = Some(SystemTheme::from(theme));
                self.dispatch(event_loop, appearance::Event::SystemTheme(system).into());
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.dispatch(event_loop, window::Event::Scale(scale_factor).into());
            }
            WindowEvent::Moved(_) => self.dispatch(event_loop, window::Event::Moved.into()),
            WindowEvent::RedrawRequested => self.dispatch(event_loop, window::Event::Redraw.into()),
            // A key being recorded (screenshot FR-016, research R14), or where global keys do not
            // work a bound key (research R8): neither Slint nor the window's own keys see it.
            WindowEvent::KeyboardInput { ref event, .. }
                if self.router.facts().window_keys.takes(hotkeys::ui::window_key(event)) =>
            {
                let key = hotkeys::ui::window_key(event);
                self.dispatch(event_loop, hotkeys::Event::WindowKey(key).into());
            }
            WindowEvent::ModifiersChanged(ref modifiers) => {
                let held = hotkeys::ui::modifiers(modifiers.state());
                self.dispatch(event_loop, hotkeys::Event::Modifiers(held).into());
                if self.ui.window_event(&event) {
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { ref event, .. }
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && self
                        .window
                        .clone()
                        .is_some_and(|w| self.window_key(event_loop, &w, &event.logical_key)) =>
            {
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.ui.window_event(&event) {
                    self.request_redraw();
                }
                if let Some(w) = self.window.clone() {
                    let size = self.ui.size();
                    let pointer = window::Event::Pointer {
                        position: (position.x, position.y),
                        size: (size.width, size.height),
                        scale: w.scale_factor(),
                        resizable: window::ui::resizable(&w),
                    };
                    self.dispatch(event_loop, pointer.into());
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.router.facts().window_edge => {
                self.dispatch(event_loop, window::Event::ResizePress.into());
            }
            other => {
                let pointer = matches!(
                    other,
                    WindowEvent::MouseInput { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseWheel { .. }
                );
                if self.ui.window_event(&other) {
                    self.request_redraw();
                }
                if pointer && self.window.is_some() {
                    self.dispatch(event_loop, window::Event::PointerSeen.into());
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Keep Slint timers and animations running between video frames, so they do not step at
        // the video's frame rate. Read before updating: an update clears the flag until the next
        // draw reads the animated properties again. The window saves a changed placement and
        // draws when a refresh came (research R3).
        let animating = self.ui.has_active_animations();
        self.handle_with(window::Event::Idle { animating }.into(), Some(event_loop));
        // The features whose wake time came get their tick (FR-007): the window's fullscreen leave
        // first.
        if self.features.next_wake().is_some_and(|at| Instant::now() >= at) {
            self.dispatch(event_loop, Msg::Tick);
        }
        let mut wake = self.ui.next_timer();
        // What was queued outside a drain (window events, the timers above) is handled before the
        // loop waits, and the features' wake times read after it.
        self.drain(event_loop);
        // A wake already past (the UI's next refresh when an update sent nothing) comes 1 ms on,
        // not at once.
        if let Some(at) = self.features.next_wake() {
            let at = at.max(Instant::now() + Duration::from_millis(1));
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        // Quit once every feature a quit waits for is done (FR-010).
        if self.features.quit_ready() {
            event_loop.exit();
            return;
        }
        event_loop.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        // Quit sequence (FR-014): the session (the device monitor with it) and the test video stop
        // first so no frame arrives during the stop, then the audio session (at most 1 s, research
        // R9); the video thread holds the surface, so it stops while the window still exists;
        // then the settings are flushed and the window destroyed. An audio thread still alive
        // ends with the process (`main` exits with `std::process::exit`).
        // Also for an exit no Quit asked for.
        if let Some(instance) = &self.instance {
            instance.leave();
        }
        self.dispatch(event_loop, features::power::Event::Exiting.into());
        // The preview's session closes and the device monitor stops.
        self.dispatch(event_loop, preview::Event::Exiting.into());
        // A recorder still running keeps what it wrote; the copies under way are cancelled.
        self.dispatch(event_loop, recording::Event::Exiting.into());
        // The live's sources are let go (its taps first), then whatever still runs stops in place.
        self.dispatch(event_loop, features::inputs::Event::Unfeed(ScreenConsumer::Live).into());
        for msg in route::release(ScreenConsumer::Live) {
            self.router.queue(msg);
        }
        self.drain(event_loop);
        self.dispatch(event_loop, features::live::Event::Exiting.into());
        // The panels' portal sessions close.
        self.dispatch(event_loop, features::source_tabs::Event::Exiting.into());
        self.screens.close_all();
        self.sources.close_all();
        // Every audio session and capture closes, at most `CLOSE_WAIT` (research R9): the audio
        // inputs' captures and the event sounds' session are asked first, the preview audio waits
        // for them all.
        self.dispatch(event_loop, features::inputs::Event::Exiting.into());
        self.dispatch(event_loop, features::sounds::Event::Exiting.into());
        self.dispatch(event_loop, preview_audio::Event::Exiting.into());
        self.dispatch(event_loop, view::Event::Exiting.into());
        if let Some(mut video) = self.video.take() {
            video.stop();
        }
        // The screenshots already taken are written and copied first (research R5).
        self.dispatch(event_loop, features::screenshot::Event::Exiting.into());
        self.store.flush();
        // Releasing the name before the window is destroyed lets a start during the rest of the
        // quit become the new instance.
        self.dispatch(event_loop, features::tray::Event::Exiting.into());
        self.instance = None;
        self.dispatch(event_loop, window::Event::Exiting.into());
        self.window = None;
        log::info!("quit");
    }
}
