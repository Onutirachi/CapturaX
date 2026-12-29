//! The recording pipeline built from a plan (research R3), and the copy of a stopped recording
//! into a plain MP4 (FR-028).
//!
//! ```text
//! appsrc(video) ! videoconvert ! limited-range caps ! encoder ! parser ───────────────┐
//!   (YUV input: appsrc ! videoconvert ! 16-bit caps, any while its matrix is the       │
//!    output's ! videoconvert ! …)                                                     │
//!   (D3D12 input: appsrc ! encoder ! parser, with, before the encoder, for one that   │
//!    takes D3D11 only: d3d12download ! D3D11 caps                                     │
//!    takes neither:    d3d12download ! videoconvert ! caps)                           │
//! appsrc(source) ! volume ! tee ─┬─ queue ! audioconvert ! avenc_aac ! taginject ────┤
//!                                └─ queue ─┐                                          │
//! … one appsrc ! volume ! tee per source … ├ audiomixer ! avenc_aac ! taginject(Mix) ─┤
//!                                          ┘           mp4mux fragment-duration=1000 ! filesink
//! ```
//!
//! The live (live research R2, R3) is the same pipeline with [`Output::Stream`] and
//! [`Tracks::MixOnly`]: each source's `volume` goes straight into the `audiomixer`, one AAC track
//! without a title, and `isofmp4mux` (1 s fragments, 100 ms chunks) into an `appsink` whose bytes
//! go to `on_bytes`. An input of another size ([`Plan::input_size`]) is scaled with borders
//! before the encoder: `videoscale` for system memory, `d3d12convert` for D3D12 memory.
//!
//! A source summed from parts (`Track::parts`: System or an app, research R10) has a mixer in
//! place of its `appsrc`: `audiotestsrc wave=silence ! audiomixer`, with one `appsrc` per part
//! linked in and released while recording.
//!
//! Every buffer's `pts` is its time since the recording's zero ([`Recorder::zero`]) on the
//! monotonic clock, and the pipeline's base time is set to that zero on GStreamer's system clock
//! (monotonic), so its running time is the same clock (research R2).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use gst::prelude::*;
use gst_audio::gst_base::prelude::AggregatorPadExt as _;

use crate::balance::Balance;
use crate::encoders::{self, Codec, Encoder, Failure};
use crate::feeder::{Counts, FILE_TOLERANCE, Feeder, Queue, Time};
use crate::overload::{Frames, Overload};

/// The mix track's title, first after the video (FR-021).
pub const MIX_TITLE: &str = "Mix";
/// The audio the sources push: 48 kHz stereo `f32`, interleaved (research R2).
pub const AUDIO_RATE: u32 = 48_000;
pub const AUDIO_CHANNELS: u32 = 2;
/// Each AAC track's bitrate for a recording, in kb/s (research R3).
pub const RECORDING_AUDIO_KBPS: u32 = 160;
/// The live's one AAC track, in kb/s (live spec Assumptions).
pub const LIVE_AUDIO_KBPS: u32 = 128;
/// The samples `avenc_aac` (FFmpeg's AAC encoder) puts before the first input sample: one packet.
const AAC_PRIMING: u64 = 1024;
/// One fragment a second (research R3): a killed recording keeps every second written.
const FRAGMENT_MS: u32 = 1000;
/// The live's fragments: one a second, each starting on a key frame the muxer asks for (live
/// research R2, R3).
const STREAM_FRAGMENT: Duration = Duration::from_secs(1);
/// The live's chunks: a `moof` + `mdat` holding both tracks every 100 ms (live research R2).
const STREAM_CHUNK: Duration = Duration::from_millis(100);
/// How long the mix waits for a late source before it mixes without it.
const MIX_LATENCY: Duration = Duration::from_millis(200);
/// What a source's `appsrc` holds before it drops its oldest buffers (the encoder is too slow, or
/// the pipeline stalled): a tap's thread is never blocked.
const SOURCE_QUEUE: Duration = Duration::from_secs(1);
/// The same for the pictures of a live, where one that waited longer is late for every viewer: 15 at 60 fps,
/// within what OBS holds (6 by default, 16 at most).
const LIVE_VIDEO_QUEUE: Duration = Duration::from_millis(250);
/// The most the raw pictures waiting may take in memory, whatever the time: OBS's most at 4K, 16 pictures.
const VIDEO_QUEUE_BYTES: u64 = 200_000_000;
/// The most latency the sources declare they can absorb (x264 alone can hold a second or two).
const MAX_LATENCY: Duration = Duration::from_secs(10);
/// What each stream of a copy may hold: a few fragments.
const COPY_QUEUE: Duration = Duration::from_secs(3);
/// How often the bus thread looks at its flag and the file's size.
const POLL: Duration = Duration::from_millis(100);
/// The period of the `Size` event and of the look at the frames lost.
const SIZE_PERIOD: Duration = Duration::from_secs(1);

/// One audio source: its track's title (FR-021) and volume (FR-022).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub title: String,
    /// 0.0–1.0.
    pub volume: f32,
    /// Summed from parts (System or an app, research R10): the input takes
    /// [`AudioInput::add_part`] and its kin, and the track runs silent while no part plays.
    pub parts: bool,
}

/// Where the video input's frames are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMemory {
    /// System memory: a device's tap, in its own format and range (mapped to limited range here).
    System,
    /// NV12 in D3D12 memory, already in the plan's size and limited range: a screen session's
    /// tap (Windows, research R7). Copied on the graphics card for an encoder that takes D3D11
    /// memory only, downloaded for one that takes neither.
    D3d12,
}

/// What the muxer's bytes become.
#[derive(Clone)]
pub enum Output {
    /// A recording: a fragmented MP4 file (`mp4mux`).
    File(PathBuf),
    /// The live (live research R2): `isofmp4mux` with 1 s fragments and 100 ms chunks into an
    /// `appsink`. `on_bytes` gets the muxer's output in order, on the streaming thread; it must not
    /// block.
    Stream { on_bytes: OnBytes },
}

/// [`Output::Stream`]'s receiver of the muxer's bytes.
pub type OnBytes = Arc<dyn Fn(&[u8]) + Send + Sync>;

impl Output {
    /// The file a recording writes; none for a stream.
    pub fn file(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Stream { .. } => None,
        }
    }

    /// How late a frame may come and still get its own slot: a file waits, a live does not
    /// (reliability FR-008, FR-009).
    fn tolerance(&self) -> Duration {
        match self {
            Self::File(_) => FILE_TOLERANCE,
            Self::Stream { .. } => Duration::ZERO,
        }
    }

    /// What the log calls it: the file, or "stream".
    fn label(&self) -> String {
        match self {
            Self::File(path) => path.display().to_string(),
            Self::Stream { .. } => "stream".into(),
        }
    }
}

impl std::fmt::Debug for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(path) => f.debug_tuple("File").field(path).finish(),
            Self::Stream { .. } => f.write_str("Stream"),
        }
    }
}

/// The audio tracks made from the sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracks {
    /// The mix first, then one track per source (a recording, its FR-021).
    Separate,
    /// The mix only (the live, its FR-009): the sources go straight into the mixer, and the track
    /// has no title.
    MixOnly,
}

/// The recording settings in effect (data-model.md), fixed at Start.
#[derive(Debug, Clone)]
pub struct Plan {
    pub output: Output,
    pub tracks: Tracks,
    /// Per AAC track: [`RECORDING_AUDIO_KBPS`] or [`LIVE_AUDIO_KBPS`].
    pub audio_kbps: u32,
    /// The output's size; the input's too unless [`input_size`](Self::input_size) says otherwise.
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// The input's size when it differs from `width × height` (a lower device mode for the live,
    /// or a screen session sized for the recording): scaled with borders before the encoder (live
    /// research R10).
    pub input_size: Option<(u32, u32)>,
    /// The pixel format the video input pushes (NV12 for [`InputMemory::D3d12`]).
    pub input_format: capture::PixelFormat,
    pub input_memory: InputMemory,
    /// The range of the input's values; the file is always limited range (research R6).
    pub input_range: capture::Range,
    /// The matrix a device declares for a YUV input in system memory; None: the input height's
    /// (research R6). The output is always in its own height's.
    pub input_matrix: Option<capture::Matrix>,
    pub encoder: Encoder,
    pub bitrate_kbps: u32,
    /// The live's low-delay encoder settings ([`encoders::configure_live`], live research R3).
    pub live: bool,
    /// The sources in track order (System first when on); the mix is made by the pipeline and is
    /// first in the file. Empty: video only.
    pub sources: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError {
    /// The encoder could not start or stopped working, and whether that repeats.
    EncoderFailed(Failure),
    /// No space left on the disk.
    DiskFull,
    /// The file cannot be created or written.
    NotWritable,
    Other(String),
}

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EncoderFailed(_) => f.write_str("the encoder failed"),
            Self::DiskFull => f.write_str("the disk is full"),
            Self::NotWritable => f.write_str("the file cannot be written"),
            Self::Other(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for RecordError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordEvent {
    /// The first frame came out of the encoder; for a stream, the first bytes reached
    /// `on_bytes`.
    Started,
    /// The file's current size, every second (not sent for a stream).
    Size(u64),
    /// The encoder does not keep up: over 5 % of the last 10 s of frames were lost before it
    /// (compatibility FR-008). Once per pipeline, which goes on.
    Overloaded,
    /// The pipeline stopped on an error; the file keeps what was written (a fragmented MP4) and
    /// no `Finished` follows.
    Failed(RecordError),
    /// End of stream reached: the file is a finished (fragmented) MP4.
    Finished,
}

/// What the recording did, for the `[record]` line (contracts/stats.md).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordStats {
    /// The feeder's counts since the start.
    pub video: Counts,
    /// Buffers waiting before the encoder.
    pub queue: u64,
    /// Frames given to the encoder's queue and lost there; zero once the pipeline ended.
    pub encoder: Frames,
    /// The file's size; for a stream, the bytes given to `on_bytes`.
    pub size: u64,
}

type OnEvent = Arc<dyn Fn(RecordEvent) + Send + Sync>;

/// The video input: frames from a tap, paced by the feeder (research R8).
#[derive(Clone)]
pub struct VideoInput {
    feeder: Arc<Feeder>,
}

impl VideoInput {
    /// A frame in the plan's format and size, captured at `captured`.
    pub fn push(&self, buffer: gst::Buffer, captured: Instant) {
        self.feeder.push(buffer, captured);
    }

    /// [`push`](Self::push) for a frame that reaches the recorder at `arrival`, on simulated time
    /// only ([`Recorder::start_simulated`]).
    #[cfg(feature = "test-support")]
    pub fn push_arriving(&self, buffer: gst::Buffer, captured: Instant, arrival: Instant) {
        self.feeder.push_arriving(buffer, captured, arrival);
    }
}

/// One source's audio input: a single stream, or System summed from parts (research R10).
#[derive(Clone)]
pub struct AudioInput {
    feed: Feed,
}

#[derive(Clone)]
enum Feed {
    Single(gst_app::AppSrc),
    Parts(Arc<Parts>),
}

impl AudioInput {
    /// Interleaved 48 kHz stereo samples whose first frame is at `pts` ns since the recording's
    /// zero ([`Recorder::zero`]), as the follower stamps them (research R2). Ignored by an input
    /// made of parts ([`Track::parts`]): its samples come by part.
    pub fn push(&self, samples: &[f32], pts: u64) {
        match &self.feed {
            Feed::Single(source) => push_samples(source, samples, pts),
            Feed::Parts(_) => log::debug!("record: a push into a parts source without a part"),
        }
    }

    /// A part joins the source's mix (a process loopback stream, research R10) while recording; an
    /// id already in use, or one after `stop()`, is ignored. Only for an input made of parts.
    pub fn add_part(&self, id: u64) {
        if let Feed::Parts(parts) = &self.feed {
            parts.add(id);
        }
    }

