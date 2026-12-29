//! The live's executor (direct link T026; code structure T038): the port bound and the server
//! started on it, with the number its events carry; the live `Recorder` built on the server's
//! input; the router keeper and the cleanup of an earlier run's openings; the footer, the dock
//! and the live bubble shown; and the Stream panel ([`super::panel`]). The pipeline is the pipelines
//! service's (services/pipelines.rs), where the sources' executors feed it.

use std::thread::JoinHandle;

use ::live::server::{BindError, Config, Server, ServerStats};
use slint::Global as _;

use super::logic::{Command, Event, Refusal, Shown};
use super::router;
use crate::core::Msg;
use crate::features::Shared;
use crate::panels::audio::AudioUi;
use crate::panels::running::Running;
use crate::services::pipelines::Pipelines;
use crate::services::screens::Consumer;
use crate::ui::{RecordSheet, Stream, StreamCategory};

/// The live's handles.
#[derive(Default)]
pub struct Io {
    /// The server and the number its events carry, from the bind to `StopServer`.
    server: Option<(u64, Server)>,
    /// The live's router openings, from Go live to its end (FR-016).
    router: Option<router::Keeper>,
    /// The live before's thread: the next one's openings wait for it.
    router_before: Option<JoinHandle<()>>,
    /// Closes an earlier run's openings; stopped by a live, whose openings wait for it too.
    cleaning: Option<router::Keeper>,
    /// The last number given to a server or a pipeline.
    serial: u64,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("server", &self.server.as_ref().map(|(serial, _)| serial))
            .field("router", &self.router.is_some())
            .field("serial", &self.serial)
            .finish()
    }
}

impl Io {
    /// The server's numbers, while it holds the port.
    pub fn server_stats(&self) -> Option<ServerStats> {
        self.server.as_ref().map(|(_, server)| server.stats())
    }

    /// The live's server holds the port.
    pub fn bound(&self) -> bool {
        self.server.is_some()
    }

    /// The pages show "Window minimized" over the last frame, or the live again (FR-007).
    fn set_minimized(&self, minimized: bool) {
        if let Some((_, server)) = &self.server {
            server.set_minimized(minimized);
        }
    }

    /// The running live takes a new viewer limit (FR-017); 0 is unlimited.
    fn set_viewer_limit(&self, limit: u32) {
        if let Some((_, server)) = &self.server {
            server.set_viewer_limit(limit);
        }
    }

