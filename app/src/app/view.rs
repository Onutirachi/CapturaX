//! **View in preview** (recording T043, FR-015, research R17): while recording a source that is
//! not the preview's device, the video area shows the recording's source instead of the
//! preview's, with its bubbles and ambient light, until **Back to preview** or the recording's
//! end. The video thread takes the viewed session's frames ([`Inbox::set_session`]); the preview's
//! own session is untouched, its frames just not taken. A device's session presents through the
//! hub while viewed; a screen, window or cast gives its frames through its session's view tap
//! (`ScreenSession::view`). A minimized window shows "Window minimized" (FR-013) and a missing
//! device or screen its disconnected state (FR-013a) instead of frames. The toolbar names the
//! viewed source with its selects disabled.
//!
//! [`Inbox::set_session`]: crate::render::Inbox::set_session

use std::sync::Arc;

use slint::Global;

use super::App;
use crate::recording::ShownName;
use crate::render::Feed;
use crate::ui::{Record, Texts};

/// Where a viewed screen session's frames go: the video thread's inbox.
pub type ViewSink = Arc<dyn Fn(capture::Frame) + Send + Sync>;

/// What the video area shows of the viewed source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    Video,
    /// A recorded window is minimized (FR-013).
    Minimized,
    /// The recorded device or screen is missing (FR-013a).
    Missing,
}

/// The viewed source: its session, size and rate, shown name and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewed {
    /// The session number its frames carry.
    pub number: u64,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub name: String,
    pub shows: Shows,
}

impl Viewed {
    /// The video thread's feed: none while the source shows a state instead of frames.
    pub fn feed(&self) -> Option<Feed> {
        (self.shows == Shows::Video).then(|| Feed {
            session: self.number,
            fps: f64::from(self.fps.max(1)),
            gpu_performance: true,
        })
    }

    /// The source as a mode, for the bubbles' size, tags and rate and the toolbar's Mode.
    pub fn mode(&self) -> Option<capture::Mode> {
        (self.width > 0 && self.height > 0).then(|| capture::Mode {
            width: self.width,
            height: self.height,
            fps: (i32::try_from(self.fps.max(1)).unwrap_or(i32::MAX), 1),
            format: capture::mode::Format::Nv12,
        })
    }
}

/// A screen's, window's or cast's shown name as the app writes it.
fn name_text(name: &ShownName, texts: &Texts) -> String {
    match name {
        ShownName::Given(text) => text.clone(),
        ShownName::ScreenNumber(n) => texts.invoke_screen_number(i32::try_from(*n).unwrap_or(i32::MAX)).into(),
        ShownName::Screen => texts.get_screen().into(),
        ShownName::Window => texts.get_window().into(),
    }
}

impl App {
    /// **View in preview** shows in the footer (FR-015): recording a screen, window or cast, or a
    /// device that is not the preview's.
    pub(super) fn can_view(&self) -> bool {
        self.recordings.machine.is_recording() && (self.recordings.screen.is_some() || self.device_viewable().is_some())
    }

    /// The footer's **View in preview** / **Back to preview**.
    pub(super) fn toggle_view(&mut self) {
        if self.recordings.viewing {
            self.end_view();
        } else {
            self.start_view();
        }
    }

    fn start_view(&mut self) {
        if self.recordings.viewing || !self.can_view() {
            return;
        }
        log::info!("recording: view in preview");
        self.recordings.viewing = true;
        if let Some(id) = self.device_viewable().map(str::to_string) {
            self.sources.set_viewed(&id, true);
        } else {
            let inbox = Arc::clone(&self.inbox);
            let sink: ViewSink = Arc::new(move |frame| inbox.send_frame(frame));
            self.view_screen(Some(sink));
        }
        self.view_changed();
    }