    /// Part `id`'s samples, as [`push`](Self::push); ignored for a part not added or removed.
    pub fn push_part(&self, id: u64, samples: &[f32], pts: u64) {
        if let Feed::Parts(parts) = &self.feed {
            parts.push(id, samples, pts);
        }
    }

    /// Part `id` leaves the source's mix: what it pushed is still mixed, then its input is released.
    pub fn remove_part(&self, id: u64) {
        if let Feed::Parts(parts) = &self.feed {
            parts.remove(id);
        }
    }

    /// The end of stream into the input (every part's and the silence's for parts).
    fn end(&self) {
        match &self.feed {
            Feed::Single(source) => {
                let _ = source.end_of_stream();
            }
            Feed::Parts(parts) => parts.end(),
        }
    }
}

fn push_samples(source: &gst_app::AppSrc, samples: &[f32], pts: u64) {
    let frames = samples.len() as u64 / u64::from(AUDIO_CHANNELS);
    if frames == 0 {
        return;
    }
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut buffer = gst::Buffer::from_mut_slice(bytes);
    {
        let buffer = buffer.get_mut().expect("a new buffer is writable");
        buffer.set_pts(gst::ClockTime::from_nseconds(pts));
        buffer.set_duration(gst::ClockTime::from_nseconds(
            frames * 1_000_000_000 / u64::from(AUDIO_RATE),
        ));
    }
    if let Err(e) = source.push_buffer(buffer) {
        log::debug!("record: audio push refused: {e:?}");
    }
}

/// A source summed from parts (research R10): one `appsrc` per part into its own mixer, which
/// also mixes a live silence so the track runs on while no part plays.
struct Parts {
    pipeline: gst::Pipeline,
    mixer: gst::Element,
    silence: gst::Element,
    state: Mutex<PartsState>,
}

#[derive(Default)]
struct PartsState {
    live: HashMap<u64, Part>,
    /// Parts sent their end of stream; released once the mixer took all they pushed.
    ending: Vec<Part>,
    stopped: bool,
}

struct Part {
    source: gst_app::AppSrc,
    pad: gst::Pad,
}

impl Parts {
    /// A part whose thread panicked with the lock held does not end the others (reliability
    /// FR-013): the state stays consistent between statements.
    fn lock(&self) -> MutexGuard<'_, PartsState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, id: u64) {
        let mut state = self.lock();
        self.reap(&mut state);
        if state.stopped || state.live.contains_key(&id) {
            return;
        }
        match self.link() {
            Ok(part) => {
                log::info!("record: parts: part {id} added");
                state.live.insert(id, part);
            }
            Err(e) => log::warn!("record: parts: part {id} not added: {e}"),
        }
    }

    /// A new `appsrc` linked into the mixer and started.
    fn link(&self) -> Result<Part, RecordError> {
        let source = source(&audio_caps());
        self.pipeline.add(&source).map_err(other)?;
        let Some(pad) = self.mixer.request_pad_simple("sink_%u") else {
            let _ = self.pipeline.remove(&source);
            return Err(RecordError::Other("audiomixer gave no pad".into()));
        };
        let part = Part { source, pad };
        let linked = part
            .source
            .static_pad("src")
            .expect("appsrc has a src pad")
            .link(&part.pad)
            .map_err(other)
            .and_then(|_| part.source.sync_state_with_parent().map_err(other));
        match linked {
            Ok(()) => Ok(part),
            Err(e) => {
                self.release(&part);
                Err(e)
            }
        }
    }

    fn push(&self, id: u64, samples: &[f32], pts: u64) {
        let source = {
            let state = self.lock();
            state.live.get(&id).map(|part| part.source.clone())
        };
        if let Some(source) = source {
            push_samples(&source, samples, pts);
        }
    }

    fn remove(&self, id: u64) {
        let mut state = self.lock();
        if let Some(part) = state.live.remove(&id) {
            log::info!("record: parts: part {id} removed");
            let _ = part.source.end_of_stream();
            state.ending.push(part);
        }
        self.reap(&mut state);
    }

    /// Releases the ending parts the mixer drained: an aggregator pad is EOS only once the end of
    /// stream was taken after every buffer before it.
    fn reap(&self, state: &mut PartsState) {
        state.ending.retain(|part| {
            let drained = part
                .pad
                .downcast_ref::<gst_audio::gst_base::AggregatorPad>()
                .is_some_and(|pad| pad.is_eos());
            if drained {
                self.release(part);
            }
            !drained
        });
    }

    fn release(&self, part: &Part) {
        let _ = part.source.set_state(gst::State::Null);
        self.mixer.release_request_pad(&part.pad);
        let _ = self.pipeline.remove(&part.source);
    }

    fn end(&self) {
        let mut state = self.lock();
        state.stopped = true;
        for part in state.live.values() {
            let _ = part.source.end_of_stream();
        }
        self.silence.send_event(gst::event::Eos::new());
    }
}

/// One recording: the pipeline, its inputs and the thread that watches its bus.
pub struct Recorder {
    pipeline: gst::Pipeline,
    zero: Instant,
    /// The file; none for a stream.
    path: Option<PathBuf>,
    /// The bytes given to `on_bytes` (a stream).
    sent: Arc<AtomicU64>,
    queue: Queue,
    video: VideoInput,
    /// The video encoder: [`Recorder::still`] takes the frame going into it.
    encoder: gst::Element,
    /// Maps a full-range input to limited range (research R6); none for a D3D12 input, already
    /// limited.
    balance: Option<Balance>,
    /// The filter with [`deep_caps`], for a system-memory YUV input.
    deep: Option<gst::Element>,
    input_format: capture::PixelFormat,
    output_height: u32,
    audio: Vec<AudioInput>,
    volumes: Vec<gst::Element>,
    quit: Arc<AtomicBool>,
    bus: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Builds the pipeline for `plan` and starts it. A file that cannot be created is refused
    /// here; an encoder that fails on its first frame comes later as `Failed(EncoderFailed(_))`,
    /// before `Started`.
    pub fn start(plan: Plan, on_event: impl Fn(RecordEvent) + Send + Sync + 'static) -> Result<Recorder, RecordError> {
        Self::start_in(plan, Time::Real, on_event)
    }

    /// [`start`](Self::start) on simulated time, for tests: every frame arrives `delay` after its
    /// capture ([`Time::Simulated`]), and the inputs wait when they are full instead of dropping,
    /// so the file does not depend on the machine's speed (reliability research R5). Video and
    /// sound are pushed in the order of their times, as fast as the caller can. Not for a source
    /// made of parts ([`Track::parts`]), whose silence runs in real time.
    #[cfg(feature = "test-support")]
    pub fn start_simulated(
        plan: Plan,
        delay: Duration,
        on_event: impl Fn(RecordEvent) + Send + Sync + 'static,
    ) -> Result<Recorder, RecordError> {
        Self::start_in(plan, Time::Simulated { delay }, on_event)
    }

    fn start_in(
        plan: Plan,
        time: Time,
        on_event: impl Fn(RecordEvent) + Send + Sync + 'static,
    ) -> Result<Recorder, RecordError> {
        gst::init().map_err(|e| RecordError::Other(e.to_string()))?;
        let on_event: OnEvent = Arc::new(on_event);
        let sent = Arc::new(AtomicU64::new(0));
        let built = build(&plan, on_event.clone(), sent.clone())?;
        #[cfg(feature = "test-support")]
        if let Time::Simulated { .. } = time {
            wait_when_full(&built);
        }
        let label = plan.output.label();
        let pipeline = built.pipeline;

        // The running time is the time since `zero` on the monotonic clock (research R2).
        let clock = gst::SystemClock::obtain();
        pipeline.use_clock(Some(&clock));
        pipeline.set_start_time(gst::ClockTime::NONE);
        let base = clock.time();
        let zero = Instant::now();
        pipeline.set_base_time(base);

        let bus = pipeline.bus().ok_or_else(|| RecordError::Other("no bus".into()))?;
        if pipeline.set_state(gst::State::Playing).is_err() {
            let error = bus
                .pop_filtered(&[gst::MessageType::Error])
                .map(|m| match m.view() {
                    gst::MessageView::Error(e) => map_error(e, Some(&built.encoder)),
                    _ => RecordError::Other("the pipeline did not start".into()),
                })
                .unwrap_or_else(|| RecordError::Other("the pipeline did not start".into()));
            let _ = pipeline.set_state(gst::State::Null);
            log::warn!("record: {label} not started: {error}");
            return Err(error);
        }
        log::info!(
            "record: {label} {}x{}@{}{} {} {} kbps{}, {} source(s){}",
            plan.width,
            plan.height,
            plan.fps,
            plan.input_size
                .map(|(w, h)| format!(" from {w}x{h}"))
                .unwrap_or_default(),
            plan.encoder.element,
            plan.bitrate_kbps,
            if plan.live { " live" } else { "" },
            plan.sources.len(),
            if plan.tracks == Tracks::MixOnly {
                ", mix only"
            } else {
                ""
            },
        );

        let queue = Queue::new(built.video_source.clone());
        let quit = Arc::new(AtomicBool::new(false));
        let watcher = {
            let (pipeline, quit) = (pipeline.clone(), quit.clone());
            let watched = Watched {
                file: plan.output.file().map(Path::to_path_buf),
                label,
                encoder: built.encoder.clone(),
                queue: queue.clone(),
                zero,
            };
            std::thread::Builder::new()
                .name("record-bus".into())
                .spawn(move || watch(&pipeline, &bus, &quit, &watched, &*on_event))
                .map_err(|e| RecordError::Other(e.to_string()))
        };
        let watcher = match watcher {
            Ok(watcher) => watcher,
            Err(e) => {
                let _ = pipeline.set_state(gst::State::Null);
                return Err(e);
            }
        };

        let feeder = Feeder::new(queue.clone(), plan.fps, plan.output.tolerance(), zero, time);
        Ok(Recorder {
            pipeline,
            zero,
            path: plan.output.file().map(Path::to_path_buf),
            sent,
            queue,
            encoder: built.encoder,
            balance: built.balance,
            deep: built.deep,
            input_format: plan.input_format,
            output_height: plan.height,
            video: VideoInput {
                feeder: Arc::new(feeder),
            },
            audio: built.audio,
            volumes: built.volumes,
            quit,
            bus: Some(watcher),
        })
    }

    /// Time zero of every `pts` in the recording.
    pub fn zero(&self) -> Instant {
        self.zero
    }

    pub fn video(&self) -> VideoInput {
        self.video.clone()
    }

    /// Pushes one black frame in the video input's caps as the recording's first, for a source
    /// that gives none at Start (a window minimized then, FR-013); the feeder repeats it until
    /// frames come.
    pub fn push_blank(&self) -> Result<(), RecordError> {
        let caps = self
            .queue
            .source()
            .caps()
            .ok_or_else(|| RecordError::Other("the video input has no caps".into()))?;
        let buffer = blank_frame(&caps)?;
        self.video.push(buffer, Instant::now());
        Ok(())
    }

    /// The next frame going into the encoder, at the recording's size and after its range mapping,
    /// as sRGB (FR-036, research R18): a one-shot probe on the encoder's input hands the buffer to
    /// a short conversion on its own thread (downloaded from the graphics card, then `videoconvert`).
    /// `on_still` gets None when no frame comes within [`STILL_WAIT`] (the recording ended) or the
    /// frame cannot be converted. The feeder repeats frames, so one comes at the recording's rate.
    pub fn still(&self, on_still: impl FnOnce(Option<capture::Still>) + Send + 'static) {
        type OnStill = Box<dyn FnOnce(Option<capture::Still>) + Send>;
        let slot: Arc<Mutex<Option<OnStill>>> = Arc::new(Mutex::new(Some(Box::new(on_still))));
        let take = |slot: &Mutex<Option<OnStill>>| slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(pad) = self.encoder.static_pad("sink") else {
            if let Some(on_still) = take(&slot) {
                on_still(None);
            }
            return;
        };
        let probed = Arc::clone(&slot);
        pad.add_probe(gst::PadProbeType::BUFFER, move |pad, info| {
            if let (Some(on_still), Some(buffer)) = (take(&probed), info.buffer().cloned()) {
                let caps = pad.current_caps();
                let spawned = std::thread::Builder::new().name("record-still".into()).spawn(move || {
                    on_still(caps.and_then(|caps| convert_still(&buffer, &caps)));
                });
                if let Err(e) = spawned {
                    log::warn!("record: no thread for the still: {e}");
                }
            }
            gst::PadProbeReturn::Remove
        });
        let waited = std::thread::Builder::new()
            .name("record-still-wait".into())
            .spawn(move || {
                std::thread::sleep(STILL_WAIT);
                if let Some(on_still) = take(&slot) {
                    log::info!("record: no frame for the still within {STILL_WAIT:?}");
                    on_still(None);
                }
            });
        if let Err(e) = waited {
            log::warn!("record: no thread to wait for the still: {e}");
        }
    }