    /// Whether `event` is still for this executor: an old server's or pipeline's is left out.
    pub fn current(&self, event: &Event, pipelines: &Pipelines) -> bool {
        match event {
            Event::Server { serial, event } => {
                let current = self.server.as_ref().is_some_and(|(s, _)| s == serial);
                if !current {
                    log::debug!("live: {event:?} of an old server left out");
                }
                current
            }
            Event::Recorder { serial, event } => {
                let current = pipelines.current(Consumer::Live, *serial);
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
                    plan.encoder.element
                );
                self.serial += 1;
                let serial = self.serial;
                let proxy = shared.proxy.clone();
                match Running::start(serial, plan, kind, shared.stats, move |event| {
                    let _ = proxy.send_event(Msg::Live(Event::Recorder { serial, event }));
                }) {
                    Ok(running) => *shared.pipelines.slot(Consumer::Live) = Some(running),
                    Err(e) => return vec![Event::BuildFailed(e)],
                }
            }
            Command::Drop => drop_pipeline(shared),
            Command::OpenRouter { port } => return vec![Event::RouterStarted(self.start_keeper(port, shared))],
            Command::FollowAddresses(pc) => {
                if let Some(keeper) = &self.router {
                    keeper.follow(pc);
                }
            }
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
            Command::CloseSheet => {
                let stream = Stream::get(&shared.ui.app);
                if stream.get_sheet() != RecordSheet::None {
                    stream.set_sheet(RecordSheet::None);
                    shared.request_redraw();
                }
            }
            // The devices lit until the pointer passes over them.
            Command::ShowSource => {
                let stream = Stream::get(&shared.ui.app);
                stream.set_category(StreamCategory::Source);
                stream.set_devices_flag(true);
                shared.ui.app.set_stream_open(true);
                shared.request_redraw();
            }
            Command::Clean { openings } => {
                let proxy = shared.proxy.clone();
                self.cleaning = router::clean(openings, move |event| {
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
                if let Some(running) = shared.pipelines.get(Consumer::Live) {
                    running.recorder().set_volume(index, f32::from(volume) / 100.0);
                    return vec![Event::VolumeApplied { mixed, volume }];
                }
            }
            Command::Browse => {
                Stream::get(&shared.ui.app).set_picker_missing(false);
                let proxy = shared.proxy.clone();
                shared.apps.browse(shared.window, move |picked| {
                    let _ = proxy.send_event(Msg::Live(Event::Audio(AudioUi::Picked(picked))));
                });
            }
            Command::DialogClosed => shared.apps.dialog_closed(),
            Command::ShowPickerMissing => {
                Stream::get(&shared.ui.app).set_picker_missing(true);
                shared.request_redraw();
            }
            Command::ResolveApp { text, target } => return vec![super::panel::resolve_app(&text, target, shared)],
            Command::InputColor { id, matrix, range } => {
                if let Some(running) = shared.pipelines.get(Consumer::Live) {
                    log::info!("live: {id} color in use {matrix:?} {range:?}");
                    running.recorder().set_input_color(Some(matrix), range);
                }
            }
            Command::Stats(ask) => {
                let server = || self.server_stats();
                let next = crate::panels::running::stats(shared.pipelines.get_mut(Consumer::Live), ask, Some(&server));
                return vec![Event::StatsDue(next)];
            }
            Command::ShowStarting { starting, locked } => {
                Stream::get(&shared.ui.app).set_starting(starting);
                crate::ui::Prefs::get(&shared.ui.app).set_streaming_port_locked(locked);
                shared.request_redraw();
            }
            Command::ShowPending(pending) => {
                let stream = Stream::get(&shared.ui.app);
                stream.set_pending(slint::ModelRc::new(slint::VecModel::from(pending.to_vec())));
                stream.set_can_apply(pending.contains(&true));
                shared.request_redraw();
            }
            // Whatever still runs is stopped in place (the server within 1 s, the router openings
            // within 2 s).
            Command::SetMinimized(minimized) => self.set_minimized(minimized),
            Command::SetViewerLimit(limit) => self.set_viewer_limit(limit),
            Command::Exit => {
                drop_pipeline(shared);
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
                return Event::Bound(Err(BindError::from(e).into()));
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
        let started = Server::start(listener, config, move |event| {
            let _ = proxy.send_event(Msg::Live(Event::Server { serial, event }));
        });
        let server = match started {
            Ok(server) => server,
            Err(e) => {
                log::warn!("live: the server did not start: {e}");
                return Event::Bound(Err(Refusal::Other(e.to_string())));
            }
        };
        log::info!("live: serving on port {port}");
        self.server = Some((serial, server));
        Event::Bound(Ok(()))
    }

    /// The port and the IPv6 inbound opened on the router (FR-016); whether a keeper runs.
    fn start_keeper(&mut self, port: u16, shared: &Shared<'_>) -> bool {
        let pc = router::Addresses::read();
        let proxy = shared.proxy.clone();
        let cleaning = self.cleaning.take().map(router::Keeper::stop);
        self.router = router::Keeper::start(port, pc, self.router_before.take().or(cleaning), move |event| {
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

/// The live `Recorder` gets its end of stream and is dropped without waiting (research R16).
fn drop_pipeline(shared: &mut Shared<'_>) {
    if let Some(running) = shared.pipelines.slot(Consumer::Live).take() {
        running.recorder().stop();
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
