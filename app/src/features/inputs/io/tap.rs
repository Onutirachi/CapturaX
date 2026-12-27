//! A recording tap (data-model.md "Audio routing"): one source's samples, from the preview's
//! input or a capture stream, into its recording track. The audio thread only copies each packet
//! into a pooled buffer and sends it through a bounded channel ([`Taps::push`]); the tap's own
//! thread runs the rate follower (research R2) and pushes 48 kHz stereo into the recording, as one
//! track continuous from the recording's zero ([`Track`]).
//!
//! A tap on a parts source (System or an app, research R10) runs one lane per part, each with
//! its own follower and track: the parts' packets are not aligned with each other. A part's track
//! starts at its first sample; a removed part's packets still queued are pushed before its input
//! is released (`remove_part`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ::audio::follower::{Follower, OUTPUT_CHANNELS, OUTPUT_RATE};
use ::audio::resample;
use platform::audio::Format;

use crate::features::inputs::TapId;

/// Packets waiting for the tap's thread (10–21 ms each: a second or more).
const PACKETS: usize = 64;
/// Samples each pooled buffer holds before it grows.
const BUFFER_SAMPLES: usize = 4096;
/// How often the thread looks at the time when no packet comes.
const POLL: Duration = Duration::from_millis(20);
/// Silence fills the track up to this far behind real time when no samples come: later than
/// any packet's arrival after its capture.
const SILENCE_LAG: Duration = Duration::from_millis(200);
/// The longest silence pushed at once, in frames (100 ms).
const SILENCE_BLOCK: u64 = OUTPUT_RATE as u64 / 10;
/// A block this close to the track's end (in frames) continues it: the follower's times round.
const CONTINUOUS: u64 = 2;
/// The longest a track's cuts wait for their log line (hardening FR-014).
const CUT_LOG_EVERY: Duration = Duration::from_secs(1);
/// The follower's times count from this long before the recording's zero, so packets captured
/// just before it stay positive.
const BEFORE_ZERO: Duration = Duration::from_secs(10);

const CHANNELS: usize = OUTPUT_CHANNELS as usize;
const NS: u128 = 1_000_000_000;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The frame at `ns` since the recording's zero, rounded.
fn frame_at(ns: i128) -> i128 {
    let rate = i128::from(OUTPUT_RATE);
    (ns * rate + ns.signum() * (NS as i128) / 2) / NS as i128
}

/// Frame `frame`'s time since the recording's zero, ns.
fn time_of(frame: u64) -> u64 {
    u64::try_from(u128::from(frame) * NS / u128::from(OUTPUT_RATE)).unwrap_or(u64::MAX)
}

/// One track, continuous from the recording's zero: blocks before what it has are cut, a gap is
/// filled with silence. `push` gets interleaved stereo frames and the first one's time since
/// zero, ns. Sound cut so (it came after silence filled its place) is logged (hardening FR-014).
pub struct Track<P: FnMut(&[f32], u64)> {
    push: P,
    /// Frames the track has.
    end: u64,
    silence: Vec<f32>,
    /// The track's name in the log.
    what: String,
    /// Frames of sound cut since the last log line, the cuts, and when that line was.
    cut: (u64, u64, Option<Instant>),
    /// Frames of sound cut in all.
    cut_total: u64,
}

impl<P: FnMut(&[f32], u64)> Track<P> {
    pub fn new(push: P) -> Self {
        Self::starting(0, push)
    }

    /// A track whose first frame is `frame` (a part joining a running recording).
    pub fn starting(frame: u64, push: P) -> Self {
        Self {
            push,
            end: frame,
            silence: Vec::new(),
            what: String::new(),
            cut: (0, 0, None),
            cut_total: 0,
        }
    }

    /// Names the track in the log.
    pub fn named(mut self, what: impl Into<String>) -> Self {
        self.what = what.into();
        self
    }

    /// `samples`, starting at frame `start`, were cut: logged when they hold sound, at most every
    /// [`CUT_LOG_EVERY`] with what was cut since.
    fn cut(&mut self, start: i128, samples: &[f32]) {
        if samples.iter().all(|s| s.abs() < 1e-6) {
            return;
        }
        let frames = (samples.len() / CHANNELS) as u64;
        self.cut_total += frames;
        self.cut.0 += frames;
        self.cut.1 += 1;
        let now = Instant::now();
        if self.cut.2.is_none_or(|at| now.duration_since(at) >= CUT_LOG_EVERY) {
            log::warn!(
                "audio {}: {:.1} ms of sound cut near {:.3} s ({} cuts): it came after silence filled its place",
                self.what,
                self.cut.0 as f64 * 1e3 / f64::from(OUTPUT_RATE),
                start.max(0) as f64 / f64::from(OUTPUT_RATE),
                self.cut.1
            );
            self.cut = (0, 0, Some(now));
        }
    }

