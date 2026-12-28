//! The window's decisions (spec FR-006, FR-007, FR-011, FR-012, FR-013; research R3, R5, R10, R11):
//! where it opens and what is saved of its place, fullscreen and its leave deadline, the resize
//! edge under the pointer, when the UI is drawn (at most once per refresh), and hiding it in the
//! tray, made again where it cannot be hidden.
//!
//! The window and its video thread are `App`'s, which makes and drops them; what the system reports
//! of the window (fullscreen, sizes, the monitor's refresh) comes in as event payloads, read by the
//! interface or by the executor.

pub mod frame;
pub mod placement;

use std::time::{Duration, Instant};

use settings::Settings;

pub use frame::{Edge, Escape, Pointer};
pub use placement::{Placed, Rect};

use crate::core::{Apply, Ctx, Facts, Logic, Note, Out};
use crate::features::backdrop::Look;
use crate::panels::Panel;

/// The refresh interval before a monitor's is read.
pub const DEFAULT_REFRESH: Duration = Duration::from_millis(16);

/// How long a start with the system waits for the desktop's panel before the window opens instead
/// (compatibility FR-029).
pub const TRAY_WAIT: Duration = Duration::from_secs(10);

/// What the title bar asks the window to do (FR-006), the close request included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Minimize,
    ToggleMaximize,
    Close,
    ToggleFullscreen,
    StartMove,
}

/// How the window comes on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Showing {
    /// The first time, at start: drawn, then shown.
    Start,
    /// Made again out of the tray where it could not be hidden (research R11): back in fullscreen
    /// if it was, drawn, shown and raised.
    Reopen,
    /// Again out of the tray or the taskbar, for another start or an event notice (FR-013).
    Again,
}

/// A key the window uses before Slint sees it (FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnKey {
    F11,
    Escape,
}

/// The event an own key leads to, given what is open; `None` when Slint gets the key. A sheet over
/// the Record or Stream panel (`sheet`) closes before the panel (recording FR-017).
pub fn own_key(
    key: OwnKey,
    menu_open: bool,
    sheet: Option<Panel>,
    panel_open: bool,
    fullscreen: bool,
) -> Option<Event> {
    match key {
        OwnKey::F11 => Some(Event::Fullscreen(!fullscreen)),
        OwnKey::Escape if !menu_open && sheet.is_some() => sheet.map(Event::SheetEscaped),
        OwnKey::Escape => match frame::escape(menu_open, panel_open, fullscreen) {
            Escape::ToSlint | Escape::Nothing => None,
            Escape::ClosePanel => Some(Event::ClosePanels),
            Escape::LeaveFullscreen => Some(Event::Fullscreen(false)),
        },
    }
}

/// How the app starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Window,
    /// Only the tray icon.
    Hidden,
    /// Hidden until a panel shows the icon, for a while ([`Event::AwaitTray`]).
    AwaitTray,
}

