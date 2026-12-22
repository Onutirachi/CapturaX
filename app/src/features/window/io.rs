//! The window's executor: winit's window calls, the snap layouts flyout, the app's own grab hands,
//! the monitor's refresh, and the UI's updates handed to the video thread with the scene.

pub mod cursor;

use std::sync::Arc;
use std::time::Duration;

use slint::ComponentHandle;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window};

use self::cursor::GrabCursors;
use super::logic::{Command, Event, Placed, Pointer, Rect, Showing, frame, placement};
use super::ui;
use crate::features::Shared;
use crate::present_log::{self, Event as LogEvent, Stage};
use crate::render::Scene;
use crate::ui::{Menus, Theme as UiTheme, WindowState};
use platform::snap::{self, ButtonRect, Snap, SnapEvent};

/// What is tied to the window: handles, and the last values given to the system and the video
/// thread, so a value is set only when it changed.
#[derive(Default)]
pub struct Io {
    /// The snap layouts flyout's hold on the window (FR-011, Windows 11) and the maximize button's
    /// rectangle it was last given.
    snap: Option<Snap>,
    snap_button: Option<ButtonRect>,
    /// The monitor the refresh interval was read from, and that interval.
    monitor: Option<MonitorHandle>,
    refresh: Option<Duration>,
    /// The pointer's shape last set on the window; `None` after the window or the hands changed.
    cursor: Option<Pointer>,
    /// The app's own grab hands for the window's scale, where the system has none.
    grab_cursors: Option<GrabCursors>,
    /// Where the window was snapped when it entered fullscreen: leaving puts it back there, since
    /// winit restores the place before the snap (FR-025, research R10).
    snapped_rect: Option<platform::Rect>,
    /// The scene last handed to the video thread.
    scene: Option<Scene>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("snap", &self.snap.is_some())
            .field("refresh", &self.refresh)
            .field("cursor", &self.cursor)
            .finish_non_exhaustive()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let window = shared.window.cloned();
        match command {
            Command::Attach => return window.map(|w| self.attach(&w, shared)).unwrap_or_default(),
            Command::Draw { backdrop, edge } => {
                let Some(video) = shared.video else {
                    return Vec::new();
                };
                shared.ui.update_timers();
                let image = shared.ui.draw_if_needed();
                if let Some(image) = &image
                    && image.language
                {
                    present_log::stage(Stage::Draw, image.draw_ms, shared.stats);
                }
                let ui = &shared.ui;
                let dark = ui.app.global::<UiTheme>().get_dark();
                let size = ui.size();
                let scene = Scene {
                    video: ui.video_area(),
                    backdrop: if backdrop.black { [0.0; 3] } else { ui.backdrop() },
                    watermark: backdrop.watermark(dark),
                    shadow: [ui.scale(), backdrop.shadow_strength(dark)],
                    shadow_ambient: backdrop.shadow_ambient,
                    ambient: backdrop.ambient,
                    ambient_intensity: f32::from(backdrop.ambient_intensity) / 100.0,
                    size: (size.width, size.height),
                };
                let sent = image.is_some() || self.scene != Some(scene);
                if sent {
                    if image.is_some()
                        && let Some((label, started)) = shared.ui.take_switch()
                    {
                        log::info!("{label} {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
                    }
                    video.inbox().send_ui(image, scene);
                    self.scene = Some(scene);
                }
                if let Some(w) = &window {
                    self.sync_snap_button(w, shared);
                    self.set_cursor(w, edge, shared);
                }
                let animating = shared.ui.has_active_animations();
                return vec![Event::Drawn { sent, animating }];
            }
            Command::Settle => {
                if let Some(w) = &window {
                    shared.ui.set_size(platform::drawn_size(w));
                    return self.read_placement(w, shared);
                }
            }
            Command::ReadPlacement => {
                if let Some(w) = &window {
                    return self.read_placement(w, shared);
                }
            }
            Command::Moved => {
                if let Some(video) = shared.video {
                    video.inbox().window_moved();
                }
                if let Some(w) = &window {
                    return self.read_refresh(w, shared).into_iter().collect();
                }
            }
            Command::ReadMonitor => {
                if self.monitor.is_none()
                    && let Some(w) = &window
                {
                    return self.read_refresh(w, shared).into_iter().collect();
                }
            }
            Command::ReadFullscreen => {
                if let Some(w) = &window {
                    return vec![Event::Fullscreen(w.fullscreen().is_none())];
                }
            }
            Command::Hide => {
                if let Some(w) = &window {
                    w.set_visible(false);
                    shared.inbox.set_shown(false);
                    if let Some(video) = shared.video {
                        video.set_visible(false);
                    }
                    // Wayland cannot hide a window: it stayed on screen, frozen. It goes instead
                    // (research R11).
                    if w.is_visible().is_none() {
                        return vec![Event::Unhidable {
                            fullscreen: w.fullscreen().is_some(),
                        }];
                    }
                }
            }
            command => {
                if let Some(w) = &window {
                    self.act(command, w, shared);
                }
                // Without a window, the event loop is not needed either.
            }
        }
        Vec::new()
    }