    /// Interleaved stereo `samples` whose first frame is at `ns` since zero (negative: before).
    pub fn samples(&mut self, ns: i128, samples: &[f32]) {
        let frames = (samples.len() / CHANNELS) as i128;
        let start = frame_at(ns);
        let end = i128::from(self.end);
        // Before zero is not a cut of the recording's sound.
        let zero = usize::try_from(-start).unwrap_or(0).min(frames as usize);
        if start + frames <= end {
            if end - start > i128::from(CONTINUOUS) {
                self.cut(start, &samples[zero * CHANNELS..]);
            }
            return;
        }
        let skip = if start > end + i128::from(CONTINUOUS) {
            self.fill(u64::try_from(start).unwrap_or(0));
            0
        } else {
            // Within the rounding: continues the track; earlier: its head is cut.
            usize::try_from(end - start).unwrap_or(0)
        };
        if end - start > i128::from(CONTINUOUS) && skip > zero {
            self.cut(start, &samples[zero * CHANNELS..skip.min(frames as usize) * CHANNELS]);
        }
        let rest = &samples[skip.min(frames as usize) * CHANNELS..];
        (self.push)(rest, time_of(self.end));
        self.end += (rest.len() / CHANNELS) as u64;
    }

    /// Silence up to frame `to`.
    pub fn fill(&mut self, to: u64) {
        while self.end < to {
            let frames = (to - self.end).min(SILENCE_BLOCK);
            self.silence.resize(frames as usize * CHANNELS, 0.0);
            (self.push)(&self.silence, time_of(self.end));
            self.end += frames;
        }
    }

    /// Frames the track has.
    #[cfg(test)]
    fn end(&self) -> u64 {
        self.end
    }

    /// Frames of sound cut in all.
    #[cfg(test)]
    fn cut_total(&self) -> u64 {
        self.cut_total
    }
}

/// One packet from an audio thread.
struct Packet {
    /// The part it belongs to; 0 for a single stream.
    part: u64,
    samples: Vec<f32>,
    format: resample::Format,
    captured: Instant,
}

/// Where a tap's thread takes "now" from, since the recording's zero.
#[derive(Debug, Clone, Copy)]
enum Time {
    /// The monotonic clock.
    Real,
    /// The last packet taken arrived `delay` after its capture, whenever it really came: a tap on
    /// simulated time does not depend on the machine's speed (reliability research R5). A packet
    /// without samples only moves the time, and a full channel makes the sender wait.
    #[cfg(test)]
    Packets { delay: Duration, now: Duration },
}

impl Time {
    fn since(self, zero: Instant) -> Duration {
        match self {
            Time::Real => zero.elapsed(),
            #[cfg(test)]
            Time::Packets { now, .. } => now,
        }
    }
}

/// The audio threads' side of a tap: copies a packet into a pooled buffer and sends it; never
/// blocks (a full channel drops the packet, a busy pool allocates).
#[derive(Clone)]
pub struct TapSender {
    packets: SyncSender<Packet>,
    pool: Arc<Mutex<Receiver<Vec<f32>>>>,
    dropped: Arc<AtomicU64>,
    /// The parts that ended, to the tap's thread.
    removed: Sender<u64>,
    /// On simulated time a full channel waits instead of dropping ([`Time::Packets`]).
    #[cfg(test)]
    waits: bool,
}

impl TapSender {
    /// A single stream's packet.
    fn push(&self, samples: &[f32], format: Format, captured: Instant) {
        self.push_part(0, samples, format, captured);
    }

    /// Part `part`'s packet (a parts source).
    pub fn push_part(&self, part: u64, samples: &[f32], format: Format, captured: Instant) {
        let spare = self.pool.try_lock().ok().and_then(|pool| pool.try_recv().ok());
        let mut buffer = spare.unwrap_or_default();
        buffer.clear();
        buffer.extend_from_slice(samples);
        let packet = Packet {
            part,
            samples: buffer,
            format: resample::Format {
                rate: format.rate,
                channels: format.channels,
            },
            captured,
        };
        #[cfg(test)]
        if self.waits {
            let _ = self.packets.send(packet);
            return;
        }
        if let Err(TrySendError::Full(_)) = self.packets.try_send(packet) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Part `part` ended: called after its last packet (from the same thread), so the packets
    /// still queued are pushed before it leaves.
    pub fn part_removed(&self, part: u64) {
        let _ = self.removed.send(part);
    }
}

/// A track's push: interleaved stereo frames and the first one's time since zero, ns.
pub type Push = Box<dyn FnMut(&[f32], u64) + Send>;

/// Where a tap's thread pushes.
pub trait Out: Send + 'static {
    /// The push of part `part`'s track (0 for a single stream), when its first samples come.
    fn lane(&mut self, part: u64) -> Push;
    /// Part `part` ended.
    fn remove(&mut self, part: u64);
}

/// A single stream into a recording's input.
struct Single(record::pipeline::AudioInput);

impl Out for Single {
    fn lane(&mut self, _part: u64) -> Push {
        let input = self.0.clone();
        Box::new(move |samples, pts| input.push(samples, pts))
    }

    fn remove(&mut self, _part: u64) {}
}

/// A parts source's input: each part joins its mix.
struct Parts(record::pipeline::AudioInput);

impl Out for Parts {
    fn lane(&mut self, part: u64) -> Push {
        self.0.add_part(part);
        let input = self.0.clone();
        Box::new(move |samples, pts| input.push_part(part, samples, pts))
    }

    fn remove(&mut self, part: u64) {
        self.0.remove_part(part);
    }
}

/// The taps a stream's samples go to (the preview's feed, a capture stream).
#[derive(Default)]
pub struct Taps(Mutex<Vec<(TapId, TapSender)>>);

impl Taps {
    /// Called on the audio thread: a short lock, copies only.
    pub fn push(&self, samples: &[f32], format: Format, captured: Instant) {
        for (_, tap) in lock(&self.0).iter() {
            tap.push(samples, format, captured);
        }
    }

