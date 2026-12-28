//! The preview's executor: the device monitor and its re-reads, the preview's session in the
//! source hub, the camera access read for each event, and the toolbar.

use capture::Access;

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;
use crate::services::sources::{Acquired, Consumer};

/// The camera privacy switch (research R6): read for each preview event, and by the sessions for
/// their error mapping.
pub fn camera_access() -> Access {
    match platform::access(platform::Capability::Camera) {
        platform::Access::Allowed => Access::Allowed,
        platform::Access::Denied => Access::Denied,
        platform::Access::Unknown => Access::Unknown,
    }
}

/// The format a camera of the older Windows interface has now, as the capture crate takes it.
pub fn current_format(device_id: &str) -> Option<capture::mode::Signal> {
    platform::camera_current_format(device_id).map(|format| capture::mode::Signal {
        width: format.width,
        height: format.height,
        fps: (10_000_000, format.interval_100ns),
    })
}

#[derive(Default)]
pub struct Io {
    /// The device monitor, unless the test video plays or GStreamer cannot start.
    monitor: Option<capture::Monitor>,
    /// The device the preview holds in the hub.
    held: Option<String>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("monitor", &self.monitor.is_some())
            .field("held", &self.held)
            .finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::StartMonitor => return self.start(shared),
            Command::RestartMonitor => {
                self.monitor = None;
                return self.start(shared);
            }
            Command::StopMonitor => {
                if let Some(mut monitor) = self.monitor.take() {
                    monitor.stop();
                }
            }
            Command::Relist { timer } => {
                if let Some(monitor) = &self.monitor {
                    let proxy = shared.proxy.clone();
                    monitor.relist(move |devices| {
                        let _ = proxy.send_event(Event::Relisted { devices, timer });
                    });
                }
            }
            Command::Added(device) => {
                shared.sources.added(&device);
            }
            Command::Open {
                device,
                mode,
                range,
                session,
            } => {
                // The session closes unless the recording or the live keeps it (recording research R1).
                if let Some(previous) = self.held.take() {
                    shared.sources.release(&previous, Consumer::Preview);
                }
                let acquired = shared.sources.acquire(&device, &mode, range, Consumer::Preview);
                self.held = Some(device.id);
                let joined = match acquired {
                    Acquired::Joined { seen, .. } => Some(seen),
                    Acquired::Opened { .. } => None,
                };
                return vec![Event::Acquired {
                    session,
                    number: acquired.number(),
                    joined,
                }];
            }
            Command::Close => {
                if let Some(previous) = self.held.take() {
                    shared.sources.release(&previous, Consumer::Preview);
                }
            }
            Command::SetRange(range) => {
                if let Some(held) = &self.held {
                    shared.sources.set_range(held, range);
                }
            }
            Command::ShowRange { choice, in_use } => {
                ui::show_range(&shared.ui.app, choice, in_use);
                shared.request_redraw();
            }
            Command::ShowButton(button) => ui::show_button(&shared.ui.app, button),
            Command::ShowToolbar(toolbar) => {
                if ui::show_toolbar(&shared.ui.app, &toolbar) {
                    shared.request_redraw();
                }
            }
            Command::ShowMenus(menus) => {
                ui::show_menus(&shared.ui.app, &menus);
                shared.request_redraw();
            }
            Command::Stats(line) => {
                if shared.stats {
                    crate::render::print_stats(&line);
                }
            }
        }
        Vec::new()
    }

    /// Starts the device monitor: its events reach the preview. On failure the video area shows
    /// the shell's No source.
    fn start(&mut self, shared: &mut Shared) -> Vec<Event> {
        let proxy = shared.proxy.clone();
        match capture::Monitor::start(current_format, move |event| {
            let _ = proxy.send_event(Event::Monitor(event));
        }) {
            Ok(monitor) => {
                self.monitor = Some(monitor);
                Vec::new()
            }
            Err(err) => {
                log::error!("device monitor unavailable: {err}");
                shared.ui.app.set_preview_state("no-source".into());
                vec![Event::MonitorFailed]
            }
        }
    }
}
