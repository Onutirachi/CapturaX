//! The live's executor (direct link T026; code structure T038): the port bound and the server
//! started on it, with the number its events carry; the live `Recorder` built on the server's
//! input; the router keeper and the cleanup of an earlier run's openings; the footer, the dock
//! and the live bubble shown; and the Stream panel ([`super::panel`]). `App` attaches the sources
//! to [`Io::recorder`] and prints the `[live]` line from [`Io::running`] until the source glue and
//! the taps leave it.

use std::thread::JoinHandle;

use ::live::server::{BindError, Config, Server, ServerStats};
use record::pipeline::Recorder;
use slint::Global as _;

use super::logic::{Command, Event, Shown};
use super::router;
use crate::core::Msg;
use crate::features::Shared;
use crate::panels::audio::AudioUi;
use crate::panels::running::Running;
use crate::ui::Stream;

/// The live's handles.
#[derive(Default)]
pub struct Io {
    /// The server and the number its events carry, from the bind to `StopServer`.
    server: Option<(u64, Server)>,
    running: Option<Running>,
    /// The live's router openings, from Go live to its end (FR-016).
    router: Option<router::Keeper>,
    /// The thread that last talked to the router (an earlier run's openings, or the live before):
    /// the next live's openings wait for it.
    router_before: Option<JoinHandle<()>>,
    /// The last number given to a server or a pipeline.
    serial: u64,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("server", &self.server.as_ref().map(|(serial, _)| serial))
            .field("running", &self.running.as_ref().map(Running::serial))
            .field("router", &self.router.is_some())
            .field("serial", &self.serial)
            .finish()
    }
}

impl Io {
    /// The live `Recorder` that runs; none while an Apply changes it.
    pub fn recorder(&self) -> Option<&Recorder> {
        self.running.as_ref().map(Running::recorder)
    }

    /// The pipeline that runs, with its `[live]` line's plan and clock.
    pub fn running(&mut self) -> Option<&mut Running> {
        self.running.as_mut()
    }

    /// The server's numbers, while it holds the port.
    pub fn server_stats(&self) -> Option<ServerStats> {
        self.server.as_ref().map(|(_, server)| server.stats())
    }

    /// The chunks the server has sent, for the sleep check.
    pub fn chunks(&self) -> u64 {
        self.server_stats().map_or(0, |stats| stats.chunks)
    }

    /// The live's server holds the port.
    pub fn bound(&self) -> bool {
        self.server.is_some()
    }

