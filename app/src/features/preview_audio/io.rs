//! The preview audio's executor (plan "Startup and quit", research R9): the preview's platform
//! session, opened on the shared audio service ([`crate::services::audio`]: the monitor, the
//! bridge and the sessions closing), the Audio select and the volume button. A session asked to
//! open while an older one is still closing is queued until that one's `Closed` (at most
//! [`CLOSE_WAIT`]), so a device the older one held exclusive is free (data-model.md "Audio
//! session").
//!
//! A session asked to open is always queued first and tried on [`Command::OpenQueued`], so the audio
//! inputs hear of it (and give up an input it takes exclusive) before the held decision; the event
//! sounds, told by the logic that the output opens, close their own session before it too.

use std::sync::Arc;
use std::time::Instant;

use platform::Access;
use platform::audio::{Samples, Session, SessionEvent, SessionRequest};

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;
use crate::services::audio::{CLOSE_WAIT, Closed, Closing, ClosingKind, Feed};

/// The microphone privacy switch (research R6), read for each preview audio event.
pub fn microphone_access() -> Access {
    platform::access(platform::Capability::Microphone)
}

/// The video device's audio link (`platform::audio::video_link`): read when the preview audio
/// asks for it ([`super::PreviewAudio::wants_link`]).
pub fn video_link(video_id: &str) -> Option<String> {
    platform::audio::video_link(video_id)
}

/// The open platform session (its feed is the audio service's preview feed).
struct Open {
    number: u64,
    session: Session,
    closed: Arc<Closed>,
}

/// A session waiting for the older ones to close, with what was asked of it meanwhile.
#[derive(Debug, Clone, PartialEq)]
struct Queued {
    request: SessionRequest,
    gain: f32,
    /// Its wait for the older sessions was logged.
    logged: bool,
}

