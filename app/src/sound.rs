//! What is left of the sound until its split ends (plan step 7, T028): the app's event sounds,
//! played on the preview's output. The preview audio's executor
//! ([`crate::features::preview_audio::io`]) tells it at once what its output does; `App` runs the
//! rest.

use ::audio::resample;
use platform::audio::SessionEvent;

use crate::services::audio::{Audio, ClosingKind};
use crate::sounds::{PreviewFeed, PreviewOutput, Sounds};

/// The app's event sounds.
pub struct Sound {
    /// The app's event sounds, played on the preview's output.
    sounds: Sounds,
}

/// The preview session's output as the sound player plays on it: the preview's feed, once its
/// output opened in `format` (the preview audio's fact).
fn preview_feed(format: Option<resample::Format>, audio: &Audio) -> PreviewFeed<'_> {
    let format = format?;
    audio.preview().map(|feed| (&**feed, Some(format)))
}

impl Sound {
    pub fn new(proxy: crate::core::Proxy) -> Self {
        Self {
            sounds: Sounds::new(proxy),
        }
    }

    /// The preview's output changed state: the sound player follows it; `format`: the format its
    /// output opened in.
    pub fn preview_output(&mut self, state: PreviewOutput, format: Option<resample::Format>, audio: &mut Audio) {
        let closing = self.sounds.preview(state, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// Plays an event sound on the output chosen for the preview audio (screenshot FR-010):
    /// `output`, or the preview's own once it opened in `format`.
    pub fn play(
        &mut self,
        effect: ::audio::sound::Sound,
        output: Option<String>,
        format: Option<resample::Format>,
        audio: &mut Audio,
    ) {
        let closing = self.sounds.play(effect, output, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// An event of the sound player's output-only session.
    pub fn sound_session(&mut self, event: SessionEvent, format: Option<resample::Format>, audio: &mut Audio) {
        if let SessionEvent::Closed { number } = event {
            audio.closed(number, ClosingKind::Sound);
        }
        let closing = self.sounds.event(event, preview_feed(format, audio));
        audio.closing(closing);
    }

    /// The sound player's timers: a play that waited too long, a session to close.
    pub fn tick_sounds(&mut self, now: std::time::Instant, format: Option<resample::Format>, audio: &mut Audio) {
        if self.sounds.next_wake().is_some_and(|at| now >= at) {
            let closing = self.sounds.tick(now, preview_feed(format, audio));
            audio.closing(closing);
        }
    }

    /// When [`Sound::tick_sounds`] has something to do.
    pub fn next_sounds(&self) -> Option<std::time::Instant> {
        self.sounds.next_wake()
    }

    /// Quit (research R9): the sound player's session is asked to close; the preview audio's
    /// executor then gives it at most `CLOSE_WAIT` to release its device.
    pub fn quit(&mut self, audio: &mut Audio) {
        let closing = self.sounds.quit();
        audio.closing(closing);
    }
}