    /// Source `source`'s input (the plan's order); none past the last source.
    pub fn audio(&self, source: usize) -> Option<AudioInput> {
        self.audio.get(source).cloned()
    }

    /// The input's matrix (`None`: its height's) and range in use changed (recording FR-027): the next
    /// frames are read with them, and the encoder sees no change (compatibility FR-013, research R8).
    /// A D3D12 input has one color only, and an RGB one no matrix: neither changes here.
    pub fn set_input_color(&self, matrix: Option<capture::Matrix>, range: capture::Range) {
        let Some(balance) = &self.balance else {
            return;
        };
        balance.set_full(is_full(self.input_format, range));
        if !is_yuv(self.input_format) {
            return;
        }
        let Some(mut caps) = self.queue.source().caps() else {
            return;
        };
        let height = caps.structure(0).and_then(|s| s.get::<i32>("height").ok()).unwrap_or(0);
        let matrix = capture::frame::matrix_for(matrix, height.unsigned_abs());
        // Limited: the balance makes it so, as in `system_input`.
        let colorimetry = capture::frame::colorimetry_in(matrix, capture::Range::Limited);
        caps.make_mut().set("colorimetry", colorimetry.to_string());
        if let Some(deep) = &self.deep {
            deep.set_property("caps", deep_caps(matrix, self.output_height));
        }
        self.queue.source().set_caps(Some(&caps));
    }

    /// Source `source`'s volume, 0.0–1.0, from the next buffer on (FR-022).
    pub fn set_volume(&self, source: usize, volume: f32) {
        if let Some(element) = self.volumes.get(source) {
            element.set_property("volume", f64::from(volume.clamp(0.0, 1.0)));
        }
    }

    /// Ends the recording at this moment: the end of stream into every sound input now, and into the
    /// video once a file's frames captured by now have come, at most [`FILE_TOLERANCE`] later
    /// ([`Feeder::stop`]), so keep pushing frames until `Finished`. It follows once the file is
    /// complete (for a stream, once the muxer gave its last bytes). Does not block.
    pub fn stop(&self) {
        self.video.feeder.stop();
        for input in &self.audio {
            input.end();
        }
    }

    pub fn stats(&self) -> RecordStats {
        RecordStats {
            video: self.video.feeder.counts(),
            queue: self.queue.waiting(),
            encoder: self.queue.frames(),
            size: match &self.path {
                Some(path) => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                None => self.sent.load(Ordering::Relaxed),
            },
        }
    }
}

impl Drop for Recorder {
    /// Without `stop()` and `Finished`, the file keeps every fragment written (F22).
    fn drop(&mut self) {
        self.video.feeder.halt();
        self.quit.store(true, Ordering::Relaxed);
        if let Some(bus) = self.bus.take() {
            let _ = bus.join();
        }
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// The pipeline's parts the recorder keeps.
struct Built {
    pipeline: gst::Pipeline,
    encoder: gst::Element,
    video_source: gst_app::AppSrc,
    balance: Option<Balance>,
    deep: Option<gst::Element>,
    audio: Vec<AudioInput>,
    volumes: Vec<gst::Element>,
}

fn make(factory: &str) -> Result<gst::Element, RecordError> {
    gst::ElementFactory::make(factory)
        .build()
        .map_err(|_| RecordError::Other(format!("missing GStreamer element {factory}")))
}

fn other(e: impl std::fmt::Display) -> RecordError {
    RecordError::Other(e.to_string())
}

/// What the raw pictures may hold before the encoder: the `appsrc`'s `max-bytes` and `max-time` (ns).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Limits {
    bytes: u64,
    time: u64,
}

impl Limits {
    /// For pictures of `picture` bytes at `fps`. `appsrc` looks whether it is full before it takes one more, so
    /// that one is left out of the limits; zero would be no limit.
    fn new(output: &Output, picture: u64, fps: u32) -> Self {
        let time = match output {
            Output::File(_) => SOURCE_QUEUE,
            Output::Stream { .. } => LIVE_VIDEO_QUEUE.saturating_sub(Duration::from_secs(1) / fps.max(1)),
        };
        Self {
            bytes: VIDEO_QUEUE_BYTES.saturating_sub(picture).max(1),
            time: (time.as_nanos() as u64).max(1),
        }
    }
}

/// The pictures' [`source`], with their own [`Limits`].
fn video_source(caps: &gst::Caps, plan: &Plan) -> Result<gst_app::AppSrc, RecordError> {
    let info = gst_video::VideoInfo::from_caps(caps).map_err(other)?;
    let limits = Limits::new(&plan.output, info.size() as u64, plan.fps);
    let source = source(caps);
    source.set_property("max-bytes", limits.bytes);
    source.set_property("max-time", limits.time);
    Ok(source)
}

/// A live `appsrc` in time format that drops its oldest buffers past [`SOURCE_QUEUE`].
fn source(caps: &gst::Caps) -> gst_app::AppSrc {
    let source = gst_app::AppSrc::builder()
        .caps(caps)
        .format(gst::Format::Time)
        .is_live(true)
        .build();
    source.set_property("max-bytes", 0u64);
    source.set_property("max-buffers", 0u64);
    source.set_property("max-time", SOURCE_QUEUE.as_nanos() as u64);
    capture::set_option(&source, "leaky-type", "downstream");
    // Buffers come stamped with their capture time; the encoders' and the mix's latencies add to
    // these, and a maximum above every minimum keeps the live aggregators' latency valid.
    source.set_property("min-latency", 0i64);
    source.set_property("max-latency", MAX_LATENCY.as_nanos() as i64);
    source
}

/// Makes the inputs not live, and a push into a full one wait ([`Recorder::start_simulated`]).
/// The sound's queues hold more than an encoder keeps of the video, so one thread can push both.
#[cfg(feature = "test-support")]
fn wait_when_full(built: &Built) {
    let wait = |source: &gst_app::AppSrc, holds: Duration| {
        source.set_property("is-live", false);
        capture::set_option(source, "leaky-type", "none");
        source.set_property("max-bytes", 0u64);
        source.set_property("max-time", holds.as_nanos() as u64);
        source.set_property("block", true);
    };
    wait(&built.video_source, SOURCE_QUEUE);
    for input in &built.audio {
        if let Feed::Single(source) = &input.feed {
            wait(source, MAX_LATENCY);
        }
    }
}

/// Whether frames in `format` carry a color range: YUV formats do; RGB is always full.
fn is_yuv(format: capture::PixelFormat) -> bool {
    use capture::PixelFormat as F;
    match format {
        F::Nv12 | F::Yuy2 | F::Uyvy | F::I420 => true,
        F::Bgrx | F::Rgba => false,
    }
}

/// Whether the frames need [`Balance`]: full-range YUV (research R6). `videoconvert` does not
/// convert the range between YUV formats of one matrix; it does for RGB.
fn is_full(format: capture::PixelFormat, range: capture::Range) -> bool {
    is_yuv(format) && range == capture::Range::Full
}

/// The raw format the encoder takes: NV12, except `openh264enc`, which takes only I420.
fn encoder_format(encoder: &Encoder) -> &'static str {
    if encoder.element == "openh264enc" {
        "I420"
    } else {
        "NV12"
    }
}

fn parser(codec: Codec) -> &'static str {
    match codec {
        Codec::H264 => "h264parse",
        Codec::Hevc => "h265parse",
        Codec::Av1 => "av1parse",
    }
}

/// `taginject`'s `tags` text for a title: quotes and backslashes escaped.
fn title_tags(title: &str) -> String {
    let escaped = title.replace('\\', "\\\\").replace('"', "\\\"");
    format!("title=\"{escaped}\"")
}

/// Drops `avenc_aac`'s first packet, its priming, and moves every later packet back by its length
/// (research R4, task T032a). The encoder stamps the priming packet with the first input's time,
/// so without this every sound plays 1024 samples (21.3 ms) late: `mp4mux` writes no edit list
/// to skip it in the fragmented file, and starts the plain file's audio at `media_time = 0`. The
/// decoder starts without the dropped packet's overlap, a fade-in of the first 21 ms.
fn skip_aac_priming(encoder: &gst::Element) {
    let priming = gst::ClockTime::from_nseconds(AAC_PRIMING * 1_000_000_000 / u64::from(AUDIO_RATE));
    let first = AtomicBool::new(true);
    let pad = encoder.static_pad("src").expect("an encoder has a src pad");
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
        if first.swap(false, Ordering::Relaxed) {
            return gst::PadProbeReturn::Drop;
        }
        if let Some(gst::PadProbeData::Buffer(buffer)) = &mut info.data {
            let buffer = buffer.make_mut();
            if let Some(pts) = buffer.pts() {
                buffer.set_pts(pts.saturating_sub(priming));
            }
            if let Some(dts) = buffer.dts() {
                buffer.set_dts(dts.saturating_sub(priming));
            }
        }
        gst::PadProbeReturn::Ok
    });
}

/// `avenc_aac ! [taginject title=…] ! aacparse` linked into the muxer on a new audio pad;
/// returns the encoder. No title: no `taginject` (the live's one track).
fn aac_into_mux(
    pipeline: &gst::Pipeline,
    mux: &Mux,
    kbps: u32,
    title: Option<&str>,
) -> Result<gst::Element, RecordError> {
    let encoder = make("avenc_aac")?;
    encoder.set_property("bitrate", i32::try_from(kbps.saturating_mul(1000)).unwrap_or(i32::MAX));
    let mut chain = vec![encoder.clone()];
    if let Some(title) = title {
        let tags = make("taginject")?;
        tags.set_property("tags", title_tags(title));
        chain.push(tags);
    }
    if mux.stream {
        // `isofmp4mux` takes only parsed AAC.
        chain.push(make("aacparse")?);
    }
    pipeline.add_many(&chain).map_err(other)?;
    gst::Element::link_many(&chain).map_err(other)?;
    skip_aac_priming(&encoder);
    let pad = mux.pad(true)?;
    chain
        .last()
        .and_then(|last| last.static_pad("src"))
        .expect("the last audio element has a src pad")
        .link(&pad)
        .map_err(other)?;
    Ok(encoder)
}

fn audio_caps() -> gst::Caps {
    gst::Caps::builder("audio/x-raw")
        .field("format", "F32LE")
        .field("rate", AUDIO_RATE as i32)
        .field("channels", AUDIO_CHANNELS as i32)
        .field("layout", "interleaved")
        .build()
}

/// The caps features of frames on the graphics card (Windows).
const D3D12_MEMORY: &str = "memory:D3D12Memory";
const D3D11_MEMORY: &str = "memory:D3D11Memory";

/// How long [`Recorder::still`] waits for a frame.
pub const STILL_WAIT: Duration = Duration::from_secs(1);