    /// The pages show "Window minimized" over the last frame, or the live again (FR-007).
    pub fn set_minimized(&self, minimized: bool) {
        if let Some((_, server)) = &self.server {
            server.set_minimized(minimized);
        }
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    pub fn set_viewer_limit(&self, limit: u32) {
        if let Some((_, server)) = &self.server {
            server.set_viewer_limit(limit);
        }
    }

    /// Whether `event` is still for this executor: an old server's or pipeline's is left out.
    pub fn current(&self, event: &Event) -> bool {
        match event {
            Event::Server { serial, event } => {
                let current = self.server.as_ref().is_some_and(|(s, _)| s == serial);
                if !current {
                    log::debug!("live: {event:?} of an old server left out");
                }
                current
            }
            Event::Recorder { serial, event } => {
                let current = self.running.as_ref().is_some_and(|running| running.serial() == *serial);
                if !current {
                    log::debug!("live: {event:?} of an old pipeline left out");
                }
                current
            }
            _ => true,
        }
    }

    /// Does what the command asks; returns the events it produced at once.
    pub fn run(&mut self, command: Command, shared: &mut Shared<'_>) -> Vec<Event> {
        match command {
            Command::StartServer {
                port,
                password,
                viewer_limit,
                look,
            } => return vec![self.start_server(port, password, viewer_limit, look, shared)],
            Command::Build {
                video,
                lower,
                encoder,
                bitrate,
                tracks,
                kind,
            } => {
                let Some((_, server)) = &self.server else {
                    return vec![Event::SourceError("no source".into())];
                };
                let plan = super::logic::plan(&video, lower, encoder, bitrate, tracks, server.input());
                log::info!(
                    "live: plan {}x{}@{} from {}x{}, {} kb/s, {} audio source(s), {}",
                    plan.width,
                    plan.height,
                    plan.fps,
                    video.width,
                    video.height,
                    plan.bitrate_kbps,
                    plan.sources.len(),
                    encoder.element
                );
                self.serial += 1;
                let serial = self.serial;
                let proxy = shared.proxy.clone();
                match Running::start(serial, plan, kind, shared.stats, move |event| {
                    let _ = proxy.send_event(Msg::Live(Event::Recorder { serial, event }));
                }) {
                    Ok(running) => self.running = Some(running),
                    Err(e) => return vec![Event::BuildFailed(e)],
                }
            }
            Command::Drop => self.drop_pipeline(),
            Command::OpenRouter { port } => return vec![Event::RouterStarted(self.start_keeper(port, shared))],
            Command::RemoveOpenings => {
                if let Some(keeper) = self.router.take() {
                    self.router_before = Some(keeper.stop());
                }
            }
            Command::Restart { password, look } => {
                if let Some((_, server)) = &self.server {
                    server.restart(password, look);
                }
            }
            Command::StopServer => {
                if let Some(event) = self.stop_server(shared) {
                    return vec![event];
                }
            }
            Command::Show(shown) => show(&shown, shared),
            Command::OpenPanel => shared.ui.app.set_stream_open(true),
            Command::ClosePanel => shared.ui.app.set_stream_open(false),
            Command::Clean { openings } => {
                let proxy = shared.proxy.clone();
                self.router_before = router::clean(openings, platform::net::local_ipv4(), move |event| {
                    let _ = proxy.send_event(Msg::Live(Event::Router(event)));
                });
            }
            Command::ShowDevices(rows) => super::panel::show_devices(&rows, shared),
            Command::ListAudio(r) => return vec![super::panel::list_audio(&r, shared)],
            Command::ShowAudio(rows) => super::panel::show_audio(&rows, shared),
            Command::ListScreens {
                windows,
                portal,
                device,
            } => return vec![super::panel::list_screens(windows, portal, device.as_deref(), shared)],
            Command::ShowQuality(rows) => super::panel::show_quality(&rows, shared),
            Command::ShowTitleBar(on) => super::panel::show_title_bar(on, shared),
            Command::MoveShown { from, to } => super::panel::move_shown(from, to, shared),
            Command::Volume { mixed, index, volume } => {
                if let Some(running) = &self.running {
                    running.recorder().set_volume(index, f32::from(volume) / 100.0);
                    return vec![Event::VolumeApplied { mixed, volume }];
                }
            }
            Command::Browse => {
                let proxy = shared.proxy.clone();
                shared.apps.browse(shared.window, move |picked| {
                    let _ = proxy.send_event(Msg::Live(Event::Audio(AudioUi::Picked(picked))));
                });
            }
            Command::DialogClosed => shared.apps.dialog_closed(),
            Command::ResolveApp { text, target } => return vec![super::panel::resolve_app(&text, target, shared)],
            // Whatever still runs is stopped in place (the server within 1 s, the router openings
            // within 2 s).
            Command::Exit => {
                self.drop_pipeline();
                self.server = None;
                if let Some(keeper) = self.router.take() {
                    keeper.quit();
                }
            }
        }
        Vec::new()
    }

    /// `StartServer`: the `[streaming]` port bound (an OS call, constitution IV), then the server
    /// on it with the `[live]` password and viewer limit.
    fn start_server(
        &mut self,
        port: u16,
        password: String,
        viewer_limit: u32,
        look: ::live::server::Look,
        shared: &Shared<'_>,
    ) -> Event {
        let listener = match platform::net::listen(port) {
            Ok(listener) => listener,
            Err(e) => {
                log::warn!("live: port {port} not bound: {e}");
                return Event::Bound(Err(BindError::from(e)));
            }
        };
        self.serial += 1;
        let serial = self.serial;
        let proxy = shared.proxy.clone();
        let config = Config {
            password,
            viewer_limit,
            look,
            // The delay measurement aid's `/api/time` (research R18, quickstart SC-004).
            debug_time: std::env::var_os("CAPTURAX_LIVE_DEBUG").is_some_and(|value| value == "1"),
        };
        let server = Server::start(listener, config, move |event| {
            let _ = proxy.send_event(Msg::Live(Event::Server { serial, event }));
        });
        log::info!("live: serving on port {port}");
        self.server = Some((serial, server));
        Event::Bound(Ok(()))
    }

    /// The live `Recorder` gets its end of stream and is dropped without waiting (research R16).
    fn drop_pipeline(&mut self) {
        if let Some(running) = self.running.take() {
            running.recorder().stop();
        }
    }

    /// The port and the IPv6 inbound opened on the router (FR-016); whether a keeper runs.
    fn start_keeper(&mut self, port: u16, shared: &Shared<'_>) -> bool {
        let Some(ipv4) = platform::net::local_ipv4() else {
            log::info!("live: no local IPv4: no router to open");
            return false;
        };
        let pc = router::Pc {
            port,
            ipv4,
            ipv6: platform::net::global_ipv6(),
        };
        let proxy = shared.proxy.clone();
        self.router = router::Keeper::start(pc, self.router_before.take(), move |event| {
            let _ = proxy.send_event(Msg::Live(Event::Router(event)));
        });
        self.router.is_some()
    }

    /// `StopServer` (FR-020): `ended` to the pages and every connection closed, on a thread of its
    /// own (up to 1 s); [`Event::ServerStopped`] follows once it is done, or at once when no thread
    /// could start (the server stopped in place).
    fn stop_server(&mut self, shared: &Shared<'_>) -> Option<Event> {
        let (_, server) = self.server.take()?;
        let proxy = shared.proxy.clone();
        let spawned = std::thread::Builder::new().name("live-stop".into()).spawn(move || {
            server.stop();
            let _ = proxy.send_event(Msg::Live(Event::ServerStopped { thread: true }));
        });
        match spawned {
            Ok(_) => None,
            Err(e) => {
                // The thread's closure, and the server with it, was dropped: stopped here.
                log::warn!("live: no thread to stop the server ({e}); stopped in place");
                Some(Event::ServerStopped { thread: false })
            }
        }
    }
}

/// The footer, the dock and the live bubble (FR-001, FR-004, FR-038).
fn show(shown: &Shown, shared: &Shared<'_>) {
    let stream = Stream::get(&shared.ui.app);
    stream.set_live(shown.live);
    if let Some((elapsed, viewers)) = &shown.footer {
        stream.set_elapsed(elapsed.as_str().into());
        stream.set_viewers(i32::try_from(*viewers).unwrap_or(i32::MAX));
    }
    shared.ui.app.set_info_live(shown.bubble.as_str().into());
    shared.ui.app.set_info_live_viewers(shown.viewers.as_str().into());
    shared.request_redraw();
}
