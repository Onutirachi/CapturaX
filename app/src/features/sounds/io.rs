//! The event sounds' executor (screenshot research R10): the embedded sounds, their voices on the
//! preview's feed (the audio service's) or on the output-only session's, and that session, opened
//! and closed on the shared audio service ([`crate::services::audio`]) so a new preview session
//! waits for it as for an older one.

use std::sync::Arc;
use std::time::Duration;

use ::audio::resample;
use ::audio::sound::{self, Decoded, Prepared, Sound as Effect, Voice};
use platform::audio::{Session, SessionEvent, SessionRequest};

use super::logic::{Command, Event};
use crate::features::Shared;
use crate::services::audio::{Closed, Closing, ClosingKind, Feed};

/// The capture sound, made by the maintainer (screenshot tasks T040); later sounds come from the
/// same instrument and pattern.
const SCREENSHOT_WAV: &[u8] = include_bytes!("../../../sounds/screenshot.wav");
/// A recording's start and stop sounds, made by the maintainer (recording FR-035a).
const RECORD_START_WAV: &[u8] = include_bytes!("../../../sounds/record-on.wav");
const RECORD_STOP_WAV: &[u8] = include_bytes!("../../../sounds/record-off.wav");
/// A live's start and stop sounds, made by the maintainer (direct link FR-035).
const LIVE_START_WAV: &[u8] = include_bytes!("../../../sounds/live-on.wav");
const LIVE_STOP_WAV: &[u8] = include_bytes!("../../../sounds/live-off.wav");
/// A viewer joining and leaving a live, made by the maintainer (direct link FR-025a).
const VIEWER_IN_WAV: &[u8] = include_bytes!("../../../sounds/viewer-in.wav");
const VIEWER_OUT_WAV: &[u8] = include_bytes!("../../../sounds/viewer-out.wav");

/// Every sound with its embedded file.
const FILES: [(Effect, &[u8]); 7] = [
    (Effect::Screenshot, SCREENSHOT_WAV),
    (Effect::RecordStart, RECORD_START_WAV),
    (Effect::RecordStop, RECORD_STOP_WAV),
    (Effect::LiveStart, LIVE_START_WAV),
    (Effect::LiveStop, LIVE_STOP_WAV),
    (Effect::ViewerIn, VIEWER_IN_WAV),
    (Effect::ViewerOut, VIEWER_OUT_WAV),
];

/// The open output-only session.
struct OwnSession {
    number: u64,
    session: Session,
    feed: Arc<Feed>,
    closed: Arc<Closed>,
    /// The format its `Opened` said.
    opened: Option<resample::Format>,
}

/// A sound the player has: its file's samples, and those converted to the last output format it
/// played on.
struct Loaded {
    effect: Effect,
    decoded: Decoded,
    prepared: Option<Prepared>,
}

/// A decoded sound's length.
fn length(decoded: &Decoded) -> Duration {
    let frames = decoded.samples.len() / usize::from(decoded.format.channels);
    Duration::from_secs_f64(frames as f64 / f64::from(decoded.format.rate))
}

#[derive(Default)]
pub struct Io {
    /// The sounds whose embedded file reads (one that does not is logged at start and never
    /// plays).
    loaded: Vec<Loaded>,
    own: Option<OwnSession>,
}

impl std::fmt::Debug for Io {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Io")
            .field("loaded", &self.loaded.iter().map(|l| l.effect).collect::<Vec<_>>())
            .field("own", &self.own.as_ref().map(|own| own.number))
            .finish()
    }
}

impl Io {
    /// The player with its sounds read, when the app plays sound (`audio`).
    pub fn new(audio: bool) -> Self {
        if !audio {
            return Self::default();
        }
        let loaded = FILES
            .iter()
            .filter_map(|&(effect, bytes)| match sound::decode(bytes) {
                Ok(decoded) => Some(Loaded {
                    effect,
                    decoded,
                    prepared: None,
                }),
                Err(err) => {
                    log::error!("{effect:?} sound unreadable: {err}");
                    None
                }
            })
            .collect();
        Self { loaded, own: None }
    }