/// A frame of `caps` (system, D3D12 or D3D11 memory, any raw format the encoder takes) as an sRGB
/// still, converted by `videoconvert` with the caps' colorimetry; None when the conversion gives
/// nothing within 2 s.
fn convert_still(buffer: &gst::Buffer, caps: &gst::Caps) -> Option<capture::Still> {
    use gst_video::prelude::*;
    let is_in = |memory| caps.features(0).is_some_and(|features| features.contains(memory));
    let pipeline = gst::Pipeline::with_name("recording-still");
    let source = gst_app::AppSrc::builder().caps(caps).format(gst::Format::Time).build();
    let rgb = gst::Caps::builder("video/x-raw").field("format", "RGB").build();
    let sink = gst_app::AppSink::builder().caps(&rgb).sync(false).build();
    let mut chain: Vec<gst::Element> = vec![source.clone().upcast()];
    if is_in(D3D12_MEMORY) {
        chain.push(make("d3d12download").ok()?);
    } else if is_in(D3D11_MEMORY) {
        // `d3d12download` links with D3D11 memory but does not download it.
        chain.push(make("d3d11download").ok()?);
    }
    chain.push(make("videoconvert").ok()?);
    chain.push(sink.clone().upcast());
    pipeline.add_many(&chain).ok()?;
    gst::Element::link_many(&chain).ok()?;
    let mut buffer = buffer.copy();
    {
        let buffer = buffer.make_mut();
        buffer.set_pts(gst::ClockTime::ZERO);
        buffer.set_dts(gst::ClockTime::NONE);
    }
    let sample = pipeline.set_state(gst::State::Playing).ok().and_then(|_| {
        source.push_buffer(buffer).ok()?;
        let _ = source.end_of_stream();
        sink.try_pull_sample(gst::ClockTime::from_seconds(2))
    });
    let _ = pipeline.set_state(gst::State::Null);
    let sample = sample?;
    let info = gst_video::VideoInfo::from_caps(sample.caps()?).ok()?;
    let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(sample.buffer()?, &info).ok()?;
    let (width, height) = (info.width(), info.height());
    let row = width as usize * 3;
    let stride = usize::try_from(frame.plane_stride()[0]).ok()?;
    let data = frame.plane_data(0).ok()?;
    let mut rgb = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        rgb.extend_from_slice(data.get(y * stride..y * stride + row)?);
    }
    Some(capture::Still { width, height, rgb })
}

/// The input caps' frame size and rate, progressive (`d3d12h264enc` takes only caps that say so).
/// One black frame in `caps` (system or D3D12 memory), from `videotestsrc`, uploaded for D3D12.
fn blank_frame(caps: &gst::Caps) -> Result<gst::Buffer, RecordError> {
    let d3d12 = caps.features(0).is_some_and(|features| features.contains(D3D12_MEMORY));
    let mut raw = caps.clone();
    raw.make_mut().set_features(0, None);
    let pipeline = gst::Pipeline::with_name("blank-frame");
    let test = make("videotestsrc")?;
    capture::set_option(&test, "pattern", "black");
    test.set_property("num-buffers", 1i32);
    let filter = make("capsfilter")?;
    filter.set_property("caps", &raw);
    let sink = gst_app::AppSink::builder().caps(caps).sync(false).build();
    let mut chain = vec![test, filter];
    if d3d12 {
        chain.push(make("d3d12upload")?);
    }
    chain.push(sink.clone().upcast());
    pipeline.add_many(&chain).map_err(other)?;
    gst::Element::link_many(&chain).map_err(other)?;
    let sample = pipeline
        .set_state(gst::State::Playing)
        .ok()
        .and_then(|_| sink.try_pull_sample(gst::ClockTime::from_seconds(2)));
    let _ = pipeline.set_state(gst::State::Null);
    sample
        .and_then(|sample| sample.buffer_owned())
        .ok_or_else(|| RecordError::Other("no black frame".into()))
}

/// The video input's size: [`Plan::input_size`], else the output's.
fn input_size(plan: &Plan) -> (u32, u32) {
    plan.input_size.unwrap_or((plan.width, plan.height))
}

/// The matrix of the input's values: [`Plan::input_matrix`], else its height's.
fn input_matrix(plan: &Plan) -> capture::Matrix {
    capture::frame::matrix_for(plan.input_matrix, input_size(plan).1)
}

/// Whether the input is scaled to the output's size (live research R10).
fn scales(plan: &Plan) -> bool {
    input_size(plan) != (plan.width, plan.height)
}

/// The input caps: its size, the plan's rate, progressive.
fn sized<T>(caps: gst::caps::Builder<T>, plan: &Plan) -> gst::caps::Builder<T> {
    let (width, height) = input_size(plan);
    caps.field("width", width as i32)
        .field("height", height as i32)
        .field("framerate", gst::Fraction::new(plan.fps.max(1) as i32, 1))
        .field("interlace-mode", "progressive")
}

/// The output's size with square pixels: a scaler keeps the picture's shape and fills the rest
/// with black borders.
fn output_sized<T>(caps: gst::caps::Builder<T>, plan: &Plan) -> gst::caps::Builder<T> {
    caps.field("width", plan.width as i32)
        .field("height", plan.height as i32)
        .field("pixel-aspect-ratio", gst::Fraction::new(1, 1))
}

/// `videoconvert [! videoscale] ! capsfilter` into the encoder's raw format in limited range, at
/// the output's size.
fn into_encoder_format(plan: &Plan) -> Result<Vec<gst::Element>, RecordError> {
    let convert = make("videoconvert")?;
    // 0: one thread per core (compatibility FR-015).
    convert.set_property("n-threads", 0u32);
    let mut chain = vec![convert];
    let mut limited = gst::Caps::builder("video/x-raw")
        .field("format", encoder_format(&plan.encoder))
        .field(
            "colorimetry",
            capture::frame::colorimetry(plan.height, capture::Range::Limited).to_string(),
        );
    if scales(plan) {
        let scale = make("videoscale")?;
        scale.set_property("add-borders", true);
        // 0: one thread per core.
        scale.set_property("n-threads", 0u32);
        chain.push(scale);
        limited = output_sized(limited, plan);
    }
    let filter = make("capsfilter")?;
    filter.set_property("caps", limited.build());
    chain.push(filter);
    Ok(chain)
}

/// The caps between a YUV input's two conversions: 16 bits in the output's matrix when it is not the
/// input's (compatibility SC-006), as `videoconvert` cuts the rest off in 8 bits (`mulhsw` in
/// `video_orc_matrix8`): up to 4 of 255 darker. With the same matrix, any: nothing is converted there.
fn deep_caps(input: capture::Matrix, output_height: u32) -> gst::Caps {
    if input == capture::frame::matrix_for(None, output_height) {
        return gst::Caps::new_any();
    }
    gst::Caps::builder("video/x-raw")
        .field("format", "AYUV64")
        .field(
            "colorimetry",
            capture::frame::colorimetry(output_height, capture::Range::Limited).to_string(),
        )
        .build()
}

/// A system-memory input: its elements up to the encoder.
struct SystemInput {
    source: gst_app::AppSrc,
    balance: Balance,
    /// The filter with [`deep_caps`]; None for RGB, which has no matrix.
    deep: Option<gst::Element>,
    chain: Vec<gst::Element>,
}

/// A system-memory input: its `appsrc`, the balance on it mapping it to limited range (research R6) and
/// the elements up to the encoder. A YUV input is declared limited: the balance makes it so.
fn system_input(plan: &Plan) -> Result<SystemInput, RecordError> {
    let declared = if is_yuv(plan.input_format) {
        capture::Range::Limited
    } else {
        plan.input_range
    };
    let matrix = input_matrix(plan);
    let caps = sized(
        gst::Caps::builder("video/x-raw").field("format", plan.input_format.name()),
        plan,
    )
    .field(
        "colorimetry",
        capture::frame::colorimetry_in(matrix, declared).to_string(),
    )
    .build();
    let source = video_source(&caps, plan)?;
    let pad = source.static_pad("src").expect("an appsrc has a src pad");
    let info = gst_video::VideoInfo::from_caps(&caps).map_err(other)?;
    let balance = Balance::on(&pad, info).map_err(other)?;
    balance.set_full(is_full(plan.input_format, plan.input_range));
    let mut chain = into_encoder_format(plan)?;
    let mut deep = None;
    if is_yuv(plan.input_format) {
        let convert = make("videoconvert")?;
        // 0: one thread per core (compatibility FR-015).
        convert.set_property("n-threads", 0u32);
        let filter = make("capsfilter")?;
        filter.set_property("caps", deep_caps(matrix, plan.height));
        chain.splice(0..0, [convert, filter.clone()]);
        deep = Some(filter);
    }
    Ok(SystemInput {
        source,
        balance,
        deep,
        chain,
    })
}

/// Whether `encoder` takes frames in `memory` (probe P2: NVENC and `d3d12*` take D3D12's, AMF only
/// D3D11's).
fn takes(encoder: &gst::Element, memory: &str) -> bool {
    encoder.static_pad("sink").is_some_and(|pad| {
        pad.pad_template_caps()
            .iter_with_features()
            .any(|(_, features)| features.contains(memory))
    })
}

/// A D3D12 input (research R7): NV12 in limited range, as a screen session gives; scaled with
/// borders by `d3d12convert` when its size is not the output's (live research R10). An encoder that
/// takes D3D11 memory and not D3D12 (AMD's) gets a copy made on the graphics card (compatibility
/// FR-006); one that takes neither gets it downloaded and converted. Its `appsrc` and the elements
/// up to the encoder (none when it takes the frames as they are).
fn d3d12_input(plan: &Plan, encoder: &gst::Element) -> Result<(gst_app::AppSrc, Vec<gst::Element>), RecordError> {
    let colorimetry = |height| capture::frame::colorimetry(height, capture::Range::Limited).to_string();
    let caps = sized(
        gst::Caps::builder("video/x-raw")
            .features([D3D12_MEMORY])
            .field("format", "NV12"),
        plan,
    )
    .field("colorimetry", colorimetry(input_size(plan).1))
    .build();
    let mut chain = Vec::new();
    if scales(plan) {
        let convert = make("d3d12convert")?;
        convert.set_property("add-borders", true);
        let scaled = output_sized(
            gst::Caps::builder("video/x-raw")
                .features([D3D12_MEMORY])
                .field("format", "NV12"),
            plan,
        )
        .field("colorimetry", colorimetry(plan.height))
        .build();
        let filter = make("capsfilter")?;
        filter.set_property("caps", &scaled);
        chain.extend([convert, filter]);
    }
    if takes(encoder, D3D12_MEMORY) {
        return Ok((video_source(&caps, plan)?, chain));
    }
    chain.push(make("d3d12download")?);
    if takes(encoder, D3D11_MEMORY) {
        let filter = make("capsfilter")?;
        filter.set_property(
            "caps",
            gst::Caps::builder("video/x-raw")
                .features([D3D11_MEMORY])
                .field("format", "NV12")
                .build(),
        );
        chain.push(filter);
    } else {
        // Already at the output's size: only the format changes.
        let unscaled = Plan {
            input_size: None,
            ..plan.clone()
        };
        chain.extend(into_encoder_format(&unscaled)?);
    }
    Ok((video_source(&caps, plan)?, chain))
}

/// The muxer: `mp4mux` for a file, `isofmp4mux` for a stream.
struct Mux {
    element: gst::Element,
    stream: bool,
}

impl Mux {
    /// A new sink pad for a video or an audio stream.
    fn pad(&self, audio: bool) -> Result<gst::Pad, RecordError> {
        let template = match (self.stream, audio) {
            (true, _) => "sink_%u",
            (false, false) => "video_%u",
            (false, true) => "audio_%u",
        };
        self.element
            .request_pad_simple(template)
            .ok_or_else(|| RecordError::Other(format!("the muxer gave no {template} pad")))
    }
}

