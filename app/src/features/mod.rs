//! The app's features, each in its own folder with its logic, executor and interface (code
//! structure FR-002, data-model.md "Feature"), and the set the router drives.
//!
//! Features move in one by one (plan steps 3 to 11); until then their code stays in `App` and
//! their events reach it as `Msg::Legacy`.

pub mod appearance;
pub mod backdrop;
pub mod bubbles;
pub mod hotkeys;
pub mod notices;
pub mod power;
pub mod preview;
pub mod screenshot;
pub mod settings_panel;
pub mod tray;
pub mod view;
pub mod window;

use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use crate::core::router::{Features, Turn};
use crate::core::{Ctx, Facts, Logic as _, Msg, Proxy};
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
    pub inbox: &'a Inbox,
    /// The way into the main loop, for answers that come later.
    pub proxy: &'a Proxy,
    /// The video thread, while the window is open.
    pub video: Option<&'a VideoThread>,
    /// The event loop, in a message the loop handles (for what only it makes: custom cursors).
    pub event_loop: Option<&'a ActiveEventLoop>,
    /// The capture sessions, shared by the preview, the recording and the live (recording research
    /// R1); a service until the device source moves (plan step 8).
    pub sources: &'a mut crate::sources::Hub<crate::sources::Sessions>,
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
    appearance: appearance::Appearance,
    appearance_io: appearance::Io,
    backdrop: backdrop::Backdrop,
    backdrop_io: backdrop::Io,
    bubbles: bubbles::Bubbles,
    bubbles_io: bubbles::Io,
    hotkeys: hotkeys::Hotkeys,
    hotkeys_io: hotkeys::Io,
    notices: notices::Notices,
    notices_io: notices::Io,
    power: power::Power,
    power_io: power::Io,
    preview: preview::Preview,
    preview_io: preview::Io,
    screenshot: screenshot::Screenshot,
    screenshot_io: screenshot::Io,
    settings_panel: settings_panel::SettingsPanel,
    settings_panel_io: settings_panel::Io,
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
    /// the user hid the preview before.
    pub fn new(ui: &Ui, tray_available: bool, screenshot_every: Option<Duration>, preview_hidden: bool) -> Self {
        Self {
            appearance: appearance::Appearance::new(appearance::ui::dark(&ui.app)),
            appearance_io: appearance::Io::default(),
            backdrop: backdrop::Backdrop::default(),
            backdrop_io: backdrop::Io,
            bubbles: bubbles::Bubbles::default(),
            bubbles_io: bubbles::Io,
            hotkeys: hotkeys::Hotkeys::default(),
            hotkeys_io: hotkeys::Io::default(),
            notices: notices::Notices::default(),
            notices_io: notices::Io,
            power: power::Power::default(),
            power_io: power::Io::default(),
            preview: preview::Preview::new(preview_hidden, Instant::now()),
            preview_io: preview::Io::default(),
            screenshot: screenshot::Screenshot::new(screenshot_every, Instant::now()),
            screenshot_io: screenshot::Io::default(),
            settings_panel: settings_panel::SettingsPanel::default(),
            settings_panel_io: settings_panel::Io,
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

    /// The earliest wake time of every feature.
    pub fn next_wake(&self) -> Option<Instant> {
        [
            self.window.next_wake(),
            self.screenshot.next_wake(),
            self.preview.next_wake(),
            self.bubbles.next_wake(),
        ]
        .into_iter()
        .flatten()
        .min()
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
        let due = |wake: Option<Instant>| wake.is_some_and(|at| at <= now);
        match msg {
            // The window first: its fullscreen leave came after the UI update and before the
            // screenshot's time in the loop's old order.
            Msg::Tick => Some(
                [
                    due(self.all.window.next_wake()).then_some(Msg::Window(window::Event::Tick)),
                    due(self.all.screenshot.next_wake()).then_some(Msg::Screenshot(screenshot::Event::Tick)),
                    due(self.all.preview.next_wake()).then_some(Msg::Preview(preview::Event::Tick)),
                    due(self.all.bubbles.next_wake()).then_some(Msg::Bubbles(bubbles::Event::Tick)),
                ]
                .into_iter()
                .flatten()
                .collect(),
            ),
            Msg::Quit => Some(Vec::new()),
            Msg::Appearance(_)
            | Msg::Backdrop(_)
            | Msg::Bubbles(_)
            | Msg::Hotkeys(_)
            | Msg::Notices(_)
            | Msg::Power(_)
            | Msg::Preview(_)
            | Msg::Screenshot(_)
            | Msg::SettingsPanel(_)
            | Msg::Tray(_)
            | Msg::View(_)
            | Msg::Window(_)
            | Msg::Legacy(_) => None,
        }
    }

    fn handle(&mut self, msg: Msg, ctx: &Ctx, turn: &mut Turn<'_, Msg>) {
        let Self { all, shared } = self;
        match msg {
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
            Msg::Notices(event) => turn.step(
                &mut all.notices,
                event,
                ctx,
                |command| all.notices_io.run(command, shared),
                Msg::Notices,
            ),
            Msg::Power(event) => turn.step(
                &mut all.power,
                event,
                ctx,
                |command| all.power_io.run(command, shared),
                Msg::Power,
            ),
            // The camera access a decision reads, measured as the event is handled.
            Msg::Preview(event) => {
                let input = preview::Input {
                    event,
                    camera: preview::io::camera_access(),
                };
                let outs = all.preview.handle(input, ctx);
                turn.perform(outs, |command| all.preview_io.run(command, shared), Msg::Preview);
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
            Msg::Tray(event) => turn.step(
                &mut all.tray,
                event,
                ctx,
                |command| all.tray_io.run(command, shared),
                Msg::Tray,
            ),
            Msg::View(event) => turn.step(
                &mut all.view,
                event,
                ctx,
                |command| all.view_io.run(command, shared),
                Msg::View,
            ),
            Msg::Window(event) => turn.step(
                &mut all.window,
                event,
                ctx,
                |command| all.window_io.run(command, shared),
                Msg::Window,
            ),
            // `App::dispatch` hands these to today's code; none reaches the features.
            Msg::Legacy(event) => log::error!("router: {event:?} reached the features"),
            Msg::Tick | Msg::Quit => {}
        }
    }

    fn publish(&self, facts: &mut Facts) {
        self.all.hotkeys.publish(facts);
        self.all.preview.publish(facts);
        self.all.tray.publish(facts);
        self.all.view.publish(facts);
        self.all.window.publish(facts);
    }

    fn next_wake(&self) -> Option<Instant> {
        self.all.next_wake()
    }

    fn quit_ready(&self) -> bool {
        true
    }
}
