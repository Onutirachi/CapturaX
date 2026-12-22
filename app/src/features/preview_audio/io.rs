//! The preview audio's executor (plan "Startup and quit", research R9): the preview's platform
//! session, opened on the shared audio service ([`crate::services::audio`]: the monitor, the
//! bridge and the sessions closing), the Audio select and the volume button. A session asked to
//! open while an older one is still closing is queued until that one's `Closed` (at most
//! [`CLOSE_WAIT`]), so a device the older one held exclusive is free (data-model.md "Audio
//! session").
//!
//! Until the recording's inputs and the event sounds move (T027, T028), it tells them at once what
//! they hear of the preview's session, through what is left of [`Sound`].

use std::sync::Arc;
use std::time::Instant;

use ::audio::resample;
use platform::Access;
use platform::audio::{Samples, Session, SessionEvent, SessionRequest};

use super::logic::{Command, Event};
use super::ui;
use crate::features::Shared;
use crate::services::audio::{Audio, CLOSE_WAIT, Closed, Closing, ClosingKind, Feed};
use crate::sound::Sound;
use crate::sounds::PreviewOutput;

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
    /// The input asked for, as the last open or reopen said.
    input_id: String,
    /// The format the output opened in, as its last `Opened` said.
    output: Option<resample::Format>,
}

/// A session waiting for the older ones to close, with what was asked of it meanwhile.
#[derive(Debug, Clone, PartialEq)]
struct Queued {
    request: SessionRequest,
    gain: f32,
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

/// What is left of the sound (the recording's inputs and the event sounds) with the audio
/// service, while the app plays sound.
fn sound<'s>(shared: &'s mut Shared) -> Option<(&'s mut Sound, &'s mut Audio)> {
    let audio = &mut *shared.audio;
    shared.sound.as_deref_mut().map(|sound| (sound, audio))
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
            Command::Open { request, gain } => {
                self.close(shared);
                // An exclusive input a capture stream holds is waited for as an older session.
                if let Some((sound, audio)) = sound(shared) {
                    sound.preview_asked(request.input.as_deref(), request.input_exclusive, audio);
                }
                // The sound player's session closes, and is waited for as an older one.
                self.output_state(PreviewOutput::Opening, shared);
                let queued = Queued { request, gain };
                // A close that never came holds nothing back after CLOSE_WAIT.
                let held = shared.audio.held_until();
                if held.is_none_or(|at| Instant::now() >= at) {
                    self.open_now(queued, shared);
                    answers.push(Event::Opened);
                } else {
                    log::info!(
                        "audio session {}: waits for {:?} to close",
                        queued.request.number,
                        shared.audio.holding()
                    );
                    self.queued = Some(queued);
                }
            }
            command @ (Command::ReopenInput { .. } | Command::ReopenOutput { .. } | Command::SetGain(_))
                if self.queued.is_some() =>
            {
                if matches!(command, Command::ReopenOutput { .. }) {
                    self.output_state(PreviewOutput::Opening, shared);
                }
                if let Command::ReopenInput { input, exclusive } = &command
                    && let Some((sound, audio)) = sound(shared)
                {
                    sound.preview_asked(Some(input), *exclusive, audio);
                }
                self.queued.as_mut().expect("checked").apply(&command);
            }
            Command::ReopenInput { input, exclusive } => {
                if let Some((sound, audio)) = sound(shared) {
                    sound.preview_asked(Some(&input), exclusive, audio);
                }
                if let Some(open) = &mut self.open {
                    if let Some(feed) = shared.audio.preview() {
                        feed.restart_input();
                    }
                    open.input_id.clone_from(&input);
                    open.session.reopen_input(input, exclusive);
                }
            }
            Command::ReopenOutput { output, exclusive } => {
                if let Some(open) = &mut self.open {
                    open.session.reopen_output(output, exclusive);
                    self.output_state(PreviewOutput::Opening, shared);
                }
            }
            Command::Close => {
                self.close(shared);
                self.output_state(PreviewOutput::Closed, shared);
            }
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
            Command::MonitorHeard(event) => {
                if let Some((sound, audio)) = sound(shared) {
                    sound.monitor(&event, audio);
                }
            }
            Command::SessionClosed(number) => {
                if let Some((sound, audio)) = sound(shared) {
                    sound.session_closed(number, audio);
                }
                shared.audio.closed(number, ClosingKind::Preview);
            }
            Command::InputLive => {
                if let (Some(open), Some((sound, audio))) = (&self.open, sound(shared)) {
                    sound.preview_live(&open.input_id, audio);
                }
            }
            Command::InputLost => {
                if let Some((sound, audio)) = sound(shared) {
                    sound.preview_lost(audio);
                }
            }
            Command::OutputOpen(format) => {
                if let Some(open) = &mut self.open {
                    open.output = Some(format);
                    self.output_state(PreviewOutput::Open, shared);
                }
            }
            // The preview's output stopped: sounds go elsewhere unless a reopen follows.
            Command::OutputClosed => self.output_state(PreviewOutput::Closed, shared),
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

    /// The preview's output changed state: the sound player follows it.
    fn output_state(&self, state: PreviewOutput, shared: &mut Shared) {
        let format = self.open.as_ref().and_then(|open| open.output);
        if let Some((sound, audio)) = sound(shared) {
            sound.preview_output(state, format, audio);
        }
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
            return false;
        }
        true
    }

    /// Opens the session now (no older one holds its devices).
    fn open_now(&mut self, queued: Queued, shared: &mut Shared) {
        let Queued { request, gain } = queued;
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
        let input_id = request.input.clone().unwrap_or_default();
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
            input_id,
            output: None,
        });
    }

    /// Asks the open session to close and drops a queued one; returns at once (its `Closed` comes
    /// later).
    fn close(&mut self, shared: &mut Shared) {
        self.queued = None;
        let number = self.open.as_ref().map(|open| open.number);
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
        if let Some((sound, audio)) = sound(shared) {
            sound.preview_closed(number, audio);
        }
    }

    /// Quit (research R9): every session and capture is asked to close, then the audio service
    /// gives them at most [`CLOSE_WAIT`] to release their devices and stops the monitor.
    fn quit(&mut self, shared: &mut Shared) {
        self.close(shared);
        if let Some((sound, audio)) = sound(shared) {
            sound.quit(audio);
        }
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
            }
        );
    }
}
