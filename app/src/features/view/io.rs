//! The view's executor: hands the session to the video thread and shows what the logic decided;
//! and what the view reads of the recording's and the live's sources as each event is handled.

use std::sync::Arc;

use slint::Global;

use super::logic::{Command, Event, Held, Shows, Sources, Viewed};
use super::ui;
use crate::core::Facts;
use crate::features::{Shared, screen_source};
use crate::render::Inbox;
use crate::services::screens::{Consumer, WindowState};
use crate::ui::Texts;

/// Where a viewed screen session's frames go: the video thread's inbox.
pub type ViewSink = Arc<dyn Fn(capture::Frame) + Send + Sync>;

/// The sink a viewed screen, window or cast gives its frames to.
pub fn sink(inbox: &Arc<Inbox>) -> ViewSink {
    let inbox = Arc::clone(inbox);
    Arc::new(move |frame| inbox.send_frame(frame))
}

/// The view's executor: it keeps the test video's session and the precise timers that pace it.
#[derive(Default)]
pub struct Io {
    test_video: Option<(capture::Session, platform::TimerGuard)>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("test_video", &self.test_video.is_some())
            .finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            Command::SetSession(feed) => shared.inbox.set_session(feed),
            Command::ClearVideo => shared.inbox.clear_video(),
            Command::MarkDevice { id, viewed } => shared.sources.set_viewed(&id, viewed),
            Command::ShowControls(controls) => {
                if ui::show_controls(&shared.ui.app, &controls) {
                    shared.request_redraw();
                }
            }
            Command::ShowState(state) => ui::show_state(&shared.ui.app, &state),
            Command::PlayTestVideo(video) => {
                let inbox = Arc::clone(shared.inbox);
                let session = capture::Session::test_video(
                    video.width,
                    video.height,
                    video.fps,
                    0,
                    move |frame| inbox.send_frame(frame),
                    |event| log::info!("test video: {event:?}"),
                );
                // Paces `videotestsrc` evenly on Windows (app shell research R9).
                self.test_video = Some((session, platform::precise_timers()));
                // It plays at once; else the video area waits as when opening (main.slint's initial
                // state).
                shared.ui.app.set_preview_state("playing".into());
            }
            Command::CloseTestVideo => {
                if let Some((session, _timers)) = self.test_video.take() {
                    session.close();
                }
            }
        }
        Vec::new()
    }
}

/// The recording's and the live's sources as they are now: whether each runs, what it holds (the
/// device source's and the screen source's facts), and what **View in preview** shows of it (the
/// hubs' sessions, the screen source's portal session), read as a view event is handled.
pub fn sources(facts: &Facts, shared: &Shared, screen_source: &screen_source::Io) -> Sources {
    let held = |consumer| Held {
        running: match consumer {
            Consumer::Recording => facts.recording.is_recording(),
            Consumer::Live => facts.live.machine.is_live(),
        },
        screen: facts.screen_source.get(consumer).is_some(),
        device: facts.device_source.get(consumer).map(|held| held.id.clone()),
        viewed: screen_viewed(consumer, facts, shared, screen_source)
            .or_else(|| device_viewed(consumer, facts, shared)),
    };
    Sources {
        recording: held(Consumer::Recording),
        live: held(Consumer::Live),
        // "Recording continues" under a hidden preview while the recording holds a device (spec #6
        // FR-008).
        recording_continues: facts.device_source.get(Consumer::Recording).is_some() && facts.recording.is_recording(),
    }
}

/// What **View in preview** shows of the screen, window or cast `consumer` holds (recording
/// FR-015, direct link FR-004): its session's frames, or its minimized or missing state (FR-013,
/// FR-013a), with its shown name in the current language.
fn screen_viewed(
    consumer: Consumer,
    facts: &Facts,
    shared: &Shared,
    screen_source: &screen_source::Io,
) -> Option<Viewed> {
    let held = facts.screen_source.get(consumer)?;
    let shows = match held.target.key() {
        Some(key) => match shared.screens.seen(&key) {
            None => Shows::Missing,
            Some(seen) if seen.missing => Shows::Missing,
            Some(seen) if seen.window == WindowState::Minimized => Shows::Minimized,
            Some(_) => Shows::Video,
        },
        None if !screen_source.portal_open(consumer) => Shows::Missing,
        None => Shows::Video,
    };
    let out = held.video();
    Some(Viewed {
        number: held.number,
        width: out.width,
        height: out.height,
        fps: out.fps,
        name: ui::screen_name(&held.name, &Texts::get(&shared.ui.app)),
        shows,
    })
}

/// What **View in preview** shows of the device `consumer` holds: its session's frames, or its
/// disconnected state while missing (recording FR-013a).
fn device_viewed(consumer: Consumer, facts: &Facts, shared: &Shared) -> Option<Viewed> {
    let held = facts.device_source.get(consumer)?;
    let number = shared.sources.number(&held.id)?;
    let mode = shared.sources.playing(&held.id).map(|(mode, _, _)| mode.clone());
    let (width, height, fps) = mode.map_or((0, 0, 0), |m| (m.width, m.height, m.fps_f64().round() as u32));
    Some(Viewed {
        number,
        width,
        height,
        fps,
        name: facts.preview.name(&held.id),
        shows: if held.missing { Shows::Missing } else { Shows::Video },
    })
}