    pub fn add(&self, tap: TapId, sender: TapSender) {
        let mut taps = lock(&self.0);
        if !taps.iter().any(|(id, _)| *id == tap) {
            taps.push((tap, sender));
        }
    }

    pub fn remove(&self, tap: TapId) {
        lock(&self.0).retain(|(id, _)| *id != tap);
    }

    pub fn clear(&self) {
        lock(&self.0).clear();
    }
}

/// A recording tap: its thread, and the sender the streams it is routed to hold.
pub struct RecordTap {
    sender: TapSender,
    stop: Arc<AtomicBool>,
    /// The follower's ratio, `f64` bits (stats).
    ratio: Arc<AtomicU64>,
    /// Not joined: a stalled push must not hold the main thread; it ends within [`POLL`].
    _thread: JoinHandle<()>,
}

impl RecordTap {
    /// Starts a tap pushing into `track` (the recording's input for its source), whose times
    /// count from `zero` ([`record::pipeline::Recorder::zero`]).
    pub fn start(input: record::pipeline::AudioInput, zero: Instant, name: &str) -> std::io::Result<Self> {
        Self::start_with(zero, Time::Real, name, false, Single(input))
    }

    /// [`start`](Self::start) on simulated time: a packet arrives `delay` after its capture.
    #[cfg(test)]
    fn start_simulated(
        input: record::pipeline::AudioInput,
        zero: Instant,
        name: &str,
        delay: Duration,
    ) -> std::io::Result<Self> {
        let now = Duration::ZERO;
        Self::start_with(zero, Time::Packets { delay, now }, name, false, Single(input))
    }

    /// Ends a tap on simulated time once its thread has pushed every packet sent.
    #[cfg(test)]
    fn finish(self) {
        self.stop.store(true, Ordering::Relaxed);
        while !self._thread.is_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A tap on a parts source (`Track::parts`): its packets come by part
    /// ([`TapSender::push_part`]), each part joining the input's mix at its first samples.
    pub fn start_parts(input: record::pipeline::AudioInput, zero: Instant, name: &str) -> std::io::Result<Self> {
        Self::start_with(zero, Time::Real, name, true, Parts(input))
    }

    fn start_with(zero: Instant, time: Time, name: &str, parts: bool, out: impl Out) -> std::io::Result<Self> {
        let (packets, received) = sync_channel::<Packet>(PACKETS);
        let (removed, removals) = channel::<u64>();
        let (give_back, pool) = sync_channel::<Vec<f32>>(PACKETS);
        for _ in 0..PACKETS {
            let _ = give_back.try_send(Vec::with_capacity(BUFFER_SAMPLES));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let ratio = Arc::new(AtomicU64::new(1.0f64.to_bits()));
        let thread = std::thread::Builder::new().name(format!("record-tap {name}")).spawn({
            let stop = Arc::clone(&stop);
            let name = name.to_string();
            let ratio = Arc::clone(&ratio);
            move || {
                Lanes {
                    name,
                    out,
                    parts,
                    zero,
                    time,
                    lanes: HashMap::new(),
                    removed: HashSet::new(),
                    out_buffer: Vec::new(),
                }
                .run(&received, &removals, &give_back, &stop, &ratio);
            }
        })?;
        Ok(Self {
            sender: TapSender {
                packets,
                pool: Arc::new(Mutex::new(pool)),
                dropped: Arc::new(AtomicU64::new(0)),
                removed,
                #[cfg(test)]
                waits: matches!(time, Time::Packets { .. }),
            },
            stop,
            ratio,
            _thread: thread,
        })
    }

    pub fn sender(&self) -> TapSender {
        self.sender.clone()
    }

    /// The follower's read rate over the input's nominal one, `f64` bits, as it changes (the
    /// `[record]` and `[live]` lines read it through `Running::ratios`).
    pub fn ratio(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.ratio)
    }
}

impl Drop for RecordTap {
    /// Stops the thread.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let dropped = self.sender.dropped.load(Ordering::Relaxed);
        if dropped > 0 {
            log::warn!("record tap: {dropped} packets dropped (its thread fell behind)");
        }
    }
}

/// One part's follower and track (the single stream's: part 0).
struct Lane {
    follower: Option<Follower>,
    /// Made at the lane's first output: a part's track starts there.
    track: Option<Track<Push>>,
}

/// The tap's thread: its lanes and where they push.
struct Lanes<O: Out> {
    /// The source's name in the log.
    name: String,
    out: O,
    parts: bool,
    zero: Instant,
    time: Time,
    lanes: HashMap<u64, Lane>,
    /// Parts removed: their late packets are dropped (ids are never reused).
    removed: HashSet<u64>,
    out_buffer: Vec<f32>,
}

