//! The event sounds' decisions (screenshot FR-010, direct link FR-025a): the [`router`] decides
//! where a sound plays and when the output-only session opens and closes, its [`Queue`] when a
//! viewer sound's turn comes. A sound comes as a `PlaySound` note; the preview audio tells how its
//! output is as a note, and publishes the output a sound plays on and the format its session's
//! output opened in (read from the facts as each event is handled).

pub mod router;

use std::time::{Duration, Instant};

use ::audio::resample;
use ::audio::sound::Sound as Effect;
use platform::audio::SessionEvent;

use router::{Action, OPEN_WAIT, Play, Queue, Router};

use crate::core::{Ctx, Logic, NoEdit, Note, Out};
use crate::features::preview_audio::logic::OutputState;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A sound asked (the `PlaySound` note).
    Play(Effect),
    /// The preview's output changed state (the preview audio's note).
    PreviewOutput(OutputState),
    /// An event of the output-only session.
    Session(SessionEvent),
    /// The executor's answer to a play: the sound began, lasting this long; None: it did not.
    Played(Option<Duration>),
    /// A play waited too long, a session is idle, or a viewer sound's turn came.
    Tick,
    /// The app quits: the output-only session is asked to close (the preview audio's quit then
    /// waits for it, at most `CLOSE_WAIT`).
    Exiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Plays `effect` on the preview's feed, whose output opened in `format`.
    PlayPreview {
        effect: Effect,
        format: Option<resample::Format>,
    },
    /// Plays `effect` on the output-only session's feed.
    PlayOwn(Effect),
    /// Opens the output-only session `number` on `output` (None: the system default), shared.
    Open { number: u64, output: Option<String> },
    /// The output-only session `number` opened in `format`.
    Opened { number: u64, format: resample::Format },
    /// Closes the output-only session `number` (its `Closed` comes later).
    Close { number: u64 },
    /// The output-only session `number` released its device.
    Released(u64),
}

type Outs = Vec<Out<Command, NoEdit>>;

#[derive(Debug)]
pub struct Sounds {
    /// The app plays sound (not `--no-audio`, not the test video).
    enabled: bool,
    /// The sounds whose file reads.
    loaded: Vec<Effect>,
    queue: Queue,
    router: Router,
    /// The sound of the play the router holds; a new play replaces it, as in the router.
    pending: Option<Effect>,
}

impl Sounds {
    /// `loaded`: each sound whose file reads, with its length (the executor's).
    pub fn new(enabled: bool, loaded: &[(Effect, Duration)]) -> Self {
        let longest = loaded.iter().map(|&(_, length)| length).max().unwrap_or_default();
        Self {
            enabled,
            loaded: loaded.iter().map(|&(effect, _)| effect).collect(),
            queue: Queue::default(),
            router: Router::new(longest),
            pending: None,
        }
    }

    /// A sound asked, for `output` as the preview audio resolves it now.
    fn play(&mut self, effect: Effect, output: Option<String>, now: Instant, format: Option<resample::Format>) -> Outs {
        if !self.loaded.contains(&effect) {
            log::warn!("sound: {effect:?} not loaded");
            return Vec::new();
        }
        log::info!(
            "sound: {effect:?} asked on {}",
            output.as_deref().unwrap_or("the default output")
        );
        match self.queue.ask(Play { effect, output }, now) {
            Some(play) => self.route(play, now, format),
            None => {
                log::info!("sound: {effect:?} waits for the sound before it");
                Vec::new()
            }
        }
    }

    /// Hands a sound to the router.
    fn route(&mut self, play: Play, now: Instant, format: Option<resample::Format>) -> Outs {
        self.pending = Some(play.effect);
        let actions = self.router.play(play.output, now);
        self.run(actions, format)
    }

    /// An event of the output-only session.
    fn session(&mut self, event: SessionEvent, now: Instant, format: Option<resample::Format>) -> Outs {
        match event {
            SessionEvent::Opened {
                number, format: opened, ..
            } => {
                log::info!("sound session {number}: opened {opened}");
                let opened = resample::Format {
                    rate: opened.rate,
                    channels: opened.channels,
                };
                let mut outs = vec![Out::Do(Command::Opened { number, format: opened })];
                let actions = self.router.opened(number, now);
                outs.extend(self.run(actions, format));
                outs
            }
            SessionEvent::Error { number, error, .. } => {
                log::warn!("sound session {number}: {error}");
                let actions = self.router.failed(number);
                self.run(actions, format)
            }
            // A closed session may let a queued preview session open.
            SessionEvent::Closed { number } => {
                self.router.closed(number);
                vec![Out::Do(Command::Released(number)), Out::Tell(Note::AudioReleased)]
            }
        }
    }

