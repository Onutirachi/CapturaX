//! The app's features, each in its own folder with its logic, executor and interface (code
//! structure FR-002, data-model.md "Feature"), and the set the router drives.
//!
//! Features move in one by one (plan steps 3 to 11); until then their code stays in `App` and
//! their events reach it as `Msg::Legacy`.

pub mod access;
pub mod appearance;
pub mod backdrop;
pub mod bubbles;
pub mod device_source;
pub mod hotkeys;
pub mod inputs;
pub mod live;
pub mod notices;
pub mod power;
pub mod preview;
pub mod preview_audio;
pub mod recording;
pub mod screen_source;
pub mod screenshot;
pub mod settings_panel;
pub mod sounds;
pub mod source_tabs;
pub mod tray;
pub mod view;
pub mod window;

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::core::route::{self, Wakes};
use crate::core::router::{Features, Turn};
use crate::core::{Ctx, Facts, Logic as _, Msg, Os, Proxy};
use crate::panels::source;
use crate::render::{Inbox, VideoThread};
use crate::ui::Ui;

/// What more than one executor uses, lent by `App` for one message (contracts/feature.md
/// "Executor"). The settings store is not here: only the router writes it (FR-006).
pub struct Shared<'a> {
    /// The Slint component and its drawing.
    pub ui: &'a mut Ui,
    /// The window, once open.
    pub window: Option<&'a Arc<Window>>,
    /// The video thread's inbox.
    pub inbox: &'a Arc<Inbox>,
    /// The way into the main loop, for answers that come later.
    pub proxy: &'a Proxy,
    /// The video thread, while the window is open.
    pub video: Option<&'a VideoThread>,
    /// The event loop, in a message the loop handles (for what only it makes: custom cursors).
    pub event_loop: Option<&'a ActiveEventLoop>,
    /// The capture sessions, shared by the preview, the recording and the live (recording research
    /// R1); a service the preview's, the view's and the device source's executors call (research
    /// R1 of code structure).
    pub sources: &'a mut crate::services::sources::Hub<crate::services::sources::Sessions>,
    /// The audio platform's shared part: the monitor, the preview's bridge and the sessions closing
    /// (plan step 7).
    pub audio: &'a mut crate::services::audio::Audio,
    /// The screen and window sessions, shared by the recording and the live (direct link T045); a
    /// service the screen source's executor calls.
    pub screens: &'a mut screen_source::ScreenHub,
    /// The apps the panels' Audio lists offer (the app watcher's list, the icons, the executable
    /// dialog); a service the recording's and the live's executors call.
    pub apps: &'a mut crate::services::apps::Apps,
    /// The recording's and the live's pipelines that run: each built and dropped by its own
    /// executor, fed by the sources' executors (code structure T038).
    pub pipelines: &'a mut crate::services::pipelines::Pipelines,
    /// The portal sessions handed between the panels' tabs and the screen source: a tab's stream
    /// lent for Start or Go live, taken by the screen source's executor; one a recording or a live
    /// let go of while alive, put in by it, taken back by the source tabs'.
    pub casts: &'a mut crate::services::cast::Handover,
    /// `--stats`: the timed stages are printed too.
    pub stats: bool,
}

impl Shared<'_> {
    /// Asks the window for a new frame, so a change shows.
    pub fn request_redraw(&self) {
        if let Some(window) = self.window {
            window.request_redraw();
        }
    }
}

/// Every moved feature with its executor, in the router's fixed order.
#[derive(Debug)]
pub struct All {
    access: access::Access,
    access_io: access::Io,
    appearance: appearance::Appearance,
    appearance_io: appearance::Io,
    backdrop: backdrop::Backdrop,
    backdrop_io: backdrop::Io,
    bubbles: bubbles::Bubbles,
    bubbles_io: bubbles::Io,
    device_source: device_source::DeviceSource,
    device_source_io: device_source::Io,
    hotkeys: hotkeys::Hotkeys,
    hotkeys_io: hotkeys::Io,
    inputs: inputs::Inputs,
    inputs_io: inputs::Io,
    live: live::Live,
    live_io: live::Io,
    notices: notices::Notices,
    notices_io: notices::Io,
    power: power::Power,
    power_io: power::Io,
    preview: preview::Preview,
    preview_io: preview::Io,
    preview_audio: preview_audio::PreviewAudio,
    preview_audio_io: preview_audio::Io,
    recording: recording::Recording,
    recording_io: recording::Io,
    screen_source: screen_source::ScreenSource,
    screen_source_io: screen_source::Io,
    screenshot: screenshot::Screenshot,
    screenshot_io: screenshot::Io,
    settings_panel: settings_panel::SettingsPanel,
    settings_panel_io: settings_panel::Io,
    sounds: sounds::Sounds,
    sounds_io: sounds::Io,
    source_tabs: source_tabs::SourceTabs,
    source_tabs_io: source_tabs::Io,
    tray: tray::Tray,
    tray_io: tray::Io,
    view: view::View,
    view_io: view::Io,
    window: window::Window,
    window_io: window::Io,
}

