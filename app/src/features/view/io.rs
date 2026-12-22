//! The view's executor: hands the session to the video thread and shows what the logic decided.

use std::sync::Arc;

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;
use crate::render::Inbox;

/// Where a viewed screen session's frames go: the video thread's inbox.
pub type ViewSink = Arc<dyn Fn(capture::Frame) + Send + Sync>;

/// The sink a viewed screen, window or cast gives its frames to.
pub fn sink(inbox: &Arc<Inbox>) -> ViewSink {
    let inbox = Arc::clone(inbox);
    Arc::new(move |frame| inbox.send_frame(frame))
}

#[derive(Debug, Default)]
pub struct Io;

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
        }
        Vec::new()
    }
}
