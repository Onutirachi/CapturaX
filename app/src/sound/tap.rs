//! A recording tap (data-model.md "Audio routing"): one source's samples, from the preview's
//! input or a capture stream, into its recording track. The audio thread only copies each packet
//! into a pooled buffer and sends it through a bounded channel ([`Taps::push`]); the tap's own
//! thread runs the rate follower (research R2) and pushes 48 kHz stereo into the recording, as one
//! track continuous from the recording's zero ([`Track`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ::audio::follower::{Follower, OUTPUT_CHANNELS, OUTPUT_RATE};
use ::audio::resample;
use platform::audio::Format;

use crate::inputs::TapId;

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
/// zero, ns.
pub struct Track<P: FnMut(&[f32], u64)> {
    push: P,
    /// Frames the track has.
    end: u64,
    silence: Vec<f32>,
}

impl<P: FnMut(&[f32], u64)> Track<P> {
    pub fn new(push: P) -> Self {
        Self {
            push,
            end: 0,
            silence: Vec::new(),
        }
    }

    /// Interleaved stereo `samples` whose first frame is at `ns` since zero (negative: before).
    pub fn samples(&mut self, ns: i128, samples: &[f32]) {
        let frames = (samples.len() / CHANNELS) as i128;
        let start = frame_at(ns);
        let end = i128::from(self.end);
        if start + frames <= end {
            return;
        }
        let skip = if start > end + i128::from(CONTINUOUS) {
            self.fill(u64::try_from(start).unwrap_or(0));
            0
        } else {
            // Within the rounding: continues the track; earlier: its head is cut.
            usize::try_from(end - start).unwrap_or(0)
        };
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
}

/// One packet from an audio thread.
struct Packet {
    samples: Vec<f32>,
    format: resample::Format,
    captured: Instant,
}

/// The audio threads' side of a tap: copies a packet into a pooled buffer and sends it; never
/// blocks (a full channel drops the packet, a busy pool allocates).
#[derive(Clone)]
pub struct TapSender {
    packets: SyncSender<Packet>,
    pool: Arc<Mutex<Receiver<Vec<f32>>>>,
    dropped: Arc<AtomicU64>,
}

impl TapSender {
    fn push(&self, samples: &[f32], format: Format, captured: Instant) {
        let spare = self.pool.try_lock().ok().and_then(|pool| pool.try_recv().ok());
        let mut buffer = spare.unwrap_or_default();
        buffer.clear();
        buffer.extend_from_slice(samples);
        let packet = Packet {
            samples: buffer,
            format: resample::Format {
                rate: format.rate,
                channels: format.channels,
            },
            captured,
        };
        if let Err(TrySendError::Full(_)) = self.packets.try_send(packet) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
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
        Self::start_with(zero, name, move |samples, pts| input.push(samples, pts))
    }

    fn start_with(zero: Instant, name: &str, push: impl FnMut(&[f32], u64) + Send + 'static) -> std::io::Result<Self> {
        let (packets, received) = sync_channel::<Packet>(PACKETS);
        let (give_back, pool) = sync_channel::<Vec<f32>>(PACKETS);
        for _ in 0..PACKETS {
            let _ = give_back.try_send(Vec::with_capacity(BUFFER_SAMPLES));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let ratio = Arc::new(AtomicU64::new(1.0f64.to_bits()));
        let thread = std::thread::Builder::new().name(format!("record-tap {name}")).spawn({
            let stop = Arc::clone(&stop);
            let ratio = Arc::clone(&ratio);
            move || run(&received, &give_back, &stop, &ratio, zero, push)
        })?;
        Ok(Self {
            sender: TapSender {
                packets,
                pool: Arc::new(Mutex::new(pool)),
                dropped: Arc::new(AtomicU64::new(0)),
            },
            stop,
            ratio,
            _thread: thread,
        })
    }

    pub fn sender(&self) -> TapSender {
        self.sender.clone()
    }

    /// The follower's read rate over the input's nominal one.
    pub fn ratio(&self) -> f64 {
        f64::from_bits(self.ratio.load(Ordering::Relaxed))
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

/// The tap's thread.
fn run(
    received: &Receiver<Packet>,
    give_back: &SyncSender<Vec<f32>>,
    stop: &AtomicBool,
    ratio: &AtomicU64,
    zero: Instant,
    push: impl FnMut(&[f32], u64),
) {
    let origin = zero.checked_sub(BEFORE_ZERO).unwrap_or(zero);
    let offset = zero.duration_since(origin).as_nanos() as i128;
    let mut track = Track::new(push);
    let mut follower: Option<Follower> = None;
    let mut out = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        match received.recv_timeout(POLL) {
            Ok(packet) => {
                if follower.as_ref().is_none_or(|f| f.input() != packet.format) {
                    follower = Some(Follower::new(packet.format));
                }
                let follower = follower.as_mut().expect("made above");
                let captured = packet.captured.saturating_duration_since(origin).as_nanos();
                out.clear();
                if let Some(pts) = follower.push(&packet.samples, u64::try_from(captured).unwrap_or(u64::MAX), &mut out)
                {
                    track.samples(i128::from(pts) - offset, &out);
                }
                ratio.store(follower.ratio().to_bits(), Ordering::Relaxed);
                let _ = give_back.try_send(packet.samples);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if let Some(behind) = zero.elapsed().checked_sub(SILENCE_LAG) {
            let frame = frame_at(behind.as_nanos() as i128);
            track.fill(u64::try_from(frame).unwrap_or(0));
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

    #[test]
    fn a_tap_follows_its_packets_into_a_continuous_track() {
        let pushes = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&pushes);
        let zero = Instant::now();
        let tap = RecordTap::start_with(zero, "test", move |samples: &[f32], ns: u64| {
            lock(&seen).push((ns, samples.len() / CHANNELS));
        })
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
                gst::ClockTime::from_seconds(30),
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
    /// missing second is silence, the rest is sound.
    #[test]
    fn a_tap_records_a_continuous_track_through_a_gap() {
        use gst::prelude::*;
        use record::encoders::{Codec, Encoder, Vendor};
        use record::pipeline::{Plan, RecordEvent, Recorder, Track as Source};

        gst::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tap.mp4");
        let plan = Plan {
            path: path.clone(),
            width: 320,
            height: 180,
            fps: 30,
            input_format: capture::PixelFormat::Nv12,
            input_memory: record::pipeline::InputMemory::System,
            input_range: capture::Range::Limited,
            encoder: Encoder {
                codec: Codec::H264,
                element: "x264enc",
                vendor: Vendor::Software,
            },
            bitrate_kbps: 500,
            sources: vec![Source {
                title: "Input".into(),
                volume: 1.0,
            }],
            system_parts: false,
        };
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let recorder = Recorder::start(plan, move |event| {
            let _ = lock(&sender).send(event);
        })
        .unwrap();
        let zero = recorder.zero();
        let tap = RecordTap::start(recorder.audio(0).unwrap(), zero, "test").unwrap();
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
            if let Some(wait) = at.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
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
                if !(100..200).contains(&packet) {
                    taps.push(&samples, format, captured);
                }
                packet += 1;
            }
        }
        // As the device source will: the tap first, then the recording.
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
        }
    }
}