impl All {
    /// The features as the app starts, the interface just created; `tray_available`: the system
    /// has a tray; `screenshot_every`: `--screenshot-every`; `preview_hidden`:
    /// the user hid the preview before; `audio`: the app plays sound (not `--no-audio`, not the
    /// test video); `stats`: `--stats`; `test_video`: `--test-video` plays.
    pub fn new(
        ui: &Ui,
        tray_available: bool,
        screenshot_every: Option<Duration>,
        test_video: bool,
        preview_hidden: bool,
        audio: bool,
        stats: bool,
    ) -> Self {
        let sounds_io = sounds::Io::new(audio);
        Self {
            access: access::Access::default(),
            access_io: access::Io::default(),
            appearance: appearance::Appearance::new(appearance::ui::dark(&ui.app)),
            appearance_io: appearance::Io::default(),
            backdrop: backdrop::Backdrop::default(),
            backdrop_io: backdrop::Io,
            bubbles: bubbles::Bubbles::default(),
            bubbles_io: bubbles::Io,
            device_source: device_source::DeviceSource::default(),
            device_source_io: device_source::Io,
            hotkeys: hotkeys::Hotkeys::default(),
            hotkeys_io: hotkeys::Io::default(),
            inputs: inputs::Inputs::default(),
            inputs_io: inputs::Io::new(audio),
            live: live::Live::default(),
            live_io: live::Io::default(),
            notices: notices::Notices::default(),
            notices_io: notices::Io,
            power: power::Power::new(Instant::now()),
            power_io: power::Io::default(),
            preview: preview::Preview::new(preview_hidden, Instant::now()),
            preview_io: preview::Io::default(),
            preview_audio: preview_audio::PreviewAudio::new(audio, stats, Os::CURRENT, Instant::now()),
            preview_audio_io: preview_audio::Io::default(),
            recording: recording::Recording::default(),
            recording_io: recording::Io::default(),
            screen_source: screen_source::ScreenSource::default(),
            screen_source_io: screen_source::Io::default(),
            screenshot: screenshot::Screenshot::new(screenshot_every, Instant::now(), test_video),
            screenshot_io: screenshot::Io::default(),
            settings_panel: settings_panel::SettingsPanel::default(),
            settings_panel_io: settings_panel::Io,
            sounds: sounds::Sounds::new(audio, &sounds_io.lengths()),
            sounds_io,
            source_tabs: source_tabs::SourceTabs::default(),
            source_tabs_io: source_tabs::Io::default(),
            tray: tray::Tray::new(tray_available),
            tray_io: tray::Io::default(),
            view: view::View::default(),
            view_io: view::Io,
            window: window::Window::new(Instant::now()),
            window_io: window::Io::default(),
        }
    }

    /// The features with what their executors share for one message.
    pub fn bind<'a>(&'a mut self, shared: Shared<'a>) -> Bound<'a> {
        Bound { all: self, shared }
    }

    /// When each feature with a wake asks for its next tick.
    pub fn wakes(&self) -> Wakes {
        Wakes {
            window: self.window.next_wake(),
            screenshot: self.screenshot.next_wake(),
            preview: self.preview.next_wake(),
            bubbles: self.bubbles.next_wake(),
            preview_audio: self.preview_audio.next_wake(),
            inputs: self.inputs.next_wake(),
            sounds: self.sounds.next_wake(),
            device_source: self.device_source.next_wake(),
            screen_source: self.screen_source.next_wake(),
            source_tabs: self.source_tabs.next_wake(),
            recording: self.recording.next_wake(),
            live: self.live.next_wake(),
            access: self.access.next_wake(),
            power: self.power.next_wake(),
        }
    }

    /// The earliest wake time of every feature.
    pub fn next_wake(&self) -> Option<Instant> {
        self.wakes().earliest()
    }

    /// Whether the app may exit: the features a quit waits for ([`route::quits`]) are done; the
    /// others keep [`crate::core::Logic::quit_ready`]'s default.
    pub fn quit_ready(&self) -> bool {
        self.recording.quit_ready() && self.live.quit_ready()
    }
}

