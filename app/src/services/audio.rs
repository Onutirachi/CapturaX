//! The audio platform's shared part (plan "Design decisions" 7): the device monitor, the preview
//! session's [`Feed`] (the bridge between its two sides, the event sounds' voice and the recording
//! taps on its input), and the sessions asked to close whose `Closed` has not come. The preview
//! audio, the recording's inputs and the event sounds all open platform sessions and captures; a
//! new preview session waits for the older ones to close (at most [`CLOSE_WAIT`]), so a device one
//! of them held exclusive is free (preview audio data-model.md "Audio session"). Nothing here waits
//! for an audio thread except the quit, at most [`CLOSE_WAIT`] (preview audio research R9).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ::audio::bridge::Bridge;
use ::audio::resample;
use ::audio::sound::Voice;
use platform::audio::{AudioEvent, Format, Monitor, Samples};

use crate::features::inputs::io::tap::Taps;

/// The longest a new preview session, and the quit, wait for a session's `Closed` (research R9).
pub const CLOSE_WAIT: Duration = Duration::from_secs(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The formats the session's sides call [`Samples`] with, and the bridge made for them.
#[derive(Default)]
struct Formats {
    input: Option<resample::Format>,
    output: Option<resample::Format>,
    bridge: Option<Arc<Bridge>>,
    /// The app's sound mixed over the output (screenshot research R10), set by the sound player.
    voice: Option<Arc<Voice>>,
}

/// One session's [`Samples`]: the input's samples go into the bridge, the output's come out of it,
/// with the sound player's voice mixed over them.
///
/// The bridge is made from the formats of the calls themselves, not from `Opened` (on Linux that
/// is the device node's format, research R3), once both sides have called; it is made again when
/// a side's format changes or the input reopens ([`Feed::restart_input`]). Until then the input's
/// samples are dropped and the output plays silence. Making it allocates on the audio thread,
/// once per bridge. An output-only session's feed never has a bridge: silence and the voice.
pub struct Feed {
    formats: Mutex<Formats>,
    /// The gain (`f32` bits), given to each new bridge.
    gain: AtomicU32,
    /// The recording taps routed to this session's input.
    taps: Taps,
}

impl Feed {
    pub fn new(gain: f32) -> Self {
        Self {
            formats: Mutex::default(),
            gain: AtomicU32::new(gain.to_bits()),
            taps: Taps::default(),
        }
    }

    /// The recording taps routed to this session's input.
    pub fn taps(&self) -> &Taps {
        &self.taps
    }

    /// The format the output's last `fill` ran in; None before the first.
    pub fn output_format(&self) -> Option<resample::Format> {
        lock(&self.formats).output
    }

    /// The voice mixed over the output.
    pub fn voice(&self) -> Option<Arc<Voice>> {
        lock(&self.formats).voice.clone()
    }

    /// Mixes `voice` over the output from the next `fill`, in place of the one before.
    pub fn set_voice(&self, voice: Arc<Voice>) {
        lock(&self.formats).voice = Some(voice);
    }

    /// The bridge for a call of `side` in `format`, made when both formats are known.
    fn bridge(&self, format: Format, input: bool) -> Option<Arc<Bridge>> {
        self.side(format, input).0
    }

    /// [`Feed::bridge`], and the voice, under one lock.
    fn side(&self, format: Format, input: bool) -> (Option<Arc<Bridge>>, Option<Arc<Voice>>) {
        let format = resample::Format {
            rate: format.rate,
            channels: format.channels,
        };
        let mut formats = lock(&self.formats);
        let side = if input { &mut formats.input } else { &mut formats.output };
        if *side != Some(format) {
            *side = Some(format);
            formats.bridge = None;
        }
        if formats.bridge.is_none()
            && let (Some(input), Some(output)) = (formats.input, formats.output)
        {
            let bridge = Bridge::new(input, output);
            bridge.set_gain(f32::from_bits(self.gain.load(Ordering::Relaxed)));
            formats.bridge = Some(Arc::new(bridge));
        }
        (formats.bridge.clone(), formats.voice.clone())
    }

    /// The bridge playing now, if both sides have called.
    pub fn current(&self) -> Option<Arc<Bridge>> {
        lock(&self.formats).bridge.clone()
    }

    /// The input reopens: the next bridge starts empty with the new input's format.
    pub fn restart_input(&self) {
        let mut formats = lock(&self.formats);
        formats.input = None;
        formats.bridge = None;
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
        if let Some(bridge) = &lock(&self.formats).bridge {
            bridge.set_gain(gain);
        }
    }
}

impl Samples for Feed {
    fn on_input(&self, samples: &[f32], format: Format, captured: Instant) {
        self.taps.push(samples, format, captured);
        if let Some(bridge) = self.bridge(format, true) {
            let frames = samples.len() / usize::from(format.channels.max(1));
            bridge.set_input_period(u32::try_from(frames).unwrap_or(u32::MAX));
            bridge.push(samples);
        }
    }

    fn fill(&self, out: &mut [f32], format: Format) {
        let (bridge, voice) = self.side(format, false);
        match bridge {
            Some(bridge) => bridge.pull(out),
            None => out.fill(0.0),
        }
        if let Some(voice) = voice {
            voice.mix(
                out,
                resample::Format {
                    rate: format.rate,
                    channels: format.channels,
                },
            );
        }
    }
}

/// Set once a session reported `Closed`.
#[derive(Default)]
pub struct Closed {
    done: Mutex<bool>,
    signal: Condvar,
}

impl Closed {
    pub fn set(&self) {
        *lock(&self.done) = true;
        self.signal.notify_all();
    }

    /// Waits until set or `deadline`; true when set.
    fn wait_until(&self, deadline: Instant) -> bool {
        let mut done = lock(&self.done);
        while !*done {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            done = self
                .signal
                .wait_timeout(done, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

/// Whose session a [`Closing`] is; each kind numbers its sessions on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosingKind {
    /// The preview's.
    Preview,
    /// The sound player's.
    Sound,
    /// A recording's capture stream.
    Capture,
    /// A recording's System or app capture, numbered by its tap. It holds no device: only the
    /// quit waits for it.
    Apps,
}

/// A session asked to close whose `Closed` has not come.
pub struct Closing {
    pub number: u64,
    pub kind: ClosingKind,
    pub closed: Arc<Closed>,
    /// When it was asked.
    pub asked: Instant,
}

impl Closing {
    pub fn name(&self) -> String {
        let kind = match self.kind {
            ClosingKind::Preview => "audio",
            ClosingKind::Sound => "sound",
            ClosingKind::Capture => "capture",
            ClosingKind::Apps => "apps capture",
        };
        format!("{kind} session {}", self.number)
    }

    /// Whether a new preview session waits for it.
    fn holds(&self) -> bool {
        self.kind != ClosingKind::Apps
    }
}

/// When the sessions asked to close at `asked` stop holding a new one back: each one's `Closed`,
/// or [`CLOSE_WAIT`] after it was asked. None: nothing holds it back.
fn held_until(asked: impl Iterator<Item = Instant>) -> Option<Instant> {
    asked.map(|at| at + CLOSE_WAIT).max()
}

/// The audio platform's shared part: the monitor, the preview session's feed and the sessions
/// closing.
#[derive(Default)]
pub struct Audio {
    monitor: Option<Monitor>,
    /// The open preview session's feed.
    preview: Option<Arc<Feed>>,
    /// The sessions asked to close whose `Closed` has not come.
    closing: Vec<Closing>,
}

impl Audio {
    /// Starts the audio monitor; its events go to `on_event`, on the monitor's thread. Without it
    /// the video plays without sound.
    pub fn start(&mut self, on_event: impl Fn(AudioEvent) + Send + Sync + 'static) {
        match Monitor::start(on_event) {
            Ok(monitor) => self.monitor = Some(monitor),
            Err(err) => log::error!("audio monitor unavailable: {err}"),
        }
    }

    /// The open preview session's feed.
    pub fn preview(&self) -> Option<&Arc<Feed>> {
        self.preview.as_ref()
    }

    /// The preview session opened with `feed`, or closed (None).
    pub fn set_preview(&mut self, feed: Option<Arc<Feed>>) {
        self.preview = feed;
    }

    /// Sessions asked to close: they hold a new preview session back until their `Closed`.
    pub fn closing(&mut self, closing: impl IntoIterator<Item = Closing>) {
        self.closing.extend(closing);
    }

    /// Session `number` of `kind` reported `Closed`: no longer holds a new one back.
    pub fn closed(&mut self, number: u64, kind: ClosingKind) {
        if let Some(at) = self.closing.iter().position(|c| c.number == number && c.kind == kind) {
            let closing = self.closing.swap_remove(at);
            // SC-008: every close under 1 s, read from this line (quickstart).
            log::info!(
                "{} closed in {:.0} ms",
                closing.name(),
                closing.asked.elapsed().as_secs_f64() * 1e3
            );
        }
    }

    /// Whether session `number` of `kind` was asked to close and its `Closed` has not come.
    pub fn is_closing(&self, number: u64, kind: ClosingKind) -> bool {
        self.closing.iter().any(|c| c.number == number && c.kind == kind)
    }

    /// Whether a session asked to close holds a new preview session back.
    pub fn held(&self) -> bool {
        self.closing.iter().any(Closing::holds)
    }

    /// When the sessions closing stop holding a new preview session back, even if their `Closed`
    /// has not come; None: nothing holds it back.
    pub fn held_until(&self) -> Option<Instant> {
        held_until(self.closing.iter().filter(|c| c.holds()).map(|c| c.asked))
    }

    /// The names of the sessions that hold a new preview session back, for the log.
    pub fn holding(&self) -> Vec<String> {
        self.closing.iter().filter(|c| c.holds()).map(Closing::name).collect()
    }

    /// Quit (research R9): the sessions asked to close get at most [`CLOSE_WAIT`] together to
    /// release their devices; then the monitor stops. A close that does not come is logged and the
    /// quit goes on (the process exits after the settings are saved).
    pub fn quit(&mut self) {
        let deadline = Instant::now() + CLOSE_WAIT;
        let started = Instant::now();
        for closing in self.closing.drain(..) {
            let name = closing.name();
            if closing.closed.wait_until(deadline) {
                log::info!(
                    "{name} closed {:.0} ms into the quit",
                    started.elapsed().as_secs_f64() * 1e3
                );
            } else {
                log::warn!("{name} did not close within {CLOSE_WAIT:?}; quitting anyway");
            }
        }
        self.monitor = None;
    }
}

#[cfg(test)]
mod tests {
    use platform::audio::SampleFormat;

    use super::*;

    fn format(rate: u32, channels: u16) -> Format {
        Format {
            rate,
            channels,
            sample: SampleFormat::F32,
        }
    }

    fn current(feed: &Feed) -> Option<Arc<Bridge>> {
        feed.current()
    }

    #[test]
    fn the_bridge_is_made_from_the_calls_formats_once_both_sides_called() {
        let feed = Feed::new(1.0);
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        assert!(current(&feed).is_none(), "no output format yet");
        let mut out = [1.0; 64];
        feed.fill(&mut out, format(44100, 1));
        assert!(out.iter().all(|s| *s == 0.0), "silence before priming");
        let bridge = current(&feed).expect("both formats known");
        assert_eq!(
            bridge.input(),
            resample::Format {
                rate: 48000,
                channels: 2
            }
        );
        assert_eq!(
            bridge.output(),
            resample::Format {
                rate: 44100,
                channels: 1
            }
        );
        // Same formats keep the bridge; another output format makes a new one.
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        assert!(Arc::ptr_eq(&bridge, &current(&feed).unwrap()));
        feed.fill(&mut out, format(48000, 1));
        assert!(!Arc::ptr_eq(&bridge, &current(&feed).unwrap()));
    }

    #[test]
    fn an_input_reopen_starts_an_empty_bridge_with_the_new_format() {
        let feed = Feed::new(1.0);
        feed.on_input(&[0.5; 960], format(48000, 2), Instant::now());
        feed.fill(&mut [0.0; 64], format(48000, 2));
        assert!(current(&feed).is_some());
        feed.restart_input();
        assert!(current(&feed).is_none());
        feed.fill(&mut [0.0; 64], format(48000, 2));
        assert!(current(&feed).is_none(), "waits for the new input's first call");
        feed.on_input(&[0.5; 32], format(32000, 1), Instant::now());
        assert_eq!(
            current(&feed).unwrap().input(),
            resample::Format {
                rate: 32000,
                channels: 1
            }
        );
    }

    #[test]
    fn the_voice_plays_over_the_output_with_or_without_a_bridge() {
        use ::audio::sound::{Decoded, GAIN, prepare};
        let mono = resample::Format {
            rate: 48000,
            channels: 1,
        };
        let feed = Feed::new(1.0);
        assert_eq!(feed.output_format(), None);
        let mut out = [1.0; 4];
        feed.fill(&mut out, format(48000, 1));
        assert_eq!(feed.output_format(), Some(mono));
        let voice = Arc::new(Voice::new(prepare(
            &Decoded {
                format: mono,
                samples: vec![1.0, -1.0],
            },
            mono,
        )));
        feed.set_voice(Arc::clone(&voice));
        voice.play();
        // An output-only feed: no input, so silence and the voice.
        feed.fill(&mut out, format(48000, 1));
        assert_eq!(out, [GAIN, -GAIN, 0.0, 0.0]);
        // A voice of another format adds nothing.
        voice.play();
        feed.fill(&mut out, format(44100, 1));
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn older_sessions_hold_a_new_one_back_at_most_the_close_wait() {
        assert_eq!(held_until(std::iter::empty()), None);
        let start = Instant::now();
        let later = start + Duration::from_millis(300);
        assert_eq!(held_until([start, later].into_iter()), Some(later + CLOSE_WAIT));
    }

    fn closing(number: u64, kind: ClosingKind, asked: Instant) -> Closing {
        Closing {
            number,
            kind,
            closed: Arc::default(),
            asked,
        }
    }

    #[test]
    fn an_apps_capture_closing_holds_nothing_back_and_a_closed_session_stops_holding() {
        let mut audio = Audio::default();
        let start = Instant::now();
        audio.closing([closing(7, ClosingKind::Apps, start)]);
        assert!(!audio.held());
        assert_eq!(audio.held_until(), None);
        audio.closing([closing(7, ClosingKind::Capture, start + Duration::from_millis(5))]);
        assert!(audio.held());
        assert_eq!(audio.holding(), ["capture session 7"]);
        assert_eq!(audio.held_until(), Some(start + Duration::from_millis(5) + CLOSE_WAIT));
        // The same number of another kind is another session.
        audio.closed(7, ClosingKind::Apps);
        assert!(audio.held());
        audio.closed(7, ClosingKind::Capture);
        assert!(!audio.held());
    }

    #[test]
    fn closed_wakes_a_waiter_and_a_missing_close_times_out() {
        let closed = Arc::new(Closed::default());
        assert!(!closed.wait_until(Instant::now() + Duration::from_millis(20)));
        let setter = Arc::clone(&closed);
        let thread = std::thread::spawn(move || setter.set());
        assert!(closed.wait_until(Instant::now() + CLOSE_WAIT));
        thread.join().unwrap();
    }
}