impl<O: Out> Lanes<O> {
    fn run(
        &mut self,
        received: &Receiver<Packet>,
        removals: &Receiver<u64>,
        give_back: &SyncSender<Vec<f32>>,
        stop: &AtomicBool,
        ratio: &AtomicU64,
    ) {
        if !self.parts {
            // The single stream's track runs from the recording's zero.
            let push = self.out.lane(0);
            self.lanes.insert(
                0,
                Lane {
                    follower: None,
                    track: Some(Track::new(push).named(self.name.clone())),
                },
            );
        }
        while !stop.load(Ordering::Relaxed) {
            match received.recv_timeout(POLL) {
                Ok(packet) => self.packet(packet, give_back, ratio),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(part) = removals.try_recv() {
                // Its last packets were sent before the removal: push them first.
                while let Ok(packet) = received.try_recv() {
                    self.packet(packet, give_back, ratio);
                }
                self.remove(part);
            }
            if let Some(behind) = self.time.since(self.zero).checked_sub(SILENCE_LAG) {
                let frame = u64::try_from(frame_at(behind.as_nanos() as i128)).unwrap_or(0);
                for track in self.lanes.values_mut().filter_map(|lane| lane.track.as_mut()) {
                    track.fill(frame);
                }
            }
        }
        #[cfg(test)]
        if let Time::Packets { .. } = self.time {
            while let Ok(packet) = received.try_recv() {
                self.packet(packet, give_back, ratio);
            }
        }
    }

    /// A packet into its part's lane, made at its first.
    fn packet(&mut self, packet: Packet, give_back: &SyncSender<Vec<f32>>, ratio: &AtomicU64) {
        #[cfg(test)]
        if let Time::Packets { delay, now } = &mut self.time {
            *now = packet.captured.saturating_duration_since(self.zero) + *delay;
        }
        let part = if self.parts { packet.part } else { 0 };
        if !self.removed.contains(&part) {
            let origin = self.zero.checked_sub(BEFORE_ZERO).unwrap_or(self.zero);
            let offset = self.zero.duration_since(origin).as_nanos() as i128;
            let lane = self.lanes.entry(part).or_insert(Lane {
                follower: None,
                track: None,
            });
            if lane.follower.as_ref().is_none_or(|f| f.input() != packet.format) {
                lane.follower = Some(Follower::new(packet.format));
            }
            let follower = lane.follower.as_mut().expect("made above");
            let captured = packet.captured.saturating_duration_since(origin).as_nanos();
            self.out_buffer.clear();
            if let Some(pts) = follower.push(
                &packet.samples,
                u64::try_from(captured).unwrap_or(u64::MAX),
                &mut self.out_buffer,
            ) {
                let ns = i128::from(pts) - offset;
                let out = &mut self.out;
                let track = lane.track.get_or_insert_with(|| {
                    Track::starting(u64::try_from(frame_at(ns)).unwrap_or(0), out.lane(part)).named(match self.parts {
                        true => format!("{} part {part}", self.name),
                        false => self.name.clone(),
                    })
                });
                track.samples(ns, &self.out_buffer);
            }
            ratio.store(follower.ratio().to_bits(), Ordering::Relaxed);
        }
        let _ = give_back.try_send(packet.samples);
    }

    /// Part `part` ended: its input leaves the mix if it had joined.
    fn remove(&mut self, part: u64) {
        self.removed.insert(part);
        if self.lanes.remove(&part).is_some_and(|lane| lane.track.is_some()) {
            self.out.remove(part);
        }
    }
}

#[cfg(test)]
mod tests {
    use platform::audio::SampleFormat;

    use super::*;

    const MS: i128 = 1_000_000;

    /// Each push: its first frame, its frames and whether it is silence.
    type Pushes = Arc<Mutex<Vec<(u64, usize, bool)>>>;

    fn track() -> (Track<impl FnMut(&[f32], u64)>, Pushes) {
        let pushes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&pushes);
        let track = Track::new(move |samples: &[f32], ns: u64| {
            let frame = u64::try_from(frame_at(i128::from(ns))).unwrap();
            let silent = samples.iter().all(|s| *s == 0.0);
            lock(&seen).push((frame, samples.len() / CHANNELS, silent));
        });
        (track, pushes)
    }

    /// `frames` stereo frames of sound.
    fn sound(frames: usize) -> Vec<f32> {
        vec![0.5; frames * CHANNELS]
    }

    #[test]
    fn a_late_start_is_filled_with_silence_from_zero() {
        let (mut track, pushes) = track();
        track.samples(10 * MS, &sound(480));
        assert_eq!(*lock(&pushes), [(0, 480, true), (480, 480, false)]);
        assert_eq!(track.end(), 960);
    }

    #[test]
    fn samples_before_zero_are_cut() {
        let (mut track, pushes) = track();
        track.samples(-5 * MS, &sound(480));
        assert_eq!(*lock(&pushes), [(0, 240, false)]);
        track.samples(-20 * MS, &sound(480));
        assert_eq!(lock(&pushes).len(), 1, "all before zero");
    }

    #[test]
    fn rounding_continues_and_an_overlap_is_cut() {
        let (mut track, pushes) = track();
        track.samples(0, &sound(480));
        // One frame late by the times' rounding: continues.
        track.samples(10 * MS + 20_834, &sound(480));
        // A restart 5 ms back: its first 240 frames are already there.
        track.samples(15 * MS, &sound(480));
        assert_eq!(*lock(&pushes), [(0, 480, false), (480, 480, false), (960, 240, false)]);
    }

    #[test]
    fn sound_cut_behind_silence_is_counted_and_silence_or_rounding_is_not() {
        let (mut track, _) = track();
        track.samples(0, &sound(480));
        // Rounding: no cut.
        track.samples(10 * MS - 20_834, &sound(480));
        assert_eq!(track.cut_total(), 0);
        // Silence filled the track to 100 ms; sound captured at 50 ms comes now: 50 ms cut.
        track.fill(4800);
        track.samples(50 * MS, &sound(4800));
        assert_eq!(track.cut_total(), 2400);
        // All of it behind: all cut.
        track.samples(10 * MS, &sound(480));
        assert_eq!(track.cut_total(), 2880);
        // Silent samples cut are not sound.
        track.samples(20 * MS, &vec![0.0; 480 * CHANNELS]);
        assert_eq!(track.cut_total(), 2880);
        // Before the recording's zero is not a cut.
        let (mut track, _) = self::track();
        track.samples(-5 * MS, &sound(480));
        assert_eq!(track.cut_total(), 0);
    }