/// The muxer and what follows it: `mp4mux ! filesink`, or `isofmp4mux ! appsink` whose bytes go
/// to `on_bytes` (counted in `sent`, `Started` at the first).
fn output(pipeline: &gst::Pipeline, plan: &Plan, on_event: &OnEvent, sent: Arc<AtomicU64>) -> Result<Mux, RecordError> {
    match &plan.output {
        Output::File(path) => {
            let mux = make("mp4mux")?;
            mux.set_property("fragment-duration", FRAGMENT_MS);
            let sink = make("filesink")?;
            sink.set_property("location", path.to_string_lossy().as_ref());
            pipeline.add_many([&mux, &sink]).map_err(other)?;
            mux.link(&sink).map_err(other)?;
            Ok(Mux {
                element: mux,
                stream: false,
            })
        }
        Output::Stream { on_bytes } => {
            let mux = make("isofmp4mux")?;
            mux.set_property("fragment-duration", STREAM_FRAGMENT.as_nanos() as u64);
            mux.set_property("chunk-duration", STREAM_CHUNK.as_nanos() as u64);
            let (on_bytes, on_event) = (on_bytes.clone(), on_event.clone());
            let sink = gst_app::AppSink::builder()
                .sync(false)
                .callbacks(
                    gst_app::AppSinkCallbacks::builder()
                        .new_sample(move |sink| {
                            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                            let Some(buffer) = sample.buffer() else {
                                return Ok(gst::FlowSuccess::Ok);
                            };
                            let map = buffer.map_readable().map_err(|_| gst::FlowError::Error)?;
                            on_bytes(&map);
                            if sent.fetch_add(map.len() as u64, Ordering::Relaxed) == 0 && !map.is_empty() {
                                on_event(RecordEvent::Started);
                            }
                            Ok(gst::FlowSuccess::Ok)
                        })
                        .build(),
                )
                .build();
            pipeline.add_many([&mux, sink.upcast_ref()]).map_err(other)?;
            mux.link(&sink).map_err(other)?;
            Ok(Mux {
                element: mux,
                stream: true,
            })
        }
    }
}

fn build(plan: &Plan, on_event: OnEvent, sent: Arc<AtomicU64>) -> Result<Built, RecordError> {
    let pipeline = gst::Pipeline::with_name(match plan.output {
        Output::File(_) => "recording",
        Output::Stream { .. } => "live",
    });
    let mux = output(&pipeline, plan, &on_event, sent)?;

    // Video, first in the file.
    let encoder = gst::ElementFactory::make(&plan.encoder.element)
        .build()
        .map_err(|e| encoder_failed(&plan.encoder.element, Failure::Repeats, &e.to_string()))?;
    if plan.live {
        encoders::configure_live(&encoder, plan.bitrate_kbps, plan.fps);
    } else {
        encoders::configure(&encoder, plan.bitrate_kbps, plan.fps);
    }
    let parse = make(parser(plan.encoder.codec))?;
    let (video_source, balance, deep, mut chain) = match plan.input_memory {
        InputMemory::System => {
            let input = system_input(plan)?;
            (input.source, Some(input.balance), input.deep, input.chain)
        }
        InputMemory::D3d12 => {
            let (source, chain) = d3d12_input(plan, &encoder)?;
            (source, None, None, chain)
        }
    };
    chain.push(encoder.clone());
    chain.extend(encoders::high_profile(&encoder).map_err(other)?);
    chain.push(parse.clone());
    pipeline.add(&video_source).map_err(other)?;
    pipeline.add_many(&chain).map_err(other)?;
    video_source.link(&chain[0]).map_err(other)?;
    gst::Element::link_many(&chain).map_err(other)?;
    let video_pad = mux.pad(false)?;
    let parsed = parse.static_pad("src").expect("a parser has a src pad");
    if plan.encoder.codec == Codec::Av1 {
        no_guessed_tier(&parsed);
    }
    parsed.link(&video_pad).map_err(other)?;
    if !mux.stream {
        parsed.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            on_event(RecordEvent::Started);
            gst::PadProbeReturn::Remove
        });
    }

    if plan.sources.is_empty() {
        return Ok(Built {
            pipeline,
            encoder,
            video_source,
            balance,
            deep,
            audio: Vec::new(),
            volumes: Vec::new(),
        });
    }

    // The mix, second in the file (FR-021).
    let mixer = make("audiomixer")?;
    mixer.set_property("latency", MIX_LATENCY.as_nanos() as u64);
    let mixed = make("capsfilter")?;
    mixed.set_property("caps", audio_caps());
    let mix_convert = make("audioconvert")?;
    pipeline.add_many([&mixer, &mixed, &mix_convert]).map_err(other)?;
    gst::Element::link_many([&mixer, &mixed, &mix_convert]).map_err(other)?;
    let title = (plan.tracks == Tracks::Separate).then_some(MIX_TITLE);
    let mix_encoder = aac_into_mux(&pipeline, &mux, plan.audio_kbps, title)?;
    mix_convert.link(&mix_encoder).map_err(other)?;

    // Each source: its volume, then its own track and its share of the mix, or (mix only) the
    // mix alone.
    let mut audio = Vec::new();
    let mut volumes = Vec::new();
    for track in &plan.sources {
        let (input, feed) = if track.parts {
            let (output, parts) = parts_mixer(&pipeline)?;
            (output, Feed::Parts(Arc::new(parts)))
        } else {
            let source = source(&audio_caps());
            pipeline.add(&source).map_err(other)?;
            (source.clone().upcast(), Feed::Single(source))
        };
        let volume = make("volume")?;
        volume.set_property("volume", f64::from(track.volume.clamp(0.0, 1.0)));
        pipeline.add(&volume).map_err(other)?;
        input.link(&volume).map_err(other)?;
        audio.push(AudioInput { feed });
        volumes.push(volume.clone());
        if plan.tracks == Tracks::MixOnly {
            volume.link(&mixer).map_err(other)?;
            continue;
        }
        let tee = make("tee")?;
        let own_queue = make("queue")?;
        let convert = make("audioconvert")?;
        let mix_queue = make("queue")?;
        pipeline
            .add_many([&tee, &own_queue, &convert, &mix_queue])
            .map_err(other)?;
        volume.link(&tee).map_err(other)?;
        gst::Element::link_many([&tee, &own_queue, &convert]).map_err(other)?;
        let encoder = aac_into_mux(&pipeline, &mux, plan.audio_kbps, Some(&track.title))?;
        convert.link(&encoder).map_err(other)?;
        tee.link(&mix_queue).map_err(other)?;
        mix_queue.link(&mixer).map_err(other)?;
    }

    Ok(Built {
        pipeline,
        encoder,
        video_source,
        balance,
        deep,
        audio,
        volumes,
    })
}

/// A parts source's own mixer (research R10): a live silence, then the parts as they come. Returns its
/// output (the source's caps) and the parts.
fn parts_mixer(pipeline: &gst::Pipeline) -> Result<(gst::Element, Parts), RecordError> {
    let silence = make("audiotestsrc")?;
    capture::set_option(&silence, "wave", "silence");
    silence.set_property("is-live", true);
    silence.set_property("samplesperbuffer", (AUDIO_RATE / 100) as i32);
    let silence_caps = make("capsfilter")?;
    silence_caps.set_property("caps", audio_caps());
    let mixer = make("audiomixer")?;
    mixer.set_property("latency", MIX_LATENCY.as_nanos() as u64);
    let output = make("capsfilter")?;
    output.set_property("caps", audio_caps());
    let chain = [&silence, &silence_caps, &mixer, &output];
    pipeline.add_many(chain).map_err(other)?;
    gst::Element::link_many(chain).map_err(other)?;
    let parts = Parts {
        pipeline: pipeline.clone(),
        mixer,
        silence,
        state: Mutex::default(),
    };
    Ok((output, parts))
}

/// Whether `error` came from `element` or one of its children.
fn from_element(error: &gst::message::Error, element: &gst::Element) -> bool {
    error
        .src()
        .is_some_and(|source| source == element.upcast_ref::<gst::Object>() || source.has_as_ancestor(element))
}

/// An encoder's failure, with its one log line.
fn encoder_failed(element: &str, failure: Failure, text: &str) -> RecordError {
    log::warn!("record: encoder {element} failed ({failure:?}): {text}");
    RecordError::EncoderFailed(failure)
}

/// A pipeline error as the recording reports it.
fn map_error(error: &gst::message::Error, encoder: Option<&gst::Element>) -> RecordError {
    if let Some(encoder) = encoder.filter(|encoder| from_element(error, encoder)) {
        let debug = error.debug().unwrap_or_default();
        let name = encoder.factory().map(|f| f.name().to_string()).unwrap_or_default();
        let failure = encoders::failure(&error.error(), &debug);
        return encoder_failed(&name, failure, &format!("{} ({debug})", error.error()));
    }
    log::warn!(
        "record: error from {}: {} ({:?})",
        error.src().map(|s| s.path_string().to_string()).unwrap_or_default(),
        error.error(),
        error.debug()
    );
    match error.error().kind::<gst::ResourceError>() {
        Some(gst::ResourceError::NoSpaceLeft) => RecordError::DiskFull,
        Some(
            gst::ResourceError::OpenWrite
            | gst::ResourceError::OpenReadWrite
            | gst::ResourceError::Write
            | gst::ResourceError::NotFound
            | gst::ResourceError::NotAuthorized,
        ) => RecordError::NotWritable,
        _ => RecordError::Other(error.error().to_string()),
    }
}

/// What the bus thread looks at beside the bus.
struct Watched {
    /// The file; none for a stream.
    file: Option<PathBuf>,
    /// What the log calls the output.
    label: String,
    encoder: gst::Element,
    queue: Queue,
    zero: Instant,
}

impl Watched {
    /// The log's line at the end, before the pipeline stops (compatibility FR-008).
    fn log_lost(&self) {
        let Frames { pushed, lost } = self.queue.frames();
        log::info!("record: {} lost {lost} of {pushed} frames at the encoder", self.label);
    }
}

/// The bus thread: `Finished` at the end of stream, `Failed` on an error, `Size` every second
/// for a file, `Overloaded` once when the encoder does not keep up, until `quit`.
fn watch(
    pipeline: &gst::Pipeline,
    bus: &gst::Bus,
    quit: &AtomicBool,
    watched: &Watched,
    on_event: &(dyn Fn(RecordEvent) + Send + Sync),
) {
    let mut looked = Instant::now();
    let mut overload = Overload::default();
    while !quit.load(Ordering::Relaxed) {
        if let Some(message) = bus.timed_pop(gst::ClockTime::from_nseconds(POLL.as_nanos() as u64)) {
            match message.view() {
                gst::MessageView::Eos(_) => {
                    watched.log_lost();
                    let _ = pipeline.set_state(gst::State::Null);
                    log::info!("record: {} finished", watched.label);
                    on_event(RecordEvent::Finished);
                    return;
                }
                gst::MessageView::Error(e) => {
                    let error = map_error(e, Some(&watched.encoder));
                    watched.log_lost();
                    let _ = pipeline.set_state(gst::State::Null);
                    on_event(RecordEvent::Failed(error));
                    return;
                }
                gst::MessageView::Warning(w) => log::warn!("record: {}", w.error()),
                _ => {}
            }
        }
        if looked.elapsed() >= SIZE_PERIOD {
            looked = Instant::now();
            if let Some(path) = &watched.file {
                on_event(RecordEvent::Size(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)));
            }
            let counted = watched.queue.frames();
            if overload.sample(watched.zero.elapsed(), counted) {
                let Frames { pushed, lost } = counted;
                log::warn!(
                    "record: {}: the encoder is overloaded, {lost} of {pushed} frames lost so far",
                    watched.label
                );
                on_event(RecordEvent::Overloaded);
            }
        }
    }
    watched.log_lost();
}

/// A running copy (FR-028); dropping it cancels the copy and deletes its part file.
pub struct CopyHandle {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for CopyHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The part file a copy of `path` writes: `.<name>.part` in the same folder.
pub fn part_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.part"))
}

/// A copy's part file not written for this long was left by a crash (source fixes research R18): a copy under
/// way, this app's or another's, writes all the time.
const STALE_PART: Duration = Duration::from_secs(60);