    /// Back to the preview's own device: by **Back to preview**, and when the recording ends or
    /// lets its source go.
    pub(super) fn end_view(&mut self) {
        if !self.recordings.viewing {
            return;
        }
        log::info!("recording: back to preview");
        self.recordings.viewing = false;
        if let Some(held) = &self.recordings.device {
            let id = held.id.clone();
            self.sources.set_viewed(&id, false);
        }
        self.view_screen(None);
        self.inbox.set_session(self.preview_feed);
        self.inbox.clear_video();
        self.new_source_info();
        self.show_view();
        self.show_preview_state();
    }

    /// The viewed source, while viewing.
    pub(super) fn viewed(&self) -> Option<Viewed> {
        if !self.recordings.viewing {
            return None;
        }
        if let Some((mut viewed, name)) = self.screen_viewed() {
            viewed.name = name_text(&name, &Texts::get(&self.ui.app));
            return Some(viewed);
        }
        self.device_viewed()
    }

    /// The viewed source changed its session or what it shows (a reopen, a minimized window, a
    /// missing source): the video thread takes what it shows now, and the video area, toolbar
    /// and bubbles follow.
    pub(super) fn view_changed(&mut self) {
        let Some(viewed) = self.viewed() else {
            return;
        };
        log::info!(
            "recording: viewing session {} ({:?}, {}x{}@{})",
            viewed.number,
            viewed.shows,
            viewed.width,
            viewed.height,
            viewed.fps
        );
        self.inbox.set_session(viewed.feed());
        self.inbox.clear_video();
        self.new_source_info();
        self.show_view();
        self.show_preview_state();
    }

    /// The preview takes frames from `feed` (its device's session, the test video's, or none):
    /// at once, unless **View in preview** shows the recording's source, then when it ends.
    pub(super) fn set_preview_feed(&mut self, feed: Option<Feed>) {
        self.preview_feed = feed;
        if !self.recordings.viewing {
            self.inbox.set_session(feed);
        }
    }

    /// The footer's button and the toolbar while viewing (FR-015): the button shows while it can
    /// view, reading **Back to preview** while it does; the toolbar names the viewed source and
    /// its mode, its selects disabled.
    pub(super) fn show_view(&mut self) {
        let record = Record::get(&self.ui.app);
        let viewed = self.viewed();
        let name: slint::SharedString = viewed.as_ref().map(|v| v.name.clone()).unwrap_or_default().into();
        let mode: slint::SharedString = viewed
            .as_ref()
            .and_then(Viewed::mode)
            .map(|m| format!("{} · {}", m.size_text(), capture::mode::rate_text(m.fps)))
            .unwrap_or_default()
            .into();
        let app = &self.ui.app;
        let changed = record.get_can_view() != self.can_view()
            || record.get_viewing() != self.recordings.viewing
            || app.get_viewed_source() != name
            || app.get_viewed_mode() != mode;
        if !changed {
            return;
        }
        record.set_can_view(self.can_view());
        record.set_viewing(self.recordings.viewing);
        app.set_viewed_source(name);
        app.set_viewed_mode(mode);
        self.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewed(shows: Shows) -> Viewed {
        Viewed {
            number: 7,
            width: 2560,
            height: 1440,
            fps: 165,
            name: "LG ULTRAGEAR".into(),
            shows,
        }
    }

    #[test]
    fn only_video_feeds_the_video_thread() {
        assert_eq!(
            viewed(Shows::Video).feed(),
            Some(Feed {
                session: 7,
                fps: 165.0,
                gpu_performance: true
            })
        );
        assert_eq!(viewed(Shows::Minimized).feed(), None);
        assert_eq!(viewed(Shows::Missing).feed(), None);
    }

    #[test]
    fn the_viewed_mode_is_its_size_and_rate_once_known() {
        let mode = viewed(Shows::Video).mode().unwrap();
        assert_eq!((mode.width, mode.height, mode.fps), (2560, 1440, (165, 1)));
        let unknown = Viewed {
            width: 0,
            height: 0,
            ..viewed(Shows::Missing)
        };
        assert!(unknown.mode().is_none());
    }
}