/// The frames `consumer`'s video tap dropped since it began (`tapdrop` of `[record]` and
/// `[live]`): its device's, else its screen's across its reopens.
fn tap_dropped(
    consumer: crate::services::screens::Consumer,
    facts: &Facts,
    shared: &Shared<'_>,
    screen_io: &screen_source::Io,
) -> u64 {
    if let Some(held) = facts.device_source.get(consumer) {
        return device_source::io::tap_dropped(shared.sources, &held.id, consumer);
    }
    facts.screen_source.get(consumer).map_or(0, |held| {
        screen_io.tap_dropped(shared.screens, consumer, held.target.key().as_ref())
    })
}

/// The name the app watcher gives a picked window's app (recording FR-018a, direct link FR-009),
/// read as the pick is handled.
fn window_app(pick: &source_tabs::logic::Pick, apps: &crate::services::apps::Apps) -> Option<String> {
    match pick {
        source_tabs::logic::Pick::Window { app, .. } => apps.running_name(app),
        source_tabs::logic::Pick::Screen(_) | source_tabs::logic::Pick::Cast => None,
    }
}

/// The features and what their executors share, as the router drives them for one message.
pub struct Bound<'a> {
    all: &'a mut All,
    shared: Shared<'a>,
}

impl Features for Bound<'_> {
    type Msg = Msg;

    fn spread(&self, msg: &Msg, now: Instant) -> Option<Vec<Msg>> {
        match msg {
            Msg::Tick => Some(route::ticks(self.all.wakes(), now)),
            Msg::Quit => Some(route::quits()),
            Msg::Access(_)
            | Msg::Appearance(_)
            | Msg::Backdrop(_)
            | Msg::Bubbles(_)
            | Msg::DeviceSource(_)
            | Msg::Hotkeys(_)
            | Msg::Inputs(_)
            | Msg::Live(_)
            | Msg::Notices(_)
            | Msg::Power(_)
            | Msg::Preview(_)
            | Msg::PreviewAudio(_)
            | Msg::Recording(_)
            | Msg::ScreenSource(_)
            | Msg::Screenshot(_)
            | Msg::SettingsPanel(_)
            | Msg::Sounds(_)
            | Msg::SourceTabs(_)
            | Msg::Tray(_)
            | Msg::View(_)
            | Msg::Window(_)
            | Msg::Session { .. }
            | Msg::Cast { .. }
            | Msg::Shell(_)
            | Msg::Legacy(_) => None,
        }
    }

    fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
        // A portal session's event: the tab that asked for it takes it, else the screen source
        // that holds it (its executor keeps the stream).
        if let Msg::Cast { serial, event } = msg {
            match self.all.source_tabs_io.cast(serial, event) {
                Ok(Some(event)) => self.handle(Msg::SourceTabs(event), ctx, turn),
                Ok(None) => {}
                Err(event) => match ctx.facts.screen_source.by_serial(serial) {
                    Some(consumer) => {
                        let news = self.all.screen_source_io.cast(consumer, event);
                        self.handle(
                            Msg::ScreenSource(screen_source::Event::Cast { serial, news }),
                            ctx,
                            turn,
                        );
                    }
                    None => log::debug!("screens: {event:?} of an old portal session left out"),
                },
            }
            return;
        }
        let Self { all, shared } = self;
        match msg {
            // Whether Access shows, whether the live's server holds the port, and the PC's addresses
            // and the port's holder when the event gathers, read as the event is handled.
            Msg::Access(event) => {
                let shown = access::ui::shown(&shared.ui.app);
                let bound = all.live_io.bound();
                let net = all
                    .access
                    .wants_net(&event, shown, ctx.now, ctx.settings)
                    .map(|port| access::io::net(port, bound));
                let input = access::logic::Input {
                    event,
                    shown,
                    bound,
                    net,
                };
                let outs = all.access.handle(input, ctx);
                turn.perform(outs, |command| all.access_io.run(command, shared), Msg::Access);
            }
            Msg::Appearance(event) => turn.step(
                &mut all.appearance,
                event,
                ctx,
                |command| all.appearance_io.run(command, shared),
                Msg::Appearance,
            ),
            Msg::Backdrop(event) => turn.step(
                &mut all.backdrop,
                event,
                ctx,
                |command| all.backdrop_io.run(command, shared),
                Msg::Backdrop,
            ),
            Msg::Bubbles(event) => turn.step(
                &mut all.bubbles,
                event,
                ctx,
                |command| all.bubbles_io.run(command, shared),
                Msg::Bubbles,
            ),
            Msg::Hotkeys(event) => turn.step(
                &mut all.hotkeys,
                event,
                ctx,
                |command| all.hotkeys_io.run(command, shared),
                Msg::Hotkeys,
            ),
            // Whether the preview audio's closing session still holds its input, read from the audio
            // service as the event is handled: one that never opened holds nothing.
            Msg::Inputs(event) => {
                let event = match event {
                    inputs::Event::PreviewClosing(session) => inputs::Event::PreviewClosing(session.filter(|number| {
                        shared
                            .audio
                            .is_closing(*number, crate::services::audio::ClosingKind::Preview)
                    })),
                    event => event,
                };
                turn.step(
                    &mut all.inputs,
                    event,
                    ctx,
                    |command| all.inputs_io.run(command, shared),
                    Msg::Inputs,
                );
            }
            Msg::Notices(event) => turn.step(
                &mut all.notices,
                event,
                ctx,
                |command| all.notices_io.run(command, shared),
                Msg::Notices,
            ),
            // Whether the window is in sight, read as the event is handled.
            Msg::Power(event) => {
                let window_shown = shared.window.is_some_and(|w| window::ui::on_screen(w));
                let outs = all.power.handle(power::logic::Input { event, window_shown }, ctx);
                turn.perform(outs, |command| all.power_io.run(command, shared), Msg::Power);
            }
            // The camera access a decision reads, measured as the event is handled.
            Msg::Preview(event) => {
                let input = preview::Input {
                    event,
                    camera: preview::io::camera_access(),
                };
                let outs = all.preview.handle(input, ctx);
                turn.perform(outs, |command| all.preview_io.run(command, shared), Msg::Preview);
            }
            // The microphone access, the device the preview would open when the Audio select follows
            // it, and the video device's audio link when the event needs it, read as the event is
            // handled.
            Msg::PreviewAudio(event) => {
                let chosen = matches!(event, preview_audio::Event::VideoChosen)
                    .then(|| ctx.facts.preview.hidden_device().cloned())
                    .flatten();
                let link = all
                    .preview_audio
                    .wants_link(&event, chosen.as_ref())
                    .and_then(preview_audio::io::video_link);
                let input = preview_audio::Input {
                    event,
                    microphone: preview_audio::io::microphone_access(),
                    link,
                    chosen,
                };
                let outs = all.preview_audio.handle(input, ctx);
                turn.perform(
                    outs,
                    |command| all.preview_audio_io.run(command, shared),
                    Msg::PreviewAudio,
                );
            }
            // The screen hub's bookkeeping of the event and what it reports, read as it is handled.
            Msg::ScreenSource(event) => {
                let input = all
                    .screen_source_io
                    .intake(event, shared.screens, all.screen_source.holds(), ctx.now);
                let outs = all.screen_source.handle(input, ctx);
                turn.perform(
                    outs,
                    |command| all.screen_source_io.run(command, shared),
                    Msg::ScreenSource,
                );
            }
            Msg::Screenshot(event) => turn.step(
                &mut all.screenshot,
                event,
                ctx,
                |command| all.screenshot_io.run(command, shared),
                Msg::Screenshot,
            ),
            Msg::SettingsPanel(event) => turn.step(
                &mut all.settings_panel,
                event,
                ctx,
                |command| all.settings_panel_io.run(command, shared),
                Msg::SettingsPanel,
            ),
            Msg::Sounds(event) => turn.step(
                &mut all.sounds,
                event,
                ctx,
                |command| all.sounds_io.run(command, shared),
                Msg::Sounds,
            ),
            // A picked window's app is named; an old recorder's event is dropped; a copy that ended
            // lets its handle go. What the choice of the source reads, and on a tick the video tap's
            // drops, are read as the event is handled.
            Msg::Recording(event) => {
                let event = match event {
                    recording::Event::Picked { pick, .. } => {
                        let name = window_app(&pick, shared.apps);
                        recording::Event::Picked { pick, name }
                    }
                    event => event,
                };
                if all.recording_io.current(&event, shared.pipelines) {
                    let found = all.recording.wants_found(&event).map(|window| {
                        let consumer = crate::services::screens::Consumer::Recording;
                        Box::new(source::read(
                            consumer,
                            window,
                            ctx.facts,
                            shared.sources,
                            shared.screens,
                        ))
                    });
                    let consumer = crate::services::screens::Consumer::Recording;
                    let tapdrop = matches!(event, recording::Event::Tick)
                        .then(|| tap_dropped(consumer, ctx.facts, shared, &all.screen_source_io));
                    let input = recording::logic::Input { event, found, tapdrop };
                    let outs = all.recording.handle(input, ctx);
                    turn.perform(outs, |command| all.recording_io.run(command, shared), Msg::Recording);
                }
            }
            // A picked window's app is named; an old server's or pipeline's event is dropped; the
            // sleep check's uptime, the server's
            // chunks, what the choice of the source (or the pending changes) reads, and on a tick the
            // video tap's drops, are read as the event is handled.
            Msg::Live(event) => {
                let event = match event {
                    live::Event::Picked { pick, .. } => {
                        let name = window_app(&pick, shared.apps);
                        live::Event::Picked { pick, name }
                    }
                    event => event,
                };
                if all.live_io.current(&event, shared.pipelines) {
                    let found = all.live.wants_found(&event).map(|window| {
                        let consumer = crate::services::screens::Consumer::Live;
                        Box::new(source::read(
                            consumer,
                            window,
                            ctx.facts,
                            shared.sources,
                            shared.screens,
                        ))
                    });
                    let found = found.or_else(|| {
                        live::Live::wants_sessions(&event)
                            .then(|| Box::new(source::read_sessions(ctx.facts, shared.sources)))
                    });
                    let consumer = crate::services::screens::Consumer::Live;
                    let tapdrop = matches!(event, live::Event::Tick)
                        .then(|| tap_dropped(consumer, ctx.facts, shared, &all.screen_source_io));
                    let input = live::logic::Input {
                        event,
                        uptime: platform::uptime(),
                        chunks: all.live_io.chunks(),
                        found,
                        tapdrop,
                    };
                    let outs = all.live.handle(input, ctx);
                    turn.perform(outs, |command| all.live_io.run(command, shared), Msg::Live);
                }
            }
            // An event of a closed image session is dropped.
            Msg::SourceTabs(event) => {
                if all.source_tabs_io.current(&event) {
                    turn.step(
                        &mut all.source_tabs,
                        event,
                        ctx,
                        |command| all.source_tabs_io.run(command, shared),
                        Msg::SourceTabs,
                    );
                }
            }
            Msg::Tray(event) => turn.step(
                &mut all.tray,
                event,
                ctx,
                |command| all.tray_io.run(command, shared),
                Msg::Tray,
            ),
            // The recording's and the live's sources, read from the facts and the hubs as the event is
            // handled.
            Msg::View(event) => {
                let sources = view::io::sources(ctx.facts, shared, &all.screen_source_io);
                let outs = all.view.handle(view::logic::Input { event, sources }, ctx);
                turn.perform(outs, |command| all.view_io.run(command, shared), Msg::View);
            }
            // The hub's bookkeeping of a session event and what it knows of it, read as it is handled.
            Msg::Session { number, event } => {
                let event = device_source::io::session(number, event, shared.sources, ctx.facts);
                turn.step(
                    &mut all.device_source,
                    event,
                    ctx,
                    |command| all.device_source_io.run(command, shared),
                    Msg::DeviceSource,
                );
            }
            Msg::DeviceSource(event) => turn.step(
                &mut all.device_source,
                event,
                ctx,
                |command| all.device_source_io.run(command, shared),
                Msg::DeviceSource,
            ),
            Msg::Window(event) => turn.step(
                &mut all.window,
                event,
                ctx,
                |command| all.window_io.run(command, shared),
                Msg::Window,
            ),
            // `App::drain` hands these to itself; none reaches the features.
            Msg::Legacy(event) => log::error!("router: {event:?} reached the features"),
            Msg::Shell(shell) => log::error!("router: {shell:?} reached the features"),
            Msg::Tick | Msg::Quit | Msg::Cast { .. } => {}
        }
    }

    fn publish(&self, facts: &mut Facts) {
        self.all.device_source.publish(facts);
        self.all.hotkeys.publish(facts);
        self.all.live.publish(facts);
        self.all.preview.publish(facts);
        self.all.preview_audio.publish(facts);
        self.all.recording.publish(facts);
        self.all.screen_source.publish(facts);
        self.all.source_tabs.publish(facts);
        self.all.tray.publish(facts);
        self.all.view.publish(facts);
        self.all.window.publish(facts);
    }

    fn next_wake(&self) -> Option<Instant> {
        self.all.next_wake()
    }

    fn quit_ready(&self) -> bool {
        self.all.quit_ready()
    }
}