/// Deletes the part files that a crash left in `folder`, each only beside its recording: without it, the part may be
/// the only copy.
pub fn clean_parts(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let recording = name
            .to_str()
            .and_then(|name| name.strip_prefix('.')?.strip_suffix(".part"))
            .filter(|name| crate::name::is_file_name(name));
        let Some(recording) = recording else {
            continue;
        };
        let part = entry.path();
        // Asked of the file: on Windows the folder's entry keeps an old time while the file is written.
        let is_stale = std::fs::symlink_metadata(&part).is_ok_and(|meta| {
            let age = meta.modified().ok().and_then(|at| now.duration_since(at).ok());
            meta.is_file() && age.is_some_and(|age| age > STALE_PART)
        });
        if !is_stale || !folder.join(recording).is_file() {
            continue;
        }
        match std::fs::remove_file(&part) {
            Ok(()) => log::info!("record: {} left by a crash, removed", part.display()),
            Err(e) => log::warn!("record: {} left by a crash, not removed: {e}", part.display()),
        }
    }
}

/// The parser that turns a demuxed stream back into what `mp4mux` takes.
fn copy_parser(caps: &gst::CapsRef) -> Option<(&'static str, &'static str)> {
    match caps.structure(0)?.name().as_str() {
        "video/x-h264" => Some(("h264parse", "video_%u")),
        "video/x-h265" => Some(("h265parse", "video_%u")),
        "video/x-av1" => Some(("av1parse", "video_%u")),
        "audio/mpeg" => Some(("aacparse", "audio_%u")),
        _ => None,
    }
}

/// Gives every video caps event through `pad` a variable frame rate (`0/1`). `qtdemux` guesses
/// the frame rate of each fragment from its frames' durations: a capture's jittered times at
/// 59.94 fps make it switch between `0/1` and `60000/1001`, and `mp4mux` writes a new sample
/// description for each switch (thousands in an hour), which ffmpeg, and so Chrome and Edge,
/// refuse. The timestamps carry the timing; the description stays one.
fn one_frame_rate(pad: &gst::Pad) {
    pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |_, info| {
        if let Some(gst::PadProbeData::Event(event)) = &mut info.data
            && let gst::EventView::Caps(caps) = event.view()
        {
            let mut caps = caps.caps_owned();
            caps.make_mut().set("framerate", gst::Fraction::new(0, 1));
            *event = gst::event::Caps::new(&caps);
        }
        gst::PadProbeReturn::Ok
    });
}

/// Drops the `tier` `av1parse` guesses (`main`) in the caps it gives before it reads the stream,
/// which have no `level`. NVENC writes `high` from 3840 × 2160 up, and `mp4mux` refuses a tier that
/// changes, so nothing was recorded; one that appears is taken. GStreamer's development branch takes
/// both (`gstqtmux.c`, `check_field`), 1.28.8 does not.
fn no_guessed_tier(pad: &gst::Pad) {
    pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |_, info| {
        if let Some(gst::PadProbeData::Event(event)) = &mut info.data
            && let gst::EventView::Caps(caps) = event.view()
            && caps
                .caps()
                .structure(0)
                .is_some_and(|s| s.has_field("tier") && !s.has_field("level"))
        {
            let mut caps = caps.caps_owned();
            if let Some(structure) = caps.make_mut().structure_mut(0) {
                structure.remove_field("tier");
            }
            *event = gst::event::Caps::new(&caps);
        }
        gst::PadProbeReturn::Ok
    });
}