    /// The commands that only act on the window.
    fn act(&mut self, command: Command, w: &Arc<Window>, shared: &mut Shared) {
        match command {
            Command::Minimize => w.set_minimized(true),
            Command::ToggleMaximize => w.set_maximized(!w.is_maximized()),
            Command::StartMove => {
                // A maximized window restores under the pointer: the system does it.
                if let Err(err) = w.drag_window() {
                    log::warn!("window move: {err}");
                }
            }
            Command::SnapHover(on) => shared.ui.app.global::<WindowState>().set_max_hover(on),
            Command::SnapPress(on) => shared.ui.app.global::<WindowState>().set_max_pressed(on),
            Command::HoldPresents => {
                if let Some(video) = shared.video {
                    video.inbox().hold_for_resize();
                }
            }
            Command::ApplyFullscreen(on) => self.apply_fullscreen(w, on, shared),
            Command::ClosePanels => {
                let app = &shared.ui.app;
                app.set_settings_open(false);
                app.set_record_open(false);
                app.set_stream_open(false);
            }
            Command::Show(showing) => {
                if showing == Showing::Again
                    && let Some(video) = shared.video
                {
                    video.set_visible(true);
                }
                w.set_visible(true);
                if showing == Showing::Again {
                    w.set_minimized(false);
                }
                shared.inbox.set_shown(ui::on_screen(w));
                // Out of the tray or the taskbar, then to the front where the platform allows it
                // (winit's focus needs a visible, restored window; on Wayland the activation token
                // of the click that asked for it, research R15).
                if showing != Showing::Start {
                    platform::raise_window(w);
                }
                if showing == Showing::Again {
                    w.request_redraw();
                }
            }
            // Where the system does not say, the window counts as on screen.
            Command::UpdateShown => shared.inbox.set_shown(ui::on_screen(w)),
            Command::Size => {
                shared.ui.set_size(platform::drawn_size(w));
                shared.ui.app.global::<WindowState>().set_maximized(w.is_maximized());
            }
            Command::Scale(scale) => {
                shared.ui.set_scale(scale as f32);
                self.make_grab_cursors(shared.event_loop, scale);
                w.request_redraw();
            }
            Command::Cursor(edge) => self.set_cursor(w, edge, shared),
            Command::DragResize(edge) => {
                if let Err(err) = w.drag_resize_window(ui::resize_direction(edge)) {
                    log::warn!("window resize: {err}");
                }
            }
            Command::Redraw => w.request_redraw(),
            Command::Forget => {
                self.snap = None;
                self.snap_button = None;
                self.monitor = None;
                self.snapped_rect = None;
                self.scene = None;
                shared.ui.app.global::<WindowState>().set_fullscreen(false);
                shared.ui.window_gone();
            }
            Command::Detach => self.snap = None,
            Command::Attach
            | Command::Draw { .. }
            | Command::Settle
            | Command::ReadPlacement
            | Command::Moved
            | Command::ReadMonitor
            | Command::ReadFullscreen
            | Command::Hide => {}
        }
    }