    /// Each sound that reads, with its length, for the logic.
    pub fn lengths(&self) -> Vec<(Effect, Duration)> {
        self.loaded.iter().map(|l| (l.effect, length(&l.decoded))).collect()
    }

    pub fn run(&mut self, command: Command, shared: &mut Shared) -> Vec<Event> {
        match command {
            // The preview's feed, once its output opened in `format` (the preview audio's fact).
            Command::PlayPreview { effect, format } => {
                let length = match (shared.audio.preview(), format) {
                    (Some(feed), Some(format)) => self.play_on(effect, feed, Some(format)),
                    _ => {
                        log::warn!("sound: the preview output is gone");
                        None
                    }
                };
                return vec![Event::Played(length)];
            }
            Command::PlayOwn(effect) => {
                let own = self.own.as_ref().map(|own| (Arc::clone(&own.feed), own.opened));
                let length = own.and_then(|(feed, opened)| self.play_on(effect, &feed, opened));
                return vec![Event::Played(length)];
            }
            Command::Open { number, output } => self.open(number, output, shared.proxy),
            Command::Opened { number, format } => {
                if let Some(own) = self.own.as_mut().filter(|own| own.number == number) {
                    own.opened = Some(format);
                }
            }
            Command::Close { number } => {
                if let Some(mut own) = self.own.take_if(|own| own.number == number) {
                    own.session.close();
                    shared.audio.closing([Closing {
                        number,
                        kind: ClosingKind::Sound,
                        closed: own.closed,
                        asked: std::time::Instant::now(),
                    }]);
                }
            }
            Command::Released(number) => {
                shared.audio.closed(number, ClosingKind::Sound);
                if self.own.as_ref().is_some_and(|own| own.number == number) {
                    self.own = None;
                }
            }
        }
        Vec::new()
    }

    fn open(&mut self, number: u64, output: Option<String>, proxy: &crate::core::Proxy) {
        log::info!("sound session {number}: open {output:?}");
        let feed = Arc::new(Feed::new(1.0));
        let closed = Arc::new(Closed::default());
        let on_closed = Arc::clone(&closed);
        let proxy = proxy.clone();
        let request = SessionRequest {
            number,
            input: None,
            output,
            input_exclusive: false,
            output_exclusive: false,
        };
        let session = Session::open(request, Arc::clone(&feed) as _, move |event| {
            if matches!(event, SessionEvent::Closed { .. }) {
                on_closed.set();
            }
            let _ = proxy.send_event(Event::Session(event));
        });
        self.own = Some(OwnSession {
            number,
            session,
            feed,
            closed,
            opened: None,
        });
    }

    /// Plays `effect` on `feed`, prepared for the format its output runs in (the last `fill`'s,
    /// else `opened`); a voice of another sound or format is replaced (a sound still playing is
    /// cut). Returns the sound's length when it began.
    fn play_on(&mut self, effect: Effect, feed: &Feed, opened: Option<resample::Format>) -> Option<Duration> {
        let loaded = self.loaded.iter_mut().find(|l| l.effect == effect)?;
        let Some(format) = feed.output_format().or(opened) else {
            log::warn!("sound: the output's format is unknown; dropped");
            return None;
        };
        let prepared = match &loaded.prepared {
            Some(prepared) if prepared.format == format => prepared.clone(),
            _ => {
                let prepared = sound::prepare(&loaded.decoded, format);
                loaded.prepared = Some(prepared.clone());
                prepared
            }
        };
        let voice = match feed.voice() {
            Some(voice) if voice.plays(&prepared) => voice,
            _ => {
                let voice = Arc::new(Voice::new(prepared));
                feed.set_voice(Arc::clone(&voice));
                voice
            }
        };
        log::info!("sound: {effect:?} playing at {} Hz", format.rate);
        voice.play();
        Some(length(&loaded.decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_sounds_read() {
        for (effect, bytes) in FILES {
            let decoded = sound::decode(bytes).unwrap_or_else(|err| panic!("{effect:?}: {err}"));
            assert!(!decoded.samples.is_empty(), "{effect:?}");
        }
    }

    #[test]
    fn without_sound_nothing_is_read() {
        assert!(Io::new(false).lengths().is_empty());
        assert_eq!(Io::new(true).lengths().len(), FILES.len());
    }
}