    /// The router's actions for the executor; `format`: the one the preview's output opened in.
    fn run(&mut self, actions: Vec<Action>, format: Option<resample::Format>) -> Outs {
        let mut outs = Vec::new();
        for action in actions {
            let command = match action {
                Action::PlayPreview => self
                    .pending
                    .take()
                    .map(|effect| Command::PlayPreview { effect, format }),
                Action::PlayOwn => self.pending.take().map(Command::PlayOwn),
                Action::Open { number, output } => Some(Command::Open { number, output }),
                Action::Close { number } => Some(Command::Close { number }),
                Action::Dropped => {
                    self.pending = None;
                    log::warn!("sound: no output opened within {OPEN_WAIT:?}; dropped");
                    None
                }
            };
            match command {
                Some(command) => outs.push(Out::Do(command)),
                // Dropped, or nothing waits to play: the next viewer sound may go.
                None => self.queue.dropped(),
            }
        }
        outs
    }
}

impl Logic for Sounds {
    type Event = Event;
    type Command = Command;
    type Edit = NoEdit;

    fn handle(&mut self, event: Event, ctx: &Ctx) -> Outs {
        if !self.enabled {
            return Vec::new();
        }
        let now = ctx.now;
        let preview = &ctx.facts.preview_audio;
        let format = preview.output();
        match event {
            Event::Play(effect) => self.play(effect, preview.sound_output().map(str::to_owned), now, format),
            Event::PreviewOutput(state) => {
                let actions = self.router.preview(state, now);
                self.run(actions, format)
            }
            Event::Session(event) => self.session(event, now, format),
            Event::Played(Some(length)) => {
                self.queue.started(now, length);
                Vec::new()
            }
            Event::Played(None) => {
                self.queue.dropped();
                Vec::new()
            }
            Event::Tick => {
                let actions = self.router.tick(now);
                let mut outs = self.run(actions, format);
                if let Some(play) = self.queue.tick(now) {
                    outs.extend(self.route(play, now, format));
                }
                outs
            }
            Event::Exiting => {
                self.pending = None;
                self.queue.quit();
                let actions = self.router.quit();
                self.run(actions, None)
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        if !self.enabled {
            return None;
        }
        self.router.next_wake().into_iter().chain(self.queue.next_wake()).min()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use platform::audio::{AudioError, Format, SampleFormat, Side, StreamMode};
    use settings::Settings;

    use super::*;
    use crate::core::{Facts, Os};
    use crate::features::preview_audio::logic::Published;

    const LENGTH: Duration = Duration::from_millis(120);
    const HEADSET: &str = "headset";
    const FORMAT: resample::Format = resample::Format {
        rate: 48000,
        channels: 2,
    };

    struct Run {
        sounds: Sounds,
        facts: Facts,
        now: Instant,
    }

    impl Run {
        fn new() -> Self {
            Self::with(true)
        }

        fn with(enabled: bool) -> Self {
            let loaded = [Effect::Screenshot, Effect::ViewerIn, Effect::ViewerOut].map(|effect| (effect, LENGTH));
            Self {
                sounds: Sounds::new(enabled, &loaded),
                facts: Facts::default(),
                now: Instant::now(),
            }
        }

        /// The preview audio's fact: the output a sound plays on, and its session's output format.
        fn preview(&mut self, sound_output: Option<&str>, output: Option<resample::Format>) {
            self.facts.preview_audio = Arc::new(Published::for_sounds(sound_output, output));
        }

        fn send(&mut self, event: Event) -> Outs {
            let settings = Settings::default();
            let ctx = Ctx {
                now: self.now,
                wall: SystemTime::now(),
                settings: &settings,
                facts: &self.facts,
                os: Os::CURRENT,
            };
            self.sounds.handle(event, &ctx)
        }
    }

    fn opened(number: u64) -> Event {
        Event::Session(SessionEvent::Opened {
            number,
            side: Side::Output,
            mode: StreamMode::Shared,
            format: Format {
                rate: 48000,
                channels: 2,
                sample: SampleFormat::F32,
            },
            period_ms: 10.0,
            reported_latency_ms: None,
        })
    }

    #[test]
    fn a_sound_plays_on_the_preview_output_once_it_opened() {
        let mut run = Run::new();
        run.preview(None, Some(FORMAT));
        assert!(run.send(Event::PreviewOutput(OutputState::Open)).is_empty());
        assert_eq!(
            run.send(Event::Play(Effect::Screenshot)),
            [Out::Do(Command::PlayPreview {
                effect: Effect::Screenshot,
                format: Some(FORMAT),
            })]
        );
        assert_eq!(run.sounds.next_wake(), None);
    }

    #[test]
    fn without_the_preview_a_sound_opens_its_own_session_on_the_preview_audio_s_output() {
        let mut run = Run::new();
        run.preview(Some(HEADSET), None);
        assert_eq!(
            run.send(Event::Play(Effect::Screenshot)),
            [Out::Do(Command::Open {
                number: 1,
                output: Some(HEADSET.into()),
            })]
        );
        assert_eq!(
            run.send(opened(1)),
            [
                Out::Do(Command::Opened {
                    number: 1,
                    format: FORMAT,
                }),
                Out::Do(Command::PlayOwn(Effect::Screenshot)),
            ]
        );
    }

    #[test]
    fn the_preview_opening_closes_its_own_session() {
        // Research R8: the preview audio tells `Opening` before its `Open`, so this close is among
        // the sessions a new preview session waits for.
        let mut run = Run::new();
        run.send(Event::Play(Effect::Screenshot));
        run.send(opened(1));
        assert_eq!(
            run.send(Event::PreviewOutput(OutputState::Opening)),
            [Out::Do(Command::Close { number: 1 })]
        );
    }

    #[test]
    fn a_closed_session_is_released_and_a_queued_preview_session_may_open() {
        let mut run = Run::new();
        run.send(Event::Play(Effect::Screenshot));
        assert_eq!(
            run.send(Event::Session(SessionEvent::Closed { number: 1 })),
            [Out::Do(Command::Released(1)), Out::Tell(Note::AudioReleased)]
        );
        // Forgotten: the next play opens a new one.
        assert_eq!(
            run.send(Event::Play(Effect::Screenshot)),
            [Out::Do(Command::Open {
                number: 2,
                output: None,
            })]
        );
    }

    #[test]
    fn a_failed_session_closes_and_drops_its_play() {
        let mut run = Run::new();
        run.send(Event::Play(Effect::ViewerIn));
        run.send(Event::Play(Effect::ViewerOut));
        let failed = Event::Session(SessionEvent::Error {
            number: 1,
            side: Side::Output,
            error: AudioError::InUse,
        });
        assert_eq!(run.send(failed), [Out::Do(Command::Close { number: 1 })]);
        assert_eq!(run.sounds.next_wake(), None);
    }

    #[test]
    fn viewer_sounds_wait_for_the_one_before_to_end() {
        let mut run = Run::new();
        run.preview(None, Some(FORMAT));
        run.send(Event::PreviewOutput(OutputState::Open));
        let play = |effect| {
            [Out::Do(Command::PlayPreview {
                effect,
                format: Some(FORMAT),
            })]
        };
        assert_eq!(run.send(Event::Play(Effect::ViewerIn)), play(Effect::ViewerIn));
        assert!(run.send(Event::Play(Effect::ViewerOut)).is_empty());
        assert_eq!(run.sounds.next_wake(), None, "the first has not begun");
        run.send(Event::Played(Some(LENGTH)));
        assert_eq!(run.sounds.next_wake(), Some(run.now + LENGTH));
        run.now += LENGTH;
        assert_eq!(run.send(Event::Tick), play(Effect::ViewerOut));
    }

    #[test]
    fn the_quit_closes_its_own_session() {
        let mut run = Run::new();
        run.send(Event::Play(Effect::Screenshot));
        run.send(opened(1));
        assert_eq!(run.send(Event::Exiting), [Out::Do(Command::Close { number: 1 })]);
        assert_eq!(run.sounds.next_wake(), None);
    }

    #[test]
    fn a_sound_not_loaded_or_without_sound_does_nothing() {
        let mut run = Run::new();
        assert!(run.send(Event::Play(Effect::LiveStart)).is_empty());
        let mut run = Run::with(false);
        assert!(run.send(Event::Play(Effect::Screenshot)).is_empty());
        assert!(run.send(Event::PreviewOutput(OutputState::Closed)).is_empty());
        assert_eq!(run.sounds.next_wake(), None);
    }
}