    /// A new window: the UI's scale and size, the grab hands for its scale, the snap layouts
    /// flyout and the monitor's refresh.
    fn attach(&mut self, w: &Arc<Window>, shared: &mut Shared) -> Vec<Event> {
        shared.ui.set_scale(w.scale_factor() as f32);
        shared.ui.set_size(platform::drawn_size(w));
        platform::follow_dpi_rect(w);
        self.cursor = None;
        self.make_grab_cursors(shared.event_loop, w.scale_factor());
        let proxy = shared.proxy.clone();
        self.snap = Some(snap::attach(w, move |event| {
            let _ = proxy.send_event(match event {
                SnapEvent::Hover(on) => Event::SnapHover(on),
                SnapEvent::Press(on) => Event::SnapPress(on),
                SnapEvent::Click => Event::Action(super::logic::Action::ToggleMaximize),
            });
        }));
        self.read_refresh(w, shared).into_iter().collect()
    }

    /// Reads the refresh interval of the monitor the window is on, when it is another monitor:
    /// reading it is slow on Windows, and a window move sends many events.
    fn read_refresh(&mut self, w: &Window, shared: &Shared) -> Option<Event> {
        let monitor = w.current_monitor();
        if monitor == self.monitor {
            return None;
        }
        self.monitor = monitor;
        let reported = self
            .monitor
            .as_ref()
            .and_then(MonitorHandle::refresh_rate_millihertz)
            .filter(|r| *r > 0)
            .map(|mhz| Duration::from_secs_f64(1000.0 / f64::from(mhz)));
        let refresh = reported.or(self.refresh).unwrap_or(super::logic::DEFAULT_REFRESH);
        self.refresh = Some(refresh);
        // The video thread presents UI changes between slow video frames when a refresh fits
        // (research R16).
        shared.inbox.set_refresh(refresh);
        Some(Event::Refresh {
            refresh,
            monitor: reported,
        })
    }

    /// Where the window is, to be saved (FR-012): not read while fullscreen or minimized.
    fn read_placement(&mut self, w: &Window, shared: &Shared) -> Vec<Event> {
        let size = w.inner_size();
        let mut placed = Placed {
            fullscreen: w.fullscreen().is_some(),
            minimized: w.is_minimized(),
            maximized: w.is_maximized(),
            size: (size.width, size.height),
            scale: w.scale_factor(),
            // None where the OS does not give it (Wayland).
            position: w.outer_position().ok().map(|p| (p.x, p.y)),
            monitor: None,
        };
        if !placed.savable() {
            return Vec::new();
        }
        let mut events: Vec<Event> = self.read_refresh(w, shared).into_iter().collect();
        placed.monitor = self.monitor.as_ref().and_then(MonitorHandle::name);
        events.push(Event::Placed(placed));
        events
    }

    /// Asks the system for fullscreen on or off; leaving puts a snapped window back where it was.
    fn apply_fullscreen(&mut self, w: &Window, on: bool, shared: &mut Shared) {
        present_log::event(LogEvent::Fullscreen(on));
        if on {
            if w.fullscreen().is_none() {
                self.snapped_rect = platform::arranged_rect(w);
            }
            platform::set_fullscreen_frame(w, true);
        } else if let Some(video) = shared.video {
            // Held again from here: the first present after the change must have the new size.
            video.inbox().hold_for_resize();
        }
        w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        if !on {
            platform::set_fullscreen_frame(w, false);
            // After winit's own restore, which ran inside set_fullscreen on this thread.
            if let Some(rect) = self.snapped_rect.take() {
                platform::set_outer_rect(w, rect);
            }
        }
        shared.ui.app.global::<WindowState>().set_fullscreen(on);
    }