/// FR-028, research R3: copies a stopped recording into a plain MP4 without re-encoding (track
/// order and titles kept) through [`part_path`], then replaces the recording with it. Refused
/// before it starts (`DiskFull`) when `free_bytes`, the free space in the folder, is below the
/// file's size. Calls `on_done` when the copy ends, unless the handle was dropped first; on an
/// error the part file is deleted and the recording stays as it was.
pub fn copy_to_plain(
    path: &Path,
    free_bytes: Option<u64>,
    on_done: impl FnOnce(Result<(), RecordError>) + Send + 'static,
) -> Result<CopyHandle, RecordError> {
    gst::init().map_err(other)?;
    let size = std::fs::metadata(path).map_err(other)?.len();
    if free_bytes.is_some_and(|free| free < size) {
        return Err(RecordError::DiskFull);
    }
    let part = part_path(path);
    let pipeline = gst::Pipeline::with_name("recording-copy");
    let file = make("filesrc")?;
    file.set_property("location", path.to_string_lossy().as_ref());
    let demux = make("qtdemux")?;
    let mux = make("mp4mux")?;
    let sink = make("filesink")?;
    sink.set_property("location", part.to_string_lossy().as_ref());
    pipeline.add_many([&file, &demux, &mux, &sink]).map_err(other)?;
    file.link(&demux).map_err(other)?;
    mux.link(&sink).map_err(other)?;
    {
        let (pipeline, mux) = (pipeline.downgrade(), mux.clone());
        demux.connect_pad_added(move |_, pad| {
            let Some(pipeline) = pipeline.upgrade() else { return };
            let caps = pad.current_caps().or_else(|| Some(pad.query_caps(None)));
            let Some((parser, template)) = caps.as_deref().and_then(copy_parser) else {
                log::warn!("record copy: stream {} left out", pad.name());
                return;
            };
            let linked = (|| -> Result<(), String> {
                // The demuxer gives a fragment of one track at a time: each stream waits in its
                // own queue while the mux takes them in time order.
                let queue = gst::ElementFactory::make("queue")
                    .property("max-size-buffers", 0u32)
                    .property("max-size-bytes", 0u32)
                    .property("max-size-time", COPY_QUEUE.as_nanos() as u64)
                    .build()
                    .map_err(|e| e.to_string())?;
                if template == "video_%u" {
                    one_frame_rate(&queue.static_pad("src").ok_or("no src pad")?);
                }
                let parse = gst::ElementFactory::make(parser).build().map_err(|e| e.to_string())?;
                pipeline.add_many([&queue, &parse]).map_err(|e| e.to_string())?;
                queue.link(&parse).map_err(|e| e.to_string())?;
                pad.link(&queue.static_pad("sink").ok_or("no sink pad")?)
                    .map_err(|e| e.to_string())?;
                let target = mux.request_pad_simple(template).ok_or("mp4mux gave no pad")?;
                let parsed = parse.static_pad("src").ok_or("no src pad")?;
                if parser == "av1parse" {
                    no_guessed_tier(&parsed);
                }
                parsed.link(&target).map_err(|e| e.to_string())?;
                parse.sync_state_with_parent().map_err(|e| e.to_string())?;
                queue.sync_state_with_parent().map_err(|e| e.to_string())?;
                Ok(())
            })();
            if let Err(e) = linked {
                log::warn!("record copy: stream {}: {e}", pad.name());
            }
        });
    }

    let bus = pipeline.bus().ok_or_else(|| RecordError::Other("no bus".into()))?;
    if pipeline.set_state(gst::State::Playing).is_err() {
        let _ = pipeline.set_state(gst::State::Null);
        let _ = std::fs::remove_file(&part);
        return Err(RecordError::Other("the copy did not start".into()));
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let thread = {
        let cancel = cancel.clone();
        let path = path.to_path_buf();
        let on_done = Mutex::new(Some(on_done));
        std::thread::Builder::new()
            .name("record-copy".into())
            .spawn(move || {
                let started = Instant::now();
                let result = loop {
                    if cancel.load(Ordering::Relaxed) {
                        break None;
                    }
                    let Some(message) = bus.timed_pop(gst::ClockTime::from_nseconds(POLL.as_nanos() as u64)) else {
                        continue;
                    };
                    match message.view() {
                        gst::MessageView::Eos(_) => break Some(Ok(())),
                        gst::MessageView::Error(e) => break Some(Err(map_error(e, None))),
                        _ => {}
                    }
                };
                let _ = pipeline.set_state(gst::State::Null);
                let result = result.map(|r| r.and_then(|()| std::fs::rename(&part, &path).map_err(other)));
                match &result {
                    Some(Ok(())) => log::info!(
                        "record: {} copied into a plain MP4 in {} ms",
                        path.display(),
                        started.elapsed().as_millis()
                    ),
                    Some(Err(e)) => log::warn!("record: {} not copied: {e}", path.display()),
                    None => log::info!("record: copy of {} cancelled", path.display()),
                }
                if !matches!(result, Some(Ok(()))) {
                    let _ = std::fs::remove_file(&part);
                }
                if let (Some(result), Some(on_done)) =
                    (result, on_done.lock().unwrap_or_else(|e| e.into_inner()).take())
                {
                    on_done(result);
                }
            })
            .map_err(other)?
    };
    Ok(CopyHandle {
        cancel,
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One thread per core, not GStreamer's one (compatibility FR-015).
    #[test]
    fn the_processor_s_conversions_use_every_core() {
        gst::init().unwrap();
        let plan = Plan {
            input_size: Some((640, 480)),
            ..small_plan("threads.mp4".into(), 30, Vec::new())
        };
        let chain = into_encoder_format(&plan).unwrap();
        let threads = chain.iter().filter(|e| e.has_property("n-threads"));
        assert_eq!(
            threads.map(|e| e.property::<u32>("n-threads")).collect::<Vec<_>>(),
            [0, 0]
        );
    }

    /// 16 bits only for another matrix than the output's (compatibility SC-006).
    #[test]
    fn only_another_matrix_goes_through_16_bits() {
        use capture::Matrix::{Bt601, Bt709};
        gst::init().unwrap();
        assert!(deep_caps(Bt709, 1080).is_any());
        assert!(deep_caps(Bt601, 480).is_any());
        for (input, height, output) in [(Bt601, 1080, Bt709), (Bt709, 480, Bt601)] {
            let caps = deep_caps(input, height);
            let of = |field| caps.structure(0).unwrap().get::<String>(field).unwrap();
            assert_eq!(of("format"), "AYUV64");
            assert_eq!(
                of("colorimetry"),
                capture::frame::colorimetry_in(output, capture::Range::Limited).to_string()
            );
        }
    }

    /// Two changes in a row: the second comes when the first conversion has chosen the format for the first
    /// one, before the filter sees it. The refused format is chosen again: no error, no frame lost.
    #[test]
    fn a_matrix_change_during_a_negotiation_ends_nothing() {
        use capture::Matrix::{Bt601, Bt709};
        gst::init().unwrap();
        let mut plan = small_plan("race.mp4".into(), 30, Vec::new());
        plan.input_size = Some((1280, 720));
        (plan.width, plan.height) = (1280, 720);
        plan.input_format = capture::PixelFormat::Nv12;
        plan.input_range = capture::Range::Limited;
        plan.input_matrix = Some(Bt601);
        let input = system_input(&plan).unwrap();
        let deep = input.deep.unwrap();
        let sink = make("fakesink").unwrap();
        sink.set_property("async", false);
        let pipeline = gst::Pipeline::new();
        let elements: Vec<_> = std::iter::once(input.source.clone().upcast())
            .chain(input.chain.iter().cloned())
            .chain([sink.clone()])
            .collect();
        pipeline.add_many(&elements).unwrap();
        gst::Element::link_many(&elements).unwrap();
        let arrived = Arc::new(AtomicU64::new(0));
        let counted = arrived.clone();
        sink.static_pad("sink")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                counted.fetch_add(1, Ordering::Relaxed);
                gst::PadProbeReturn::Ok
            });
        let filter = deep.clone();
        let step = AtomicU64::new(0);
        let kinds = gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM;
        let pad = input.chain[0].static_pad("src").unwrap();
        pad.add_probe(kinds, move |_, info| {
            let caps = info.event().is_some_and(|event| event.type_() == gst::EventType::Caps);
            let matrix = match step.load(Ordering::Relaxed) {
                0 if info.buffer().is_some() => Some(Bt709),
                1 if caps => Some(Bt601),
                _ => None,
            };
            if let Some(matrix) = matrix {
                step.fetch_add(1, Ordering::Relaxed);
                filter.set_property("caps", deep_caps(matrix, 720));
            }
            gst::PadProbeReturn::Ok
        });
        pipeline.set_state(gst::State::Playing).unwrap();
        for n in 0..5 {
            let mut picture = gst::Buffer::from_slice(vec![128u8; 1280 * 720 * 3 / 2]);
            picture
                .get_mut()
                .unwrap()
                .set_pts(gst::ClockTime::from_mseconds(n * 33));
            let _ = input.source.push_buffer(picture);
        }
        let _ = input.source.end_of_stream();
        let end = pipeline
            .bus()
            .unwrap()
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(30),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .expect("an end");
        let format = deep.static_pad("sink").unwrap().current_caps();
        pipeline.set_state(gst::State::Null).unwrap();
        assert_eq!(end.type_(), gst::MessageType::Eos, "{end:?}");
        assert_eq!(arrived.load(Ordering::Relaxed), 5, "a frame was lost");
        // And the 16 bits are taken from then on.
        let format = format.unwrap().structure(0).unwrap().get::<String>("format").unwrap();
        assert_eq!(format, "AYUV64");
    }

    #[test]
    fn only_a_file_waits_for_a_late_frame() {
        assert_eq!(Output::File("a.mp4".into()).tolerance(), Duration::from_millis(100));
        let stream = Output::Stream {
            on_bytes: Arc::new(|_: &[u8]| {}),
        };
        assert_eq!(stream.tolerance(), Duration::ZERO);
    }

    #[test]
    fn titles_are_escaped_for_taginject() {
        assert_eq!(title_tags("Mix"), "title=\"Mix\"");
        assert_eq!(title_tags("A \"b\" \\c"), "title=\"A \\\"b\\\" \\\\c\"");
    }

    fn stream() -> Output {
        Output::Stream {
            on_bytes: Arc::new(|_| {}),
        }
    }

    #[test]
    fn the_pictures_waiting_have_limits_in_time_and_memory() {
        const NV12_4K: u64 = 3840 * 2160 * 3 / 2;
        let file = Output::File("a.mp4".into());
        let live = stream();
        let limits = |output, picture, fps| Limits::new(output, picture, fps);
        assert_eq!(limits(&file, NV12_4K, 60).time, 1_000_000_000);
        assert_eq!(limits(&file, NV12_4K, 60).bytes, 200_000_000 - NV12_4K);
        assert_eq!(limits(&live, NV12_4K, 60).time, 250_000_000 - 16_666_666);
        assert_eq!(limits(&live, NV12_4K, 60).bytes, 200_000_000 - NV12_4K);
        // Never zero, which is no limit.
        assert_eq!(limits(&live, 300_000_000, 1), Limits { bytes: 1, time: 1 });
        assert_eq!(limits(&live, 0, 0).time, 1);
    }

    /// 4K pictures into the input of a pipeline whose next element takes 100 ms for each.
    #[test]
    fn a_slow_encoder_holds_no_more_than_the_limits() {
        gst::init().unwrap();
        for (output, most) in [(Output::File("a.mp4".into()), 1_000), (stream(), 250)] {
            let plan = Plan {
                output,
                width: 3840,
                height: 2160,
                ..small_plan("a.mp4".into(), 60, Vec::new())
            };
            let caps = sized(gst::Caps::builder("video/x-raw").field("format", "NV12"), &plan).build();
            let source = video_source(&caps, &plan).unwrap();
            let pipeline = gst::Pipeline::new();
            let slow = make("identity").unwrap();
            slow.set_property("sleep-time", 100_000u32);
            let sink = make("fakesink").unwrap();
            let chain = [source.upcast_ref(), &slow, &sink];
            pipeline.add_many(chain).unwrap();
            gst::Element::link_many(chain).unwrap();
            pipeline.set_state(gst::State::Playing).unwrap();
            let queue = Queue::new(source.clone());
            let feeder = Feeder::new(
                queue.clone(),
                60,
                Duration::ZERO,
                Instant::now(),
                Time::Simulated { delay: Duration::ZERO },
            );
            let start = Instant::now();
            // One memory, counted for each picture, as the repeats are.
            let picture = gst::Buffer::with_size(3840 * 2160 * 3 / 2).unwrap();
            let mut fullest = 0;
            for n in 0..120u64 {
                feeder.push(picture.clone(), start + Duration::from_nanos(n * 1_000_000_000 / 60));
                let bytes: u64 = source.property("current-level-bytes");
                let time: u64 = source.property("current-level-time");
                assert!(bytes <= VIDEO_QUEUE_BYTES, "{bytes} bytes");
                assert!(time <= most * 1_000_000, "{time} ns");
                fullest = fullest.max(bytes);
                // appsrc counts the first picture out only after it lets its lock go to send the segment: the levels
                // are wrong until then (gstappsrc.c 1.28, gst_app_src_create).
                while n == 0 && queue.waiting() > 0 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            assert!(fullest > VIDEO_QUEUE_BYTES * 3 / 4, "{fullest} bytes at most");
            assert!(queue.frames().lost > 60);
            pipeline.set_state(gst::State::Null).unwrap();
        }
    }

    #[test]
    fn the_part_file_is_hidden_beside_the_recording() {
        let path = Path::new("videos").join("CapturaX 2026-12-01 15-33-08.mp4");
        assert_eq!(
            part_path(&path),
            Path::new("videos").join(".CapturaX 2026-12-01 15-33-08.mp4.part")
        );
    }

    #[test]
    fn parts_left_by_a_crash_go_and_their_recordings_stay() {
        let dir = tempfile::tempdir().unwrap();
        let recording = |n: u32| dir.path().join(format!("CapturaX 2026-12-01 15-33-08 ({n}).mp4"));
        let long_ago = SystemTime::now() - Duration::from_secs(120);
        let write = |path: &Path, old: bool| {
            std::fs::write(path, b"bytes").unwrap();
            if old {
                let file = std::fs::File::options().write(true).open(path).unwrap();
                file.set_modified(long_ago).unwrap();
            }
        };
        let [stale, fresh, alone, folder] = [2, 3, 4, 5].map(recording);
        for path in [&stale, &fresh, &folder] {
            write(path, true);
        }
        write(&part_path(&stale), true);
        write(&part_path(&fresh), false);
        write(&part_path(&alone), true);
        std::fs::create_dir(part_path(&folder)).unwrap();
        let others = [
            ".CapturaX 2026-12-01 15-33-08.png.part",
            ".other.mp4.part",
            "CapturaX 2026-12-01 15-33-08 (2).mp4.part",
        ];
        for other in others {
            write(&dir.path().join(other), true);
        }
        clean_parts(dir.path());
        assert!(!part_path(&stale).exists());
        assert_eq!(std::fs::read(&stale).unwrap(), b"bytes");
        for kept in [&fresh, &alone, &folder] {
            assert!(part_path(kept).exists(), "{}", kept.display());
        }
        assert!(others.iter().all(|other| dir.path().join(other).exists()));
        clean_parts(&dir.path().join("gone"));
    }

    #[test]
    fn openh264_takes_i420() {
        let encoder = |element| Encoder::new(Codec::H264, element, crate::encoders::Vendor::Software);
        assert_eq!(encoder_format(&encoder("openh264enc")), "I420");
        assert_eq!(encoder_format(&encoder("x264enc")), "NV12");
    }

    #[test]
    fn the_encoder_sees_no_new_caps_when_the_matrix_changes() {
        gst::init().unwrap();
        for (width, height) in [(1280, 720), (640, 360)] {
            let dir = tempfile::tempdir().unwrap();
            let mut plan = small_plan(dir.path().join("color.mp4"), 30, Vec::new());
            plan.input_size = Some((1280, 720));
            (plan.width, plan.height) = (width, height);
            plan.input_format = capture::PixelFormat::Nv12;
            plan.input_range = capture::Range::Limited;
            plan.input_matrix = Some(capture::Matrix::Bt601);
            let (sender, events) = std::sync::mpsc::channel();
            let sender = Mutex::new(sender);
            let recorder = Recorder::start_simulated(plan, Duration::from_millis(5), move |event| {
                let _ = sender.lock().unwrap().send(event);
            })
            .unwrap();
            let count = |pad: gst::Pad| {
                let seen = Arc::new(AtomicU64::new(0));
                let counted = seen.clone();
                pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                    if info.event().is_some_and(|event| event.type_() == gst::EventType::Caps) {
                        counted.fetch_add(1, Ordering::Relaxed);
                    }
                    gst::PadProbeReturn::Ok
                });
                seen
            };
            let given = count(recorder.queue.source().static_pad("src").unwrap());
            let seen = count(recorder.encoder.static_pad("sink").unwrap());
            let mut picture = vec![173u8; 1280 * 720];
            picture.extend([42, 26].repeat(1280 * 720 / 4));
            let picture = gst::Buffer::from_slice(picture);
            for n in 0..30u64 {
                if n % 10 == 0 && n > 0 {
                    let matrix = [capture::Matrix::Bt601, capture::Matrix::Bt709][(n / 10 % 2) as usize];
                    recorder.set_input_color(Some(matrix), capture::Range::Limited);
                }
                recorder
                    .video()
                    .push(picture.clone(), recorder.zero() + Duration::from_millis(n * 1000 / 30));
            }
            recorder.stop();
            while !matches!(
                events.recv_timeout(Duration::from_secs(60)).expect("Finished"),
                RecordEvent::Finished
            ) {}
            // The first caps may pass before the probes are on.
            assert!(given.load(Ordering::Relaxed) >= 2, "the input's caps changed twice");
            assert!(seen.load(Ordering::Relaxed) <= 1, "{height}p: the encoder got new caps");
        }
    }

    #[test]
    fn an_encoders_error_says_whether_it_repeats() {
        gst::init().unwrap();
        // Any element stands for the encoder: the error's source is what counts.
        let element = gst::ElementFactory::make("identity").build().unwrap();
        let other = gst::ElementFactory::make("identity").build().unwrap();
        let reported = |debug: &str, encoder: &gst::Element| {
            let message = gst::message::Error::builder(gst::StreamError::Encode, "Could not encode stream.")
                .debug(debug)
                .src(&element)
                .build();
            match message.view() {
                gst::MessageView::Error(e) => map_error(e, Some(encoder)),
                _ => unreachable!(),
            }
        };
        assert_eq!(
            reported("Failed to open session", &element),
            RecordError::EncoderFailed(Failure::Passing)
        );
        assert_eq!(
            reported("status: NV_ENC_ERR_UNSUPPORTED_DEVICE (2)", &element),
            RecordError::EncoderFailed(Failure::Repeats)
        );
        assert!(matches!(
            reported("Failed to open session", &other),
            RecordError::Other(_)
        ));
    }

    fn caps(format: &str, features: Option<&str>) -> gst::Caps {
        let builder = gst::Caps::builder("video/x-raw")
            .field("format", format)
            .field("width", 64i32)
            .field("height", 36i32)
            .field("framerate", gst::Fraction::new(60, 1));
        match features {
            Some(features) => builder.features([features]).build(),
            None => builder.build(),
        }
    }

    #[test]
    fn a_blank_frame_is_black_in_the_input_format() {
        gst::init().unwrap();
        let buffer = blank_frame(&caps("NV12", None)).unwrap();
        let map = buffer.map_readable().unwrap();
        // Limited-range black: Y 16, then U and V 128.
        let luma = 64 * 36;
        assert!(map[..luma].iter().all(|&y| y == 16), "luma {:?}", &map[..4]);
        assert!(map[luma..luma + 64 * 18].iter().all(|&c| c == 128));
        let buffer = blank_frame(&caps("BGRx", None)).unwrap();
        let map = buffer.map_readable().unwrap();
        assert!(map.as_chunks::<4>().0.iter().all(|p| p[..3] == [0, 0, 0]));
    }

    #[test]
    fn a_blank_frame_comes_in_d3d12_memory_where_d3d12_exists() {
        gst::init().unwrap();
        if gst::ElementFactory::find("d3d12upload").is_none() {
            return;
        }
        let wanted = caps("NV12", Some("memory:D3D12Memory"));
        let buffer = blank_frame(&wanted).unwrap();
        assert_eq!(buffer.n_memory(), 1);
        assert!(
            buffer
                .peek_memory(0)
                .allocator()
                .is_some_and(|a| a.name().to_lowercase().contains("d3d12"))
        );
    }

    #[test]
    fn amds_encoder_gets_a_screens_frames_on_the_graphics_card() {
        // Compatibility FR-006; skipped without the encoder or the D3D12 elements.
        gst::init().unwrap();
        if ["amfh264enc", "d3d12upload"]
            .iter()
            .any(|element| gst::ElementFactory::find(element).is_none())
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mut plan = small_plan(dir.path().join("a.mp4"), 30, Vec::new());
        (plan.width, plan.height) = (640, 360);
        plan.input_memory = InputMemory::D3d12;
        plan.input_range = capture::Range::Limited;
        plan.encoder = Encoder::new(Codec::H264, "amfh264enc", crate::encoders::Vendor::Amd);
        let (sender, events) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let recorder = Recorder::start(plan, move |event| {
            let _ = sender.lock().unwrap().send(event);
        })
        .unwrap();
        recorder.push_blank().unwrap();
        // The feeder repeats the frame until the encoder gives its first one.
        let event = events.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(matches!(event, RecordEvent::Started), "{event:?}");
        let agreed = recorder.encoder.static_pad("sink").unwrap().current_caps().unwrap();
        assert!(agreed.features(0).unwrap().contains(D3D11_MEMORY), "{agreed}");
        recorder.stop();
    }

    #[test]
    fn parts_go_on_after_a_panic_with_their_lock_held() {
        gst::init().unwrap();
        let (_output, parts) = parts_mixer(&gst::Pipeline::new()).unwrap();
        parts.add(1);
        std::thread::scope(|scope| {
            let holder = scope.spawn(|| {
                let _state = parts.lock();
                panic!("one part fails");
            });
            assert!(holder.join().is_err());
        });
        assert!(parts.state.is_poisoned());
        parts.add(2);
        parts.push(2, &[0.0; 960], 0);
        parts.remove(1);
        assert_eq!(parts.lock().live.keys().copied().collect::<Vec<_>>(), [2]);
        parts.end();
        assert!(parts.lock().stopped);
        let _ = parts.pipeline.set_state(gst::State::Null);
    }

    /// A small recording into `path` by the software encoder.
    fn small_plan(path: PathBuf, fps: u32, sources: Vec<Track>) -> Plan {
        Plan {
            output: Output::File(path),
            tracks: Tracks::Separate,
            audio_kbps: RECORDING_AUDIO_KBPS,
            input_size: None,
            // An encoder that holds no frames, so none of its latency hides a wait.
            live: true,
            width: 320,
            height: 180,
            fps,
            input_format: capture::PixelFormat::Nv12,
            input_memory: InputMemory::System,
            input_range: capture::Range::Limited,
            input_matrix: None,
            encoder: Encoder::new(Codec::H264, "x264enc", crate::encoders::Vendor::Software),
            bitrate_kbps: 1000,
            sources,
        }
    }

    /// The video frames `path` holds.
    fn video_packets(path: &Path) -> u64 {
        let reader = gst::parse::launch(&format!(
            "filesrc location=\"{}\" ! qtdemux ! h264parse ! fakesink name=out sync=false",
            path.to_string_lossy().replace('\\', "/")
        ))
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let packets = collect(&reader.by_name("out").unwrap().static_pad("sink").unwrap());
        reader.set_state(gst::State::Playing).unwrap();
        play_out(&reader);
        let count = packets.lock().unwrap().len();
        count as u64
    }

    /// A packet's time (ns) and bytes.
    type Packets = Vec<(u64, Vec<u8>)>;

    /// Records `seconds` of 60 fps video and one sound in real time through the product's pipeline,
    /// past the feeder: every packet of sound is on time and every frame waits for the next multiple
    /// of `hold`, so it is late by up to `hold` and they come in bursts. Returns what entered the
    /// muxer and what the file holds, per track (video, mix, source).
    fn hold_back_video(hold: Duration, seconds: u64) -> [Vec<Packets>; 2] {
        const FPS: u64 = 60;
        const PACKET: u64 = 10_000_000;
        gst::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("late.mp4");
        let system = Track {
            title: "System".into(),
            volume: 1.0,
            parts: false,
        };
        let plan = small_plan(path.clone(), FPS as u32, vec![system]);
        let built = build(&plan, Arc::new(|_| {}), Arc::default()).unwrap();
        let mux = built
            .pipeline
            .iterate_elements()
            .into_iter()
            .flatten()
            .find(|e| e.factory().is_some_and(|f| f.name() == "mp4mux"))
            .unwrap();
        let entered: Vec<Arc<Mutex<Packets>>> = mux.sink_pads().iter().map(collect).collect();

        let clock = gst::SystemClock::obtain();
        built.pipeline.use_clock(Some(&clock));
        built.pipeline.set_start_time(gst::ClockTime::NONE);
        built.pipeline.set_base_time(clock.time());
        let zero = Instant::now();
        built.pipeline.set_state(gst::State::Playing).unwrap();

        let hold = hold.as_nanos() as u64;
        let mut arrivals: Vec<(u64, Option<u64>, u64)> = (0..seconds * FPS)
            .map(|frame| {
                let pts = frame * 1_000_000_000 / FPS;
                ((pts / hold + 1) * hold, Some(frame), pts)
            })
            .chain((0..seconds * 1_000_000_000 / PACKET).map(|n| (n * PACKET, None, n * PACKET)))
            .collect();
        arrivals.sort();
        for (arrival, frame, pts) in arrivals {
            std::thread::sleep((zero + Duration::from_nanos(arrival)).saturating_duration_since(Instant::now()));
            match frame {
                Some(frame) => {
                    let mut buffer = gst::Buffer::from_mut_slice(vec![(frame * 4 % 256) as u8; 320 * 180 * 3 / 2]);
                    let stamped = buffer.get_mut().unwrap();
                    stamped.set_pts(gst::ClockTime::from_nseconds(pts));
                    stamped.set_duration(gst::ClockTime::from_nseconds(1_000_000_000 / FPS));
                    built.video_source.push_buffer(buffer).unwrap();
                }
                None => {
                    let samples: Vec<f32> = (0..960).map(|i| ((pts + i) as f32).sin() * 0.3).collect();
                    built.audio[0].push(&samples, pts);
                }
            }
        }
        built.video_source.end_of_stream().unwrap();
        built.audio[0].end();
        play_out(&built.pipeline);

        let reader = gst::parse::launch(&format!(
            "filesrc location=\"{}\" ! qtdemux name=d",
            path.to_string_lossy().replace('\\', "/")
        ))
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
        let held: Arc<Mutex<Vec<Arc<Mutex<Packets>>>>> = Arc::default();
        let (weak, tracks) = (reader.downgrade(), held.clone());
        reader.by_name("d").unwrap().connect_pad_added(move |_, pad| {
            tracks.lock().unwrap().push(collect(pad));
            let sink = gst::ElementFactory::make("fakesink")
                .property("async", false)
                .build()
                .unwrap();
            weak.upgrade().unwrap().add(&sink).unwrap();
            sink.sync_state_with_parent().unwrap();
            pad.link(&sink.static_pad("sink").unwrap()).unwrap();
        });
        reader.set_state(gst::State::Playing).unwrap();
        play_out(&reader);
        let take =
            |tracks: &[Arc<Mutex<Packets>>]| tracks.iter().map(|t| std::mem::take(&mut *t.lock().unwrap())).collect();
        let held = held.lock().unwrap();
        [take(&entered), take(&held)]
    }

    /// Every buffer that passes `pad` from now on.
    fn collect(pad: &gst::Pad) -> Arc<Mutex<Packets>> {
        let packets: Arc<Mutex<Packets>> = Arc::default();
        let into = packets.clone();
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, info| {
            if let Some(gst::PadProbeData::Buffer(buffer)) = &info.data {
                let bytes = buffer.map_readable().unwrap().to_vec();
                into.lock().unwrap().push((buffer.pts().unwrap().nseconds(), bytes));
            }
            gst::PadProbeReturn::Ok
        });
        packets
    }

    /// Waits for `pipeline`'s end of stream and closes it.
    fn play_out(pipeline: &gst::Pipeline) {
        let message = pipeline.bus().unwrap().timed_pop_filtered(
            gst::ClockTime::from_seconds(60),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        );
        pipeline.set_state(gst::State::Null).unwrap();
        let message = message.expect("the stream ends");
        assert!(matches!(message.view(), gst::MessageView::Eos(_)), "{message:?}");
    }

    /// An encoder that takes 50 ms a frame, a third of 60 fps, loses the rest: told once after 10 s,
    /// and the file goes on to its end.
    #[test]
    fn a_lasting_overload_is_told_once_and_the_recording_goes_on() {
        const FPS: u64 = 60;
        const SECONDS: u64 = 14;
        gst::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("slow.mp4");
        let (sender, events) = std::sync::mpsc::channel();
        let recorder = Recorder::start(small_plan(path.clone(), FPS as u32, Vec::new()), move |event| {
            let _ = sender.send((Instant::now(), event));
        })
        .unwrap();
        let slow = Arc::new(AtomicBool::new(true));
        let probed = slow.clone();
        recorder
            .encoder
            .static_pad("sink")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |_, _| {
                if probed.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                gst::PadProbeReturn::Ok
            });
        let zero = recorder.zero();
        for frame in 0..SECONDS * FPS {
            let at = zero + Duration::from_nanos(frame * 1_000_000_000 / FPS);
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            recorder
                .video()
                .push(gst::Buffer::from_slice(vec![128u8; 320 * 180 * 3 / 2]), at);
        }
        // The queue empties before Stop: nothing more is lost, and the counts are read while they
        // are there (the pipeline's end clears them).
        slow.store(false, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(500));
        let running = recorder.stats();
        recorder.stop();
        let mut told = Vec::new();
        loop {
            match events
                .recv_timeout(Duration::from_secs(20))
                .expect("the recording ends")
            {
                (at, RecordEvent::Overloaded) => told.push(at - zero),
                (_, RecordEvent::Finished) => break,
                (_, RecordEvent::Failed(e)) => panic!("{e}"),
                _ => {}
            }
        }
        let given = |video: Counts| video.pushed + video.repeated;
        let all = given(recorder.stats().video);
        println!("told at {told:?}; {running:?}; {all} given");
        assert_eq!(told.len(), 1);
        assert!(told[0] >= Duration::from_secs(10), "{told:?}");
        // Every frame given counts, the lost ones too, and the others are all in the file.
        let Frames { pushed, lost } = running.encoder;
        assert!(pushed >= given(running.video), "{running:?}");
        assert!(lost * 2 > pushed, "{lost} of {pushed} lost");
        assert_eq!(video_packets(&path), all - lost);
    }

    /// The gate of the late-frame tolerance (reliability research R4): `mp4mux` waits for the late
    /// video, whatever latency the inputs declare, and writes every frame and all the sound.
    #[test]
    fn a_file_keeps_everything_when_the_video_is_late() {
        let [entered, held] = hold_back_video(Duration::from_millis(100), 2);
        // 120 frames; 2 s of sound in packets of 1024 samples, in the mix and in the source's track.
        assert_eq!(entered.iter().map(Vec::len).collect::<Vec<_>>(), [120, 94, 94]);
        assert_eq!(held.len(), entered.len());
        for (track, (entered, held)) in entered.iter().zip(&held).enumerate() {
            assert_eq!(held.len(), entered.len(), "track {track}");
            for (index, (entered_packet, held_packet)) in entered.iter().zip(held).enumerate() {
                assert!(
                    entered_packet.1 == held_packet.1,
                    "track {track}: packet {index} changed"
                );
                // From the track's first packet: x264enc's times start at 1000 h.
                let (want, got) = (entered_packet.0 - entered[0].0, held_packet.0 - held[0].0);
                assert!(
                    want.abs_diff(got) <= 1000,
                    "track {track}: packet {index} at {got}, not {want} ns"
                );
            }
        }
    }
}