/// Started by the system (`autostart`), only the tray icon, whatever Start in fullscreen says (FR-014b);
/// a panel that is not there yet is waited for (compatibility FR-029). Without an icon the window opens.
pub fn start(autostart: bool, tray_shown: bool, tray_waits: bool) -> Start {
    match (autostart, tray_shown, tray_waits) {
        (true, _, true) => Start::AwaitTray,
        (true, true, false) => Start::Hidden,
        _ => Start::Window,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The window was made, at start or again out of the tray.
    Opened,
    /// A title bar button, the close request or the snap layouts flyout's click.
    Action(Action),
    /// The pointer on the maximize button while the system owns it (FR-011).
    SnapHover(bool),
    SnapPress(bool),
    /// Fullscreen asked on or off: the start mode, F11, Esc, or the toggle once read (FR-007).
    Fullscreen(bool),
    /// Esc closes the open panel (FR-007).
    ClosePanels,
    /// Esc over the sheet of this panel: the panel closes its sheet (recording FR-017).
    SheetEscaped(Panel),
    /// The window comes on screen.
    Show(Showing),
    /// Started with the system, hidden, before the desktop's panel: the window opens if none comes
    /// in time (compatibility FR-029).
    AwaitTray,
    /// The tray icon shows: a start that waited for it stays there.
    TrayShown,
    Focused(bool),
    Resized,
    Moved,
    /// The display scale changed.
    Scale(f64),
    /// The video thread's second came: the monitor's refresh is read while unknown (on Wayland the
    /// window has no monitor when it is made, and no `Moved` follows).
    MonitorCheck,
    /// The system asks for a frame.
    Redraw,
    /// The pointer moved, in physical pixels; `resizable`: neither maximized nor fullscreen.
    Pointer {
        position: (f64, f64),
        size: (u32, u32),
        scale: f64,
        resizable: bool,
    },
    /// Another pointer event reached Slint: its shape may have changed.
    PointerSeen,
    /// The left button pressed while the pointer is on an edge.
    ResizePress,
    /// The loop is about to wait; `animating`: Slint has an animation running.
    Idle {
        animating: bool,
    },
    Tick,
    /// The app quits.
    Exiting,
    /// A UI update ran: `sent` when an image or a scene went to the video thread; `animating`
    /// when one of its timers started an animation.
    Drawn {
        sent: bool,
        animating: bool,
    },
    /// The window's place, read to be saved.
    Placed(Placed),
    /// The window is on another monitor: its refresh interval, and the one the monitor reports
    /// (`None` when unknown).
    Refresh {
        refresh: Duration,
        monitor: Option<Duration>,
    },
    /// The window could not be hidden (Wayland): it goes instead (research R11).
    Unhidable {
        fullscreen: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// The window is new: the UI's scale and size, the grab hands, the snap layouts flyout and the
    /// monitor's refresh.
    Attach,
    Minimize,
    ToggleMaximize,
    StartMove,
    /// Reads whether the window is fullscreen, to toggle it.
    ReadFullscreen,
    /// Hides the window in the tray, its video thread too.
    Hide,
    SnapHover(bool),
    SnapPress(bool),
    /// The video thread holds its presents until the next size reaches it.
    HoldPresents,
    /// Asks the system for fullscreen on or off.
    ApplyFullscreen(bool),
    ClosePanels,
    /// Updates the UI and hands it to the video thread with the scene when either changed.
    Draw {
        backdrop: Look,
        edge: Option<Edge>,
    },
    Show(Showing),
    /// Tells the video thread whether the window is on screen (research R9).
    UpdateShown,
    /// The UI takes the window's size, and the maximize button its state.
    Size,
    /// The UI takes the window's size again and its place is read to be saved.
    Settle,
    /// Its place is read to be saved, before the window goes.
    ReadPlacement,
    /// The window moved: the video thread is told and the monitor's refresh read.
    Moved,
    Scale(f64),
    /// Reads the monitor's refresh if no monitor is known yet.
    ReadMonitor,
    /// The pointer's shape from the edge and the UI's own.
    Cursor(Option<Edge>),
    DragResize(Edge),
    Redraw,
    /// The window goes: what is tied to it is let go and the UI forgets the pointer.
    Forget,
    /// The app quits: the snap layouts flyout lets go of the window.
    Detach,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Where the window is (FR-012).
    Placement(Placed),
}

impl Apply for Edit {
    fn apply(&self, settings: &mut Settings) {
        match self {
            Self::Placement(placed) => placement::save(placed, &mut settings.window),
        }
    }
}

type Outs = Vec<Out<Command, Edit>>;

#[derive(Debug)]
pub struct Window {
    /// The window exists, with its video thread.
    open: bool,
    /// Hidden in the tray on Wayland, the window was destroyed; showing makes a new one, back in
    /// fullscreen if it was (research R11).
    gone: bool,
    reopen_fullscreen: bool,
    /// The window moved or resized since the placement was last saved.
    placement_changed: bool,
    /// The video thread holds its presents until the next size reaches it.
    awaiting_size: bool,
    /// When to ask the system to leave fullscreen ([`Window::set_fullscreen`]).
    leave_at: Option<Instant>,
    /// When a start that waits for the desktop's panel opens the window instead
    /// ([`Event::AwaitTray`]).
    tray_by: Option<Instant>,
    /// The edge or corner under the pointer, where a press resizes the window.
    edge: Option<Edge>,
    /// When the UI was last handed over and the monitor's refresh interval: animations redraw at
    /// most once per refresh.
    last_ui: Instant,
    refresh: Duration,
    /// The refresh interval the monitor reports, for the latency estimate; `None` when unknown.
    monitor_refresh: Option<Duration>,
    /// The UI waits for its next refresh: an animation runs, or an update was not due yet.
    ui_waits: bool,
}

impl Window {
    pub fn new(now: Instant) -> Self {
        Self {
            open: false,
            gone: false,
            reopen_fullscreen: false,
            placement_changed: false,
            awaiting_size: false,
            leave_at: None,
            tray_by: None,
            edge: None,
            last_ui: now,
            refresh: DEFAULT_REFRESH,
            monitor_refresh: None,
            ui_waits: false,
        }
    }

    /// Draws with what the settings put around the video (the backdrop's [`Look`]).
    fn draw(&self, ctx: &Ctx) -> Out<Command, Edit> {
        Out::Do(Command::Draw {
            backdrop: Look::from(&ctx.settings.preview),
            edge: self.edge,
        })
    }

    fn due(&self, now: Instant) -> bool {
        now >= self.last_ui + self.refresh
    }

    /// Borderless fullscreen on the monitor the window is on (research R5); leaving it returns to
    /// the window's state before, maximized, snapped or neither.
    ///
    /// Leaving waits two refreshes with the video thread holding its presents, so a frame of the
    /// fullscreen size already queued by the driver reaches the compositor before the change: on
    /// Wayland a frame of the old size after it made KWin put the window off its place.
    fn set_fullscreen(&mut self, on: bool, now: Instant) -> Outs {
        if !self.open {
            return Vec::new();
        }
        if !on {
            if self.leave_at.is_some() {
                return Vec::new();
            }
            self.leave_at = Some(now + 2 * self.refresh);
            return vec![Out::Do(Command::HoldPresents)];
        }
        self.apply_fullscreen(true)
    }

    /// Asks the system for the change; see [`Window::set_fullscreen`].
    fn apply_fullscreen(&mut self, on: bool) -> Outs {
        self.leave_at = None;
        if !on {
            // Held again from there: the first present after the change must have the new size.
            self.awaiting_size = true;
        }
        self.edge = None;
        vec![Out::Do(Command::ApplyFullscreen(on)), Out::Do(Command::Cursor(None))]
    }

    /// Hides the window in the tray, or quits without a tray (recording T020 finishes a recording
    /// first).
    fn close(&mut self, ctx: &Ctx) -> Outs {
        if !ctx.facts.tray_shown {
            return vec![Out::Tell(Note::QuitAsked)];
        }
        // The preview and the screens-on rule hear it once the window is hidden.
        log::info!("window hidden in the tray");
        vec![Out::Tell(Note::WindowHidden), Out::Do(Command::Hide)]
    }

    /// The window could not be hidden: its placement is saved and it goes.
    fn destroy(&mut self, fullscreen: bool) -> Outs {
        let mut outs = Vec::new();
        if std::mem::take(&mut self.placement_changed) {
            outs.push(Out::Do(Command::ReadPlacement));
        }
        self.reopen_fullscreen = fullscreen && self.leave_at.is_none();
        self.open = false;
        self.gone = true;
        self.edge = None;
        self.awaiting_size = false;
        self.leave_at = None;
        outs.push(Out::Do(Command::Forget));
        outs.push(Out::Tell(Note::WindowGone));
        outs
    }

    fn show(&mut self, showing: Showing, ctx: &Ctx) -> Outs {
        let now = ctx.now;
        self.tray_by = None;
        let mut outs = Vec::new();
        match showing {
            Showing::Start => outs.push(self.draw(ctx)),
            Showing::Reopen => {
                self.gone = false;
                if std::mem::take(&mut self.reopen_fullscreen) {
                    outs.extend(self.set_fullscreen(true, now));
                }
                outs.push(self.draw(ctx));
            }
            Showing::Again => {}
        }
        outs.push(Out::Do(Command::Show(showing)));
        outs.push(Out::Tell(Note::WindowShown));
        outs
    }
}

impl Logic for Window {
    type Event = Event;
    type Command = Command;
    type Edit = Edit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        let now = ctx.now;
        match event {
            Event::Opened => {
                self.open = true;
                vec![Out::Do(Command::Attach)]
            }
            Event::Action(action) => {
                if !self.open {
                    return Vec::new();
                }
                let mut outs = match action {
                    Action::Close => self.close(ctx),
                    Action::Minimize => vec![Out::Do(Command::Minimize)],
                    Action::ToggleMaximize => vec![Out::Do(Command::ToggleMaximize)],
                    Action::ToggleFullscreen => vec![Out::Do(Command::ReadFullscreen)],
                    Action::StartMove => vec![Out::Do(Command::StartMove)],
                };
                outs.push(Out::Do(Command::Redraw));
                outs
            }
            Event::SnapHover(on) => vec![Out::Do(Command::SnapHover(on)), Out::Do(Command::Redraw)],
            Event::SnapPress(on) => vec![Out::Do(Command::SnapPress(on)), Out::Do(Command::Redraw)],
            Event::Fullscreen(on) => self.set_fullscreen(on, now),
            Event::ClosePanels => vec![Out::Do(Command::ClosePanels)],
            Event::SheetEscaped(panel) => vec![Out::Tell(Note::SheetEscaped(panel))],
            Event::Show(showing) => self.show(showing, ctx),
            Event::AwaitTray => {
                self.tray_by = Some(now + TRAY_WAIT);
                Vec::new()
            }
            Event::TrayShown => {
                if self.tray_by.take().is_some() {
                    log::info!("the panel came: the start stays in the tray");
                }
                Vec::new()
            }
            Event::Focused(focused) => {
                // Where event notices go (FR-027): the app's balloon while focused.
                log::info!("window focus {focused}");
                let mut outs = vec![Out::Tell(Note::WindowFocus(focused))];
                // Where minimizing cannot be read (Wayland), focus is the sign the window is back.
                if focused {
                    outs.push(Out::Do(Command::UpdateShown));
                    outs.push(Out::Tell(Note::WindowShown));
                }
                outs
            }
            Event::Resized => {
                self.placement_changed = true;
                let mut outs = vec![
                    Out::Do(Command::UpdateShown),
                    Out::Tell(Note::WindowShown),
                    Out::Do(Command::Size),
                ];
                // Paced as other UI images: each size is a new image, texture and surface setup.
                // Not when the video thread holds its presents for this size.
                if std::mem::take(&mut self.awaiting_size) || self.due(now) {
                    outs.push(self.draw(ctx));
                } else {
                    outs.push(Out::Do(Command::Redraw));
                }
                outs
            }
            Event::Moved => {
                self.placement_changed = true;
                vec![Out::Do(Command::Moved)]
            }
            Event::Scale(scale) => vec![Out::Do(Command::Scale(scale))],
            Event::MonitorCheck => vec![Out::Do(Command::ReadMonitor)],
            // Paced to the refresh as at `Idle`, which draws it later when not due yet.
            Event::Redraw => {
                if self.due(now) {
                    vec![self.draw(ctx)]
                } else {
                    Vec::new()
                }
            }
            Event::Pointer {
                position,
                size,
                scale,
                resizable,
            } => {
                self.edge = frame::resize_direction(size, scale, position, resizable);
                vec![Out::Do(Command::Cursor(self.edge))]
            }
            Event::PointerSeen => vec![Out::Do(Command::Cursor(self.edge))],
            Event::ResizePress => self
                .edge
                .map(|edge| Out::Do(Command::DragResize(edge)))
                .into_iter()
                .collect(),
            Event::Idle { animating } => {
                let mut outs = Vec::new();
                // Read again once the change's events are handled: the shadow's hidden row comes
                // and goes with a maximize after its `Resized` (research R5). On Windows,
                // maximizing sends `Moved` before the window reports it maximized.
                if self.open && std::mem::take(&mut self.placement_changed) {
                    outs.push(Out::Do(Command::Settle));
                }
                // At most one UI image per refresh (research R3), also for input: each image is
                // uploaded by the video thread, and pointer moves alone asked for hundreds a
                // second.
                let due = self.due(now);
                self.ui_waits = animating || !due;
                if due {
                    outs.push(self.draw(ctx));
                }
                outs
            }
            Event::Tick => {
                let mut outs = Vec::new();
                if self.leave_at.is_some_and(|at| now >= at) {
                    outs.extend(self.apply_fullscreen(false));
                }
                if self.tray_by.is_some_and(|at| now >= at) {
                    self.tray_by = None;
                    log::info!("no panel in {} s: the window opens", TRAY_WAIT.as_secs());
                    outs.push(Out::Tell(Note::TrayMissing));
                }
                outs
            }
            Event::Exiting => vec![Out::Do(Command::Detach)],
            Event::Drawn { sent, animating } => {
                if sent {
                    self.last_ui = now;
                }
                // A timer fired in the update may have started an animation (the chrome hiding):
                // its first frame was just drawn.
                self.ui_waits |= animating;
                Vec::new()
            }
            Event::Placed(placed) => {
                if placed.savable() {
                    vec![Out::Save(Edit::Placement(placed))]
                } else {
                    Vec::new()
                }
            }
            Event::Refresh { refresh, monitor } => {
                self.refresh = refresh;
                self.monitor_refresh = monitor;
                Vec::new()
            }
            Event::Unhidable { fullscreen } => self.destroy(fullscreen),
        }
    }

    /// The fullscreen leave deadline, the wait for the panel, and the next refresh while the UI
    /// waits for it.
    fn next_wake(&self) -> Option<Instant> {
        let ui = self.ui_waits.then(|| self.last_ui + self.refresh);
        [self.leave_at, self.tray_by, ui].into_iter().flatten().min()
    }

    fn publish(&self, facts: &mut Facts) {
        facts.window_gone = self.gone;
        facts.window_edge = self.edge.is_some();
        facts.monitor_refresh = self.monitor_refresh;
    }
}

#[cfg(test)]
mod tests;