impl Queued {
    /// Applies a reopen or a gain asked while queued (an open or a close replaces or drops it).
    fn apply(&mut self, command: &Command) {
        match command {
            Command::ReopenInput { input, exclusive } => {
                self.request.input = Some(input.clone());
                self.request.input_exclusive = *exclusive;
            }
            Command::ReopenOutput { output, exclusive } => {
                self.request.output.clone_from(output);
                self.request.output_exclusive = *exclusive;
            }
            Command::SetGain(gain) => self.gain = *gain,
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct Io {
    open: Option<Open>,
    /// The session that opens once no older one holds it back ([`Audio::held`]) or they have
    /// waited [`CLOSE_WAIT`].
    queued: Option<Queued>,
    /// The queued session's wake last told to the logic.
    told: Option<Instant>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("open", &self.open.as_ref().map(|open| open.number))
            .field("queued", &self.queued)
            .finish()
    }
}

impl Io {
    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        let mut answers = Vec::new();
        match command {
            Command::StartMonitor => {
                let proxy = shared.proxy.clone();
                shared.audio.start(move |event| {
                    let _ = proxy.send_event(Event::Monitor(event));
                });
            }
            // Queued even when nothing holds it back: the inputs and the event sounds hear of it
            // first (their notes are queued before this answer), then the answer tries it.
            Command::Open { request, gain } => {
                self.close(shared);
                self.queued = Some(Queued {
                    request,
                    gain,
                    logged: false,
                });
                self.told = None;
            }
            command @ (Command::ReopenInput { .. } | Command::ReopenOutput { .. } | Command::SetGain(_))
                if self.queued.is_some() =>
            {
                self.queued.as_mut().expect("checked").apply(&command);
            }
            Command::ReopenInput { input, exclusive } => {
                if let Some(open) = &mut self.open {
                    if let Some(feed) = shared.audio.preview() {
                        feed.restart_input();
                    }
                    open.session.reopen_input(input, exclusive);
                }
            }
            Command::ReopenOutput { output, exclusive } => {
                if let Some(open) = &mut self.open {
                    open.session.reopen_output(output, exclusive);
                }
            }
            Command::Close => self.close(shared),
            Command::SetGain(gain) => {
                if let Some(feed) = shared.audio.preview() {
                    feed.set_gain(gain);
                }
            }
            Command::OpenQueued => {
                if self.open_queued(Instant::now(), shared) {
                    answers.push(Event::Opened);
                }
            }
            Command::SessionClosed(number) => shared.audio.closed(number, ClosingKind::Preview),
            Command::Show(menus) => {
                ui::show(&shared.ui.app, &menus);
                shared.request_redraw();
            }
            Command::ShowVolume(level) => ui::show_volume(&shared.ui.app, level),
            Command::ShowIcon(icon) => shared.ui.app.set_volume_icon(icon.into()),
            Command::OpenPrivacy => platform::open_privacy(platform::Capability::Microphone),
            Command::Stats(line) => crate::render::print_stats(&line),
            // `wait_ms=-/-` while no bridge plays.
            Command::AudioLine { t } => {
                if self.open.is_some() {
                    let stats = shared
                        .audio
                        .preview()
                        .and_then(|feed| feed.current())
                        .map(|bridge| bridge.take_stats());
                    crate::render::print_stats(&crate::stats::audio_line(t, stats));
                }
            }
            Command::Quit => self.quit(shared),
        }
        // The queued session's wake, when it changed: its wait's end, or at once when nothing
        // holds it back any more.
        let wake = self
            .queued
            .as_ref()
            .map(|_| shared.audio.held_until().unwrap_or_else(Instant::now));
        if wake != self.told {
            self.told = wake;
            answers.push(Event::Queued(wake));
        }
        answers
    }

    /// Opens the queued session once no older one is closing, or once they had [`CLOSE_WAIT`];
    /// true when it opened.
    fn open_queued(&mut self, now: Instant, shared: &mut Shared) -> bool {
        if self.queued.is_none() {
            return false;
        }
        if !shared.audio.held() {
            let queued = self.queued.take().expect("checked");
            self.open_now(queued, shared);
        } else if shared.audio.held_until().is_some_and(|at| now >= at) {
            let queued = self.queued.take().expect("checked");
            log::warn!(
                "audio session {}: an older session did not close within {CLOSE_WAIT:?}; opening anyway",
                queued.request.number
            );
            self.open_now(queued, shared);
        } else {
            let queued = self.queued.as_mut().expect("checked");
            if !queued.logged {
                queued.logged = true;
                log::info!(
                    "audio session {}: waits for {:?} to close",
                    queued.request.number,
                    shared.audio.holding()
                );
            }
            return false;
        }
        true
    }

    /// Opens the session now (no older one holds its devices).
    fn open_now(&mut self, queued: Queued, shared: &mut Shared) {
        let Queued { request, gain, .. } = queued;
        let number = request.number;
        let feed = Arc::new(Feed::new(gain));
        let closed = Arc::new(Closed::default());
        let proxy = shared.proxy.clone();
        log::info!(
            "audio session {number}: open {:?} -> {:?}",
            request.input,
            request.output
        );
        let on_closed = Arc::clone(&closed);
        let session = Session::open(request, Arc::clone(&feed) as Arc<dyn Samples>, move |event| {
            // Set here, not on the main thread: the quit waits for it there.
            if matches!(event, SessionEvent::Closed { .. }) {
                on_closed.set();
            }
            let _ = proxy.send_event(Event::Session(event));
        });
        shared.audio.set_preview(Some(feed));
        self.open = Some(Open {
            number,
            session,
            closed,
        });
    }

    /// Asks the open session to close and drops a queued one; returns at once (its `Closed` comes
    /// later).
    fn close(&mut self, shared: &mut Shared) {
        self.queued = None;
        if let Some(mut open) = self.open.take() {
            if let Some(feed) = shared.audio.preview() {
                feed.taps().clear();
            }
            shared.audio.set_preview(None);
            open.session.close();
            shared.audio.closing([Closing {
                number: open.number,
                kind: ClosingKind::Preview,
                closed: open.closed,
                asked: Instant::now(),
            }]);
        }
    }

    /// Quit (research R9): the session is asked to close (the audio inputs' captures and the event
    /// sounds' session were before), then the audio service gives them at most [`CLOSE_WAIT`] to
    /// release their devices and stops the monitor.
    fn quit(&mut self, shared: &mut Shared) {
        self.close(shared);
        shared.audio.quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_session_takes_the_reopens_and_the_gain_asked_meanwhile() {
        let mut queued = Queued {
            request: SessionRequest {
                number: 2,
                input: Some("card".into()),
                output: None,
                input_exclusive: true,
                output_exclusive: false,
            },
            gain: 1.0,
            logged: false,
        };
        queued.apply(&Command::ReopenInput {
            input: "mic".into(),
            exclusive: false,
        });
        queued.apply(&Command::ReopenOutput {
            output: Some("headset".into()),
            exclusive: true,
        });
        queued.apply(&Command::SetGain(0.25));
        assert_eq!(
            queued,
            Queued {
                request: SessionRequest {
                    number: 2,
                    input: Some("mic".into()),
                    output: Some("headset".into()),
                    input_exclusive: false,
                    output_exclusive: true,
                },
                gain: 0.25,
                logged: false,
            }
        );
    }
}