    #[test]
    fn a_gap_and_no_samples_give_silence_in_blocks() {
        let (mut track, pushes) = track();
        track.fill(12_000);
        track.fill(12_000);
        assert_eq!(
            *lock(&pushes),
            [(0, 4800, true), (4800, 4800, true), (9600, 2400, true)]
        );
        track.samples(250 * MS + 10 * MS, &sound(480));
        assert_eq!(lock(&pushes)[3..], [(12_000, 480, true), (12_480, 480, false)]);
    }

    /// What a test's [`Out`] saw, in order.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Seen {
        Add(u64),
        Push {
            part: u64,
            ns: u64,
            frames: usize,
            loud: bool,
        },
        Remove(u64),
    }

    /// A test's [`Out`]: hands what it sees to a callback.
    struct Recorded(Arc<dyn Fn(Seen) + Send + Sync>);

    impl Out for Recorded {
        fn lane(&mut self, part: u64) -> Push {
            (self.0)(Seen::Add(part));
            let seen = Arc::clone(&self.0);
            Box::new(move |samples, ns| {
                seen(Seen::Push {
                    part,
                    ns,
                    frames: samples.len() / CHANNELS,
                    loud: samples.iter().any(|s| *s != 0.0),
                });
            })
        }

        fn remove(&mut self, part: u64) {
            (self.0)(Seen::Remove(part));
        }
    }

    #[test]
    fn a_tap_follows_its_packets_into_a_continuous_track() {
        let pushes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&pushes);
        let zero = Instant::now();
        let tap = RecordTap::start_with(
            zero,
            Time::Real,
            "test",
            false,
            Recorded(Arc::new(move |seen_now| {
                if let Seen::Push { ns, frames, .. } = seen_now {
                    lock(&seen).push((ns, frames));
                }
            })),
        )
        .unwrap();
        let taps = Taps::default();
        taps.add(1, tap.sender());
        let format = Format {
            rate: 48_000,
            channels: 1,
            sample: SampleFormat::F32,
        };
        for n in 0..20u64 {
            taps.push(&[0.25; 480], format, zero + Duration::from_millis(10 * n));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while lock(&pushes).iter().map(|(_, f)| f).sum::<usize>() < 9000 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(tap);
        let pushes = lock(&pushes).clone();
        let mut end = 0u64;
        for (ns, frames) in &pushes {
            assert_eq!(*ns, time_of(end), "continuous: {pushes:?}");
            end += *frames as u64;
        }
        assert!(end >= 9000, "{end} frames");
    }

    /// Two parts: part 1 from 0 ms to 200 ms, part 2 from 100 ms on. Each joins at its first
    /// samples with a track of its own, continuous from there; part 1's queued packets are pushed
    /// before it leaves, and one sent after its removal is dropped.
    #[test]
    fn a_parts_tap_runs_a_lane_per_part() {
        let log: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let seen = Arc::clone(&log);
        let zero = Instant::now();
        let tap = RecordTap::start_with(
            zero,
            Time::Real,
            "test",
            true,
            Recorded(Arc::new(move |event| lock(&seen).push(event))),
        )
        .unwrap();
        let sender = tap.sender();
        let format = Format {
            rate: 48_000,
            channels: 2,
            sample: SampleFormat::F32,
        };
        let packet = [0.25; 960];
        for n in 0..20u64 {
            let at = zero + Duration::from_millis(10 * n);
            sender.push_part(1, &packet, format, at);
            if n >= 10 {
                sender.push_part(2, &packet, format, at);
            }
        }
        sender.part_removed(1);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !lock(&log).contains(&Seen::Remove(1)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        // A packet after the removal is dropped.
        sender.push_part(1, &packet, format, zero + Duration::from_millis(200));
        // Silence fills part 2 from 200 ms behind real time (see SILENCE_LAG).
        std::thread::sleep(Duration::from_millis(150));
        drop(tap);
        let log = lock(&log).clone();
        let added: Vec<u64> = log
            .iter()
            .filter_map(|e| if let Seen::Add(part) = e { Some(*part) } else { None })
            .collect();
        assert_eq!(added, [1, 2], "{log:?}");
        let removed = log.iter().position(|e| *e == Seen::Remove(1)).expect("part 1 removed");
        for part in [1, 2] {
            let pushes: Vec<(u64, usize, bool)> = log
                .iter()
                .filter_map(|e| match *e {
                    Seen::Push {
                        part: p,
                        ns,
                        frames,
                        loud,
                    } if p == part => Some((ns, frames, loud)),
                    _ => None,
                })
                .collect();
            let first = pushes[0].0;
            let start = if part == 1 { 0 } else { 100_000_000 };
            assert!(first.abs_diff(start) <= 1_000_000, "part {part} starts at {first} ns");
            let mut end = u64::try_from(frame_at(i128::from(first))).unwrap();
            for (ns, frames, _) in &pushes {
                assert_eq!(*ns, time_of(end), "part {part} continuous: {pushes:?}");
                end += *frames as u64;
            }
            let loud: usize = pushes.iter().filter(|p| p.2).map(|p| p.1).sum();
            if part == 1 {
                // 200 ms in, less the follower's interpolation frames; nothing after its removal.
                assert!((9500..=9600).contains(&loud), "part 1: {loud} frames of sound");
                let last = log
                    .iter()
                    .rposition(|e| matches!(e, Seen::Push { part: 1, .. }))
                    .unwrap();
                assert!(last < removed, "{log:?}");
            } else {
                assert!((4700..=4800).contains(&loud), "part 2: {loud} frames of sound");
            }
        }
    }

    /// Only stops a hung test: nothing is measured with it.
    const LIMIT: Duration = Duration::from_secs(120);

    /// The audio tracks of `path` (title, end in s, the decoded samples' RMS in each 10 ms).
    fn audio_tracks(path: &std::path::Path) -> Vec<(Option<String>, f64, Vec<f64>)> {
        use gst::prelude::*;
        type Read = (Option<String>, u64, Vec<(f64, u64)>);
        let pipeline = gst::parse::launch("filesrc name=file ! qtdemux name=demux")
            .unwrap()
            .downcast::<gst::Pipeline>()
            .unwrap();
        let file = pipeline.by_name("file").unwrap();
        file.set_property("location", path.to_string_lossy().as_ref());
        let demux = pipeline.by_name("demux").unwrap();
        let tracks: Arc<Mutex<Vec<Read>>> = Arc::default();
        let weak = pipeline.downgrade();
        let found = Arc::clone(&tracks);
        demux.connect_pad_added(move |_, pad| {
            let caps = pad.current_caps().unwrap();
            let pipeline = weak.upgrade().unwrap();
            let video = caps.structure(0).unwrap().name().starts_with("video");
            let description = if video {
                "queue ! fakesink sync=false"
            } else {
                "queue ! aacparse ! avdec_aac ! audioconvert ! audio/x-raw,format=F32LE,channels=2 ! \
                 appsink name=out sync=false"
            };
            let bin = gst::parse::bin_from_description(description, true).unwrap();
            pipeline.add(&bin).unwrap();
            pad.link(&bin.static_pad("sink").unwrap()).unwrap();
            if !video {
                let index = {
                    let mut tracks = lock(&found);
                    tracks.push((None, 0, Vec::new()));
                    tracks.len() - 1
                };
                let tags = Arc::clone(&found);
                pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                    if let Some(gst::PadProbeData::Event(event)) = &info.data
                        && let gst::EventView::Tag(tag) = event.view()
                        && let Some(title) = tag.tag().get::<gst::tags::Title>()
                    {
                        lock(&tags)[index].0 = Some(title.get().to_string());
                    }
                    gst::PadProbeReturn::Ok
                });
                let sink = bin.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
                let tracks = Arc::clone(&found);
                sink.set_callbacks(
                    gst_app::AppSinkCallbacks::builder()
                        .new_sample(move |sink| {
                            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                            let buffer = sample.buffer().unwrap();
                            let pts = buffer.pts().map_or(0, |p| p.nseconds());
                            let mut tracks = lock(&tracks);
                            let track = &mut tracks[index];
                            let map = buffer.map_readable().unwrap();
                            let samples = map.as_slice().as_chunks::<4>().0;
                            for (i, b) in samples.iter().enumerate() {
                                let at = pts + (i / CHANNELS) as u64 * 1_000_000_000 / u64::from(OUTPUT_RATE);
                                let half = (at / 10_000_000) as usize;
                                if track.2.len() <= half {
                                    track.2.resize(half + 1, (0.0, 0));
                                }
                                let s = f64::from(f32::from_le_bytes(*b));
                                track.2[half].0 += s * s;
                                track.2[half].1 += 1;
                            }
                            let end = pts + buffer.duration().map_or(0, |d| d.nseconds());
                            track.1 = track.1.max(end);
                            Ok(gst::FlowSuccess::Ok)
                        })
                        .build(),
                );
            }
            bin.sync_state_with_parent().unwrap();
        });
        pipeline.set_state(gst::State::Playing).unwrap();
        let message = pipeline
            .bus()
            .unwrap()
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(LIMIT.as_secs()),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .expect("the read-back ends");
        assert!(matches!(message.view(), gst::MessageView::Eos(_)), "{message:?}");
        pipeline.set_state(gst::State::Null).unwrap();
        lock(&tracks)
            .iter()
            .map(|(title, end, halves)| {
                let rms = halves.iter().map(|(sq, n)| (sq / (*n).max(1) as f64).sqrt()).collect();
                (title.clone(), *end as f64 / 1e9, rms)
            })
            .collect()
    }

    /// A 44.1 kHz mono input 50 ppm fast through a tap into a real recording, with a second
    /// missing in the middle (a disconnect): its track and the mix are as long as the video, the
    /// missing second is silence, the rest is sound. On simulated time (reliability research R5).
    #[test]
    fn a_tap_records_a_continuous_track_through_a_gap() {
        use gst::prelude::*;
        use record::encoders::{Codec, Encoder, Vendor};
        use record::pipeline::{Plan, RecordEvent, Recorder, Track as Source};

        gst::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tap.mp4");
        let plan = Plan {
            output: record::pipeline::Output::File(path.clone()),
            tracks: record::pipeline::Tracks::Separate,
            audio_kbps: record::pipeline::RECORDING_AUDIO_KBPS,
            input_size: None,
            live: false,
            width: 320,
            height: 180,
            fps: 30,
            input_format: capture::PixelFormat::Nv12,
            input_memory: record::pipeline::InputMemory::System,
            input_range: capture::Range::Limited,
            input_matrix: None,
            encoder: Encoder {
                codec: Codec::H264,
                element: "x264enc",
                vendor: Vendor::Software,
            },
            bitrate_kbps: 500,
            sources: vec![Source {
                title: "Input".into(),
                volume: 1.0,
                parts: false,
            }],
        };
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let delay = Duration::from_millis(10);
        let recorder = Recorder::start_simulated(plan, delay, move |event| {
            let _ = lock(&sender).send(event);
        })
        .unwrap();
        let zero = recorder.zero();
        let tap = RecordTap::start_simulated(recorder.audio(0).unwrap(), zero, "test", delay).unwrap();
        let taps = Taps::default();
        taps.add(1, tap.sender());

        let video = gst::parse::launch(
            "videotestsrc ! video/x-raw,format=NV12,width=320,height=180,framerate=30/1 ! \
             appsink name=out sync=false max-buffers=4",
        )
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let frames = video.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
        video.set_state(gst::State::Playing).unwrap();

        const SECONDS: u64 = 3;
        let format = Format {
            rate: 44_100,
            channels: 1,
            sample: SampleFormat::F32,
        };
        let input = recorder.video();
        let (mut frame, mut packet) = (0u64, 0u64);
        let frame_ns = 1_000_000_000 / 30;
        let packet_ns = 10_000_000;
        let fast = 1.0 + 50e-6;
        let mut phase = 0.0f64;
        while frame < SECONDS * 30 || packet < SECONDS * 100 {
            let (next_frame, next_packet) = (frame * frame_ns, packet * packet_ns);
            let next = next_frame.min(next_packet);
            let at = zero + Duration::from_nanos(next);
            if next == next_frame {
                input.push(frames.pull_sample().unwrap().buffer_owned().unwrap(), at);
                frame += 1;
            } else {
                // 441 frames a packet at a clock 50 ppm fast: its packets come a bit early.
                let samples: Vec<f32> = (0..441)
                    .map(|_| {
                        phase += 440.0 / 44_100.0;
                        (0.3 * (phase * std::f64::consts::TAU).sin()) as f32
                    })
                    .collect();
                let captured = zero + Duration::from_nanos((next_packet as f64 / fast) as u64);
                // Nothing comes in the missing second: only the time goes on.
                let missing = (100..200).contains(&packet);
                taps.push(if missing { &[] } else { &samples }, format, captured);
                packet += 1;
            }
        }
        // As the device source will: the tap first, then the recording.
        tap.finish();
        recorder.stop();
        loop {
            match events.recv_timeout(LIMIT).expect("Finished comes") {
                RecordEvent::Finished => break,
                RecordEvent::Failed(e) => panic!("recording failed: {e}"),
                _ => {}
            }
        }
        drop(recorder);
        let _ = video.set_state(gst::State::Null);

        let tracks = audio_tracks(&path);
        assert_eq!(tracks.len(), 2, "the mix and the input");
        for (title, end, rms) in &tracks {
            assert!((end - SECONDS as f64).abs() <= 0.25, "{title:?} ends at {end:.3} s");
            // Sound in 0.1–0.9 s and 2.1–2.9 s, silence in 1.1–1.9 s; the edges are left to the
            // encoder's delay.
            let loud = |range: std::ops::Range<usize>| range.clone().all(|bin| rms[bin] > 0.1);
            let quiet = |range: std::ops::Range<usize>| range.clone().all(|bin| rms[bin] < 0.01);
            assert!(loud(10..90) && loud(210..290), "{title:?}: {rms:?}");
            assert!(quiet(110..190), "{title:?}: {rms:?}");
            let silence = (90..110).find(|bin| rms[*bin] < 0.01).map(|bin| bin * 10);
            let sound = (190..210).find(|bin| rms[*bin] > 0.1).map(|bin| bin * 10);
            println!("{title:?}: ends {end:.3} s, silence from {silence:?} ms, sound again from {sound:?} ms");
            // At its own times: within an AAC packet's spread around each edge.
            assert!(
                silence.is_some_and(|ms| (1000..=1030).contains(&ms)),
                "{title:?}: {silence:?}"
            );
            assert!(
                sound.is_some_and(|ms| (1970..=2010).contains(&ms)),
                "{title:?}: {sound:?}"
            );
        }
    }

    /// A real app capture (Windows): `gst-launch-1.0`, started outside this process's tree, plays
    /// a −80 dBFS tone (inaudible) from about 1 s to 3 s, then again from 3.5 s to 5 s as a new process: two parts join and leave an App
    /// source's track, which stays continuous and silent outside them. Plays sound, so it is run
    /// by hand: `cargo test -p capturax an_app_capture -- --ignored --nocapture`.
    #[test]
    #[ignore = "plays an inaudible tone on the default output"]
    fn an_app_capture_records_its_parts() {
        use gst::prelude::*;
        use platform::audio::{Capture, CaptureEvent, CaptureSamples, CaptureTarget};
        use record::encoders::{Codec, Encoder, Vendor};
        use record::pipeline::{Plan, RecordEvent, Recorder, Track as Source};

        struct Feed(TapSender);
        impl CaptureSamples for Feed {
            fn on_samples(&self, part: u64, samples: &[f32], format: Format, captured: Instant) {
                self.0.push_part(part, samples, format, captured);
            }
        }

        const SECONDS: u64 = 6;
        const PLAYS: [(u64, u64); 2] = [(1000, 3000), (3500, 5000)];
        gst::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.mp4");
        let plan = Plan {
            output: record::pipeline::Output::File(path.clone()),
            tracks: record::pipeline::Tracks::Separate,
            audio_kbps: record::pipeline::RECORDING_AUDIO_KBPS,
            input_size: None,
            live: false,
            width: 320,
            height: 180,
            fps: 30,
            input_format: capture::PixelFormat::Nv12,
            input_memory: record::pipeline::InputMemory::System,
            input_range: capture::Range::Limited,
            input_matrix: None,
            encoder: Encoder {
                codec: Codec::H264,
                element: "x264enc",
                vendor: Vendor::Software,
            },
            bitrate_kbps: 500,
            sources: vec![Source {
                title: "gst-launch-1.0".into(),
                volume: 1.0,
                parts: true,
            }],
        };
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let recorder = Recorder::start(plan, move |event| {
            let _ = lock(&sender).send(event);
        })
        .unwrap();
        let zero = recorder.zero();
        let tap = RecordTap::start_parts(recorder.audio(0).unwrap(), zero, "test").unwrap();
        let removed = tap.sender();
        let seen: Arc<Mutex<Vec<(u64, CaptureEvent)>>> = Arc::default();
        let log = Arc::clone(&seen);
        let mut capture = Capture::open(
            CaptureTarget::App("gst-launch-1.0".into()),
            Arc::new(Feed(tap.sender())),
            move |event| {
                if let CaptureEvent::PartRemoved(part) = event {
                    removed.part_removed(part);
                }
                lock(&log).push((zero.elapsed().as_millis() as u64, event));
            },
        );

        let video = gst::parse::launch(
            "videotestsrc ! video/x-raw,format=NV12,width=320,height=180,framerate=30/1 ! \
             appsink name=out sync=false max-buffers=4",
        )
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let frames = video.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
        video.set_state(gst::State::Playing).unwrap();
        let input = recorder.video();
        // Started outside this process's tree (CapturaX's own tree is never captured), from a
        // thread of its own: the start takes a while.
        let tones = std::thread::spawn(move || {
            for (from, to) in PLAYS {
                if let Some(wait) = (zero + Duration::from_millis(from)).checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                let started = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        "(Start-Process gst-launch-1.0.exe -WindowStyle Hidden -PassThru -ArgumentList \
                         '-q audiotestsrc volume=0.0001 is-live=true ! wasapi2sink').Id",
                    ])
                    .output()
                    .expect("powershell runs");
                let pid = String::from_utf8_lossy(&started.stdout).trim().to_string();
                if let Some(wait) = (zero + Duration::from_millis(to)).checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                let _ = std::process::Command::new("taskkill")
                    .args(["/F", "/PID", &pid])
                    .output();
            }
        });
        for frame in 0..SECONDS * 30 {
            let at = zero + Duration::from_nanos(frame * 1_000_000_000 / 30);
            if let Some(wait) = at.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
            input.push(frames.pull_sample().unwrap().buffer_owned().unwrap(), at);
        }
        tones.join().unwrap();
        capture.close();
        std::thread::sleep(Duration::from_millis(100));
        drop(tap);
        std::thread::sleep(Duration::from_millis(50));
        recorder.stop();
        loop {
            match events.recv_timeout(Duration::from_secs(10)).expect("Finished comes") {
                RecordEvent::Finished => break,
                RecordEvent::Failed(e) => panic!("recording failed: {e}"),
                _ => {}
            }
        }
        drop(recorder);
        let _ = video.set_state(gst::State::Null);

        let log = lock(&seen).clone();
        println!("capture events (ms since zero): {log:?}");
        let at = |added: bool| -> Vec<usize> {
            log.iter()
                .filter(|(_, e)| {
                    if added {
                        matches!(e, CaptureEvent::PartAdded(_))
                    } else {
                        matches!(e, CaptureEvent::PartRemoved(_))
                    }
                })
                .map(|(ms, _)| *ms as usize / 10)
                .collect()
        };
        let (added, removed) = (at(true), at(false));
        assert_eq!((added.len(), removed.len()), (2, 2), "{log:?}");

        let tracks = audio_tracks(&path);
        assert_eq!(tracks.len(), 2, "the mix and the app");
        for (title, end, rms) in &tracks {
            assert!((end - SECONDS as f64).abs() <= 0.25, "{title:?} ends at {end:.3} s");
            // A −80 dBFS sine has an RMS of 7e-5. Bins of 10 ms. Each part's sound comes about
            // 100 ms after it joins and ends about 130 ms before it leaves (the process killed);
            // those edges and the encoder's delay are left out.
            let loud = |range: std::ops::Range<usize>| range.clone().all(|bin| rms[bin] > 3e-5);
            let quiet = |range: std::ops::Range<usize>| range.clone().all(|bin| rms[bin] < 1e-5);
            for part in 0..2 {
                assert!(
                    loud(added[part] + 25..removed[part] - 25),
                    "{title:?} part {part}: {rms:?}"
                );
            }
            assert!(
                quiet(10..added[0] - 10) && quiet(removed[0] + 10..added[1] - 10) && quiet(removed[1] + 10..590),
                "{title:?}: {rms:?}"
            );
            let first = rms.iter().position(|r| *r > 3e-5).map(|bin| bin * 10);
            println!("{title:?}: ends {end:.3} s, first sound at {first:?} ms");
        }
    }
}