    /// Hands the maximize button's rectangle, as just laid out, to the snap layouts flyout
    /// (FR-011). None in fullscreen (no title bar) and while a menu is open (it takes every click).
    fn sync_snap_button(&mut self, w: &Window, shared: &Shared) {
        let Some(snap) = &self.snap else {
            return;
        };
        let app = &shared.ui.app;
        let shown = w.fullscreen().is_none() && !app.global::<Menus>().get_open();
        let button = shown
            .then(|| {
                let laid = Rect {
                    x: app.get_max_button_x(),
                    y: app.get_max_button_y(),
                    width: u32::try_from(app.get_max_button_width()).unwrap_or(0),
                    height: u32::try_from(app.get_max_button_height()).unwrap_or(0),
                };
                frame::snap_button(laid, w.scale_factor(), !w.is_maximized())
            })
            .flatten()
            .map(|r| {
                (
                    PhysicalPosition::new(r.x, r.y),
                    winit::dpi::PhysicalSize::new(r.width, r.height),
                )
            });
        if button == self.snap_button {
            return;
        }
        snap.set_button(button);
        self.snap_button = button;
        if button.is_none() {
            let state = app.global::<WindowState>();
            state.set_max_hover(false);
            state.set_max_pressed(false);
        }
    }

    /// Sets the pointer's shape from the resize edge and the UI's `pointer-cursor` (the bubbles'
    /// grab hands, research R8), which Slint does not pass to the window. After each pointer event
    /// and each UI update, so a change from a timer (the chrome hiding) is seen too.
    fn set_cursor(&mut self, w: &Window, edge: Option<frame::Edge>, shared: &Shared) {
        let pointer = frame::cursor(edge, shared.ui.app.get_pointer_cursor());
        if Some(pointer) == self.cursor {
            return;
        }
        self.cursor = Some(pointer);
        let icon = ui::cursor_icon(pointer);
        match self.grab_cursors.as_ref().and_then(|c| c.pick(icon)) {
            Some(own) => w.set_cursor(own),
            None => w.set_cursor(icon),
        }
    }

    /// Makes the app's grab hands for the window's scale when it changed (none where the system
    /// draws its own), so the next cursor update sets the shape again.
    fn make_grab_cursors(&mut self, event_loop: Option<&ActiveEventLoop>, scale: f64) {
        if self.grab_cursors.as_ref().is_some_and(|c| c.scale() == scale) {
            return;
        }
        let Some(event_loop) = event_loop else {
            log::warn!("grab cursors for scale {scale}: no event loop");
            return;
        };
        self.grab_cursors = GrabCursors::new(event_loop, scale);
        self.cursor = None;
    }
}

/// Creates the window, hidden, at the saved placement fitted to the monitors connected now
/// (FR-012; plan.md, start sequence step 5).
pub fn create_window(
    event_loop: &ActiveEventLoop,
    saved: &settings::WindowSettings,
    title: &str,
) -> anyhow::Result<Arc<Window>> {
    let handles: Vec<MonitorHandle> = event_loop.available_monitors().collect();
    let primary = event_loop
        .primary_monitor()
        .and_then(|p| handles.iter().position(|m| *m == p))
        .unwrap_or(0);
    let monitors: Vec<placement::Monitor> = handles.iter().map(ui::describe).collect();
    let placed = placement::fit(saved, &monitors, primary);
    log::info!("window placement {placed:?}");
    // Logical size at the chosen monitor's scale: winit converts it with the scale of the
    // monitor the window is created on, also on Wayland where the scale is not known yet.
    let scale = placed.monitor.map_or(1.0, |i| monitors[i].scale);
    let size = LogicalSize::new(f64::from(placed.size.0) / scale, f64::from(placed.size.1) / scale);
    let mut attrs = Window::default_attributes()
        .with_title(title)
        .with_visible(false)
        .with_decorations(false)
        .with_inner_size(size)
        .with_maximized(placed.maximized)
        .with_min_inner_size(LogicalSize::new(settings::MIN_WIDTH, settings::MIN_HEIGHT))
        .with_window_icon(crate::icon::window_icon());
    if let Some((x, y)) = placed.position {
        attrs = attrs.with_position(PhysicalPosition::new(x, y));
    }
    Ok(Arc::new(event_loop.create_window(platform::window_attributes(attrs))?))
}
