//! The recording pipeline end to end (tasks T014, T015; the live's stream output, live task T015):
//! test sources pushed through `Recorder` in real time with the Software encoder into a temp folder
//! or a stream, then read back. The tests of what a file holds to the frame and of sound against
//! picture run on simulated time, at any machine speed (reliability research R5).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capturax_record::encoders::{Codec, Encoder, Vendor};
use capturax_record::pipeline::{
    self, AUDIO_CHANNELS, AUDIO_RATE, InputMemory, LIVE_AUDIO_KBPS, Output, Plan, RECORDING_AUDIO_KBPS, RecordError,
    RecordEvent, Recorder, Track, Tracks,
};
use gst::prelude::*;

const MS: u64 = 1_000_000;
/// The audio pushed per packet, as WASAPI's shared mode gives.
const PACKET_NS: u64 = 10 * MS;
/// From a frame's capture to the feeder, on simulated time.
const SIMULATED_DELAY: Duration = Duration::from_millis(5);
/// Only stops a hung test on simulated time: nothing is measured with it.
const LIMIT: Duration = Duration::from_secs(120);
/// An AAC packet: 1024 samples.
const AAC_PACKET_SECONDS: f64 = 1024.0 / AUDIO_RATE as f64;

fn software(element: &'static str) -> Encoder {
    Encoder::new(Codec::H264, element, Vendor::Software)
}

fn plan(dir: &Path, height: u32, fps: u32, sources: &[(&str, f32)]) -> Plan {
    Plan {
        output: Output::File(dir.join("CapturaX 2026-12-01 15-33-08.mp4")),
        tracks: Tracks::Separate,
        audio_kbps: RECORDING_AUDIO_KBPS,
        input_size: None,
        live: false,
        width: height * 16 / 9,
        height,
        fps,
        input_format: capture::PixelFormat::Nv12,
        input_memory: InputMemory::System,
        input_range: capture::Range::Full,
        input_matrix: None,
        encoder: software("x264enc"),
        bitrate_kbps: 4000,
        sources: sources
            .iter()
            .map(|(title, volume)| Track {
                title: title.to_string(),
                volume: *volume,
                parts: false,
            })
            .collect(),
    }
}

/// A non-live test source pulled on demand.
struct Pulled {
    pipeline: gst::Pipeline,
    sink: gst_app::AppSink,
}

impl Pulled {
    fn new(description: &str) -> Pulled {
        let pipeline = gst::parse::launch(&format!("{description} ! appsink name=out sync=false max-buffers=4"))
            .unwrap()
            .downcast::<gst::Pipeline>()
            .unwrap();
        let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
        pipeline.set_state(gst::State::Playing).unwrap();
        Pulled { pipeline, sink }
    }

    fn pull(&self) -> gst::Buffer {
        self.sink.pull_sample().unwrap().buffer_owned().unwrap()
    }
}

impl Drop for Pulled {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Starts `plan`, pushes `videotestsrc` and one `audiotestsrc` per source in real time for
/// `seconds` (each frame and packet at its time since the recording's zero), and returns the
/// recorder (not stopped) with its events.
fn record(plan: Plan, seconds: f64) -> (Recorder, mpsc::Receiver<RecordEvent>) {
    record_with(plan, seconds, |_| {})
}

/// [`record`], with `before` run on the recorder before the first frame.
fn record_with(plan: Plan, seconds: f64, before: impl FnOnce(&Recorder)) -> (Recorder, mpsc::Receiver<RecordEvent>) {
    // Exact times: a truncated interval puts three 30 fps frames a nanosecond short of 100 ms, and
    // `isofmp4mux` then closes each chunk a frame later (133 ms).
    let fps = u64::from(plan.fps);
    record_paced(plan, seconds, before, &|frame| frame * 1_000_000_000 / fps)
}

/// [`record_with`], each frame pushed at `frame_time(frame)`, in ns since the recording's zero.
fn record_paced(
    plan: Plan,
    seconds: f64,
    before: impl FnOnce(&Recorder),
    frame_time: &dyn Fn(u64) -> u64,
) -> (Recorder, mpsc::Receiver<RecordEvent>) {
    let (video, audio) = sources(&plan);
    let fps = plan.fps;
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let recorder = Recorder::start(plan, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    before(&recorder);
    push(&recorder, &video, &audio, fps, seconds, frame_time, true);
    (recorder, events)
}

/// [`record`] on simulated time: pushed as fast as the pipeline takes it, with nothing dropped.
fn record_simulated(plan: Plan, seconds: f64) -> (Recorder, mpsc::Receiver<RecordEvent>) {
    let (video, audio) = sources(&plan);
    let fps = plan.fps;
    let (recorder, events) = start_simulated(plan);
    let frame_time = |frame| frame * 1_000_000_000 / u64::from(fps);
    push(&recorder, &video, &audio, fps, seconds, &frame_time, false);
    (recorder, events)
}

fn start_simulated(plan: Plan) -> (Recorder, mpsc::Receiver<RecordEvent>) {
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let recorder = Recorder::start_simulated(plan, SIMULATED_DELAY, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    (recorder, events)
}

/// A `videotestsrc` in the plan's size and rate, and one `audiotestsrc` per source.
fn sources(plan: &Plan) -> (Pulled, Vec<Pulled>) {
    gst::init().unwrap();
    let (width, height) = plan.input_size.unwrap_or((plan.width, plan.height));
    let fps = plan.fps;
    let video = Pulled::new(&format!(
        "videotestsrc pattern=ball ! video/x-raw,format=NV12,width={width},height={height},framerate={fps}/1"
    ));
    let audio: Vec<Pulled> = (0..plan.sources.len())
        .map(|i| {
            Pulled::new(&format!(
                "audiotestsrc wave=sine freq={} volume=0.3 samplesperbuffer={} ! \
                 audio/x-raw,format=F32LE,rate={AUDIO_RATE},channels={AUDIO_CHANNELS},layout=interleaved",
                440 * (i + 1),
                PACKET_NS * u64::from(AUDIO_RATE) / 1_000_000_000,
            ))
        })
        .collect();
    (video, audio)
}

/// Pushes frames and packets in the order of their times, each at its time on the wall clock when
/// `paced`.
fn push(
    recorder: &Recorder,
    video: &Pulled,
    audio: &[Pulled],
    fps: u32,
    seconds: f64,
    frame_time: &dyn Fn(u64) -> u64,
    paced: bool,
) {
    let zero = recorder.zero();
    let frames = (seconds * f64::from(fps)).round() as u64;
    let packets = if audio.is_empty() {
        0
    } else {
        (seconds * 1e9 / PACKET_NS as f64).round() as u64
    };
    let (input, inputs) = (
        recorder.video(),
        (0..audio.len()).map(|i| recorder.audio(i).unwrap()).collect::<Vec<_>>(),
    );
    let (mut frame, mut packet) = (0u64, 0u64);
    while frame < frames || packet < packets {
        let next_frame = (frame < frames).then_some(frame_time(frame));
        let next_packet = (packet < packets).then_some(packet * PACKET_NS);
        let next = next_frame.into_iter().chain(next_packet).min().unwrap();
        let at = zero + Duration::from_nanos(next);
        if paced && let Some(wait) = at.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if Some(next) == next_frame {
            input.push(video.pull(), at);
            frame += 1;
        } else {
            for (source, pulled) in inputs.iter().zip(audio) {
                push_packet(source, pulled, next);
            }
            packet += 1;
        }
    }
}

/// Pushes the next packet of `pulled` into `source`, captured at `pts` ns since the recording's zero.
fn push_packet(source: &pipeline::AudioInput, pulled: &Pulled, pts: u64) {
    let buffer = pulled.pull();
    let map = buffer.map_readable().unwrap();
    let samples: Vec<f32> = map
        .as_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    source.push(&samples, pts);
}

/// Waits for `Finished`, failing on `Failed`; returns how long it took.
fn finished(events: &mpsc::Receiver<RecordEvent>, limit: Duration) -> Duration {
    let started = Instant::now();
    loop {
        let left = limit.saturating_sub(started.elapsed());
        match events.recv_timeout(left) {
            Ok(RecordEvent::Finished) => return started.elapsed(),
            Ok(RecordEvent::Failed(e)) => panic!("recording failed: {e}"),
            Ok(_) => {}
            Err(_) => panic!("no Finished within {limit:?}"),
        }
    }
}

/// One demuxed track.
#[derive(Debug, Default, Clone)]
struct Read {
    /// `video/x-h264`, `audio/mpeg`…
    kind: String,
    title: Option<String>,
    /// The end of the last buffer, ns.
    end: u64,
    /// The video's colorimetry after the parser.
    colorimetry: Option<String>,
    /// Decoded audio's sum of squares and sample count.
    squares: f64,
    samples: u64,
    /// The same per [`WINDOW_NS`] of the track's time.
    windows: Vec<(f64, u64)>,
}

impl Read {
    fn rms(&self) -> f64 {
        (self.squares / self.samples.max(1) as f64).sqrt()
    }

    fn seconds(&self) -> f64 {
        self.end as f64 / 1e9
    }

    /// The loudness of window `index`.
    fn window_rms(&self, index: usize) -> f64 {
        self.windows
            .get(index)
            .map_or(0.0, |(squares, samples)| (squares / (*samples).max(1) as f64).sqrt())
    }
}

/// The length of [`Read::windows`].
const WINDOW_NS: u64 = 100 * MS;

/// Every track of `path` in file order: its kind, title, end time, colorimetry and loudness.
fn read_back(path: &Path) -> Vec<Read> {
    gst::init().unwrap();
    let pipeline = gst::Pipeline::new();
    let file = gst::ElementFactory::make("filesrc")
        .property("location", path.to_string_lossy().as_ref())
        .build()
        .unwrap();
    let demux = gst::ElementFactory::make("qtdemux").build().unwrap();
    pipeline.add_many([&file, &demux]).unwrap();
    file.link(&demux).unwrap();
    let tracks: Arc<Mutex<Vec<Read>>> = Arc::default();
    {
        let (pipeline, tracks) = (pipeline.downgrade(), tracks.clone());
        demux.connect_pad_added(move |_, pad| {
            let pipeline = pipeline.upgrade().unwrap();
            let caps = pad.current_caps().unwrap();
            let kind = caps.structure(0).unwrap().name().to_string();
            let index = {
                let mut tracks = tracks.lock().unwrap();
                tracks.push(Read {
                    kind: kind.clone(),
                    ..Read::default()
                });
                tracks.len() - 1
            };
            let tags = tracks.clone();
            pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                if let Some(gst::PadProbeData::Event(event)) = &info.data
                    && let gst::EventView::Tag(tag) = event.view()
                    && let Some(title) = tag.tag().get::<gst::tags::Title>()
                {
                    tags.lock().unwrap()[index].title = Some(title.get().to_string());
                }
                gst::PadProbeReturn::Ok
            });
            let description = if kind.starts_with("video") {
                "queue ! h264parse ! appsink name=out sync=false"
            } else {
                "queue ! aacparse ! avdec_aac ! audioconvert ! audio/x-raw,format=F32LE ! appsink name=out sync=false"
            };
            let bin = gst::parse::bin_from_description(description, true).unwrap();
            pipeline.add(&bin).unwrap();
            pad.link(&bin.static_pad("sink").unwrap()).unwrap();
            let sink = bin.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
            let tracks = tracks.clone();
            sink.set_callbacks(
                gst_app::AppSinkCallbacks::builder()
                    .new_sample(move |sink| {
                        let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                        let buffer = sample.buffer().unwrap();
                        let mut tracks = tracks.lock().unwrap();
                        let track = &mut tracks[index];
                        if let (Some(pts), duration) = (buffer.pts(), buffer.duration()) {
                            let end = pts.nseconds() + duration.map_or(0, |d| d.nseconds());
                            track.end = track.end.max(end);
                        }
                        let structure = sample.caps().unwrap().structure(0).unwrap();
                        if track.kind.starts_with("video") {
                            track.colorimetry = structure.get::<String>("colorimetry").ok();
                        } else {
                            let map = buffer.map_readable().unwrap();
                            let pts = buffer.pts().map_or(0, |pts| pts.nseconds());
                            for (i, b) in map.as_slice().as_chunks::<4>().0.iter().enumerate() {
                                let s = f64::from(f32::from_le_bytes(*b));
                                track.squares += s * s;
                                track.samples += 1;
                                let frame = (i / AUDIO_CHANNELS as usize) as u64;
                                let at = pts + frame * 1_000_000_000 / u64::from(AUDIO_RATE);
                                let window = (at / WINDOW_NS) as usize;
                                if track.windows.len() <= window {
                                    track.windows.resize(window + 1, (0.0, 0));
                                }
                                track.windows[window].0 += s * s;
                                track.windows[window].1 += 1;
                            }
                        }
                        Ok(gst::FlowSuccess::Ok)
                    })
                    .build(),
            );
            bin.sync_state_with_parent().unwrap();
        });
    }
    pipeline.set_state(gst::State::Playing).unwrap();
    let bus = pipeline.bus().unwrap();
    let message = bus
        .timed_pop_filtered(
            gst::ClockTime::from_seconds(LIMIT.as_secs()),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .expect("the read-back ends");
    if let gst::MessageView::Error(e) = message.view() {
        panic!("read-back of {}: {} {:?}", path.display(), e.error(), e.debug());
    }
    pipeline.set_state(gst::State::Null).unwrap();
    tracks.lock().unwrap().clone()
}

/// The file's top-level box types.
fn top_boxes(path: &Path) -> Vec<String> {
    boxes(&std::fs::read(path).unwrap())
        .into_iter()
        .map(|(_, kind)| kind)
        .collect()
}

/// The top-level boxes of `data`: each one's offset and type.
fn boxes(data: &[u8]) -> Vec<(usize, String)> {
    let mut boxes = Vec::new();
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let size32 = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as u64;
        let kind = String::from_utf8_lossy(&data[at + 4..at + 8]).into_owned();
        let size = match size32 {
            0 => (data.len() - at) as u64,
            1 => u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap()),
            n => n,
        };
        boxes.push((at, kind));
        if size < 8 {
            break;
        }
        at += size as usize;
    }
    boxes
}

/// How many sample descriptions the first track (the video) has: its `stsd` entry count.
fn video_sample_descriptions(path: &Path) -> u32 {
    let data = std::fs::read(path).unwrap();
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let end = match size {
            0 => data.len(),
            1 => at + u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap()) as usize,
            n => at + n,
        };
        if &data[at + 4..at + 8] == b"moov" {
            let moov = &data[at..end];
            let stsd = moov.windows(4).position(|w| w == b"stsd").expect("an stsd box");
            return u32::from_be_bytes(moov[stsd + 8..stsd + 12].try_into().unwrap());
        }
        at = end.max(at + 8);
    }
    panic!("no moov box");
}

fn kinds_and_titles(tracks: &[Read]) -> Vec<(String, Option<String>)> {
    tracks.iter().map(|t| (t.kind.clone(), t.title.clone())).collect()
}

fn assert_ends_near(tracks: &[Read], seconds: f64) {
    for track in tracks {
        assert!(
            (track.seconds() - seconds).abs() <= 0.1,
            "{} {:?} ends at {:.3} s, recorded {seconds} s",
            track.kind,
            track.title,
            track.seconds()
        );
    }
}

/// On simulated time the source's length is exact: a track ends within one AAC packet of it.
fn assert_ends_at(tracks: &[Read], seconds: f64) {
    for track in tracks {
        assert!(
            (track.seconds() - seconds).abs() <= AAC_PACKET_SECONDS,
            "{} {:?} ends at {:.3} s, recorded {seconds} s",
            track.kind,
            track.title,
            track.seconds()
        );
    }
}

fn no_part_file(path: &Path) {
    assert!(!pipeline::part_path(path).exists(), "a part file is left");
}

/// Waits for the copy's result.
fn copy(path: &Path) -> Result<(), RecordError> {
    let (sender, receiver) = mpsc::channel();
    let _handle = pipeline::copy_to_plain(path, None, move |result| {
        let _ = sender.send(result);
    })?;
    receiver.recv_timeout(LIMIT).expect("the copy ends")
}

#[test]
fn thirty_seconds_of_1080p30_with_two_sources() {
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 1080, 30, &[("System", 1.0), ("Card", 0.8)]);
    let path = plan.output.file().unwrap().to_path_buf();
    let (recorder, events) = record_simulated(plan, 30.0);
    recorder.stop();
    finished(&events, LIMIT);
    let video = recorder.stats().video;
    drop(recorder);
    assert_eq!((video.pushed, video.repeated, video.dropped), (900, 0, 0));

    let expected = [
        ("video/x-h264".to_string(), None),
        ("audio/mpeg".to_string(), Some("Mix".to_string())),
        ("audio/mpeg".to_string(), Some("System".to_string())),
        ("audio/mpeg".to_string(), Some("Card".to_string())),
    ];
    assert!(
        top_boxes(&path).iter().any(|b| b == "moof"),
        "the recording is fragmented"
    );
    let recorded = read_back(&path);
    assert_eq!(kinds_and_titles(&recorded), expected);
    assert_ends_at(&recorded, 30.0);
    let colorimetry: gst_video::VideoColorimetry = recorded[0]
        .colorimetry
        .as_deref()
        .expect("colorimetry in the stream")
        .parse()
        .unwrap();
    assert_eq!(colorimetry.range(), gst_video::VideoColorRange::Range16_235);
    assert_eq!(colorimetry.matrix(), gst_video::VideoColorMatrix::Bt709);

    copy(&path).unwrap();
    no_part_file(&path);
    let boxes = top_boxes(&path);
    assert!(!boxes.iter().any(|b| b == "moof"), "plain MP4: {boxes:?}");
    let copied = read_back(&path);
    assert_eq!(kinds_and_titles(&copied), expected);
    assert_ends_at(&copied, 30.0);
}

/// When each of `frames` frames at `fps` reaches the recorder, in ns since the recording's zero:
/// [`SIMULATED_DELAY`] after its capture, but one in 30 is held back up to `most` ns, at random (the
/// same every run), and those behind it wait for it. Most are on time on purpose: the feeder learns
/// a delay that every frame has, and the file's tolerance would not be tested.
fn held_back(frames: u64, fps: u64, most: u64) -> Vec<u64> {
    let usual = SIMULATED_DELAY.as_nanos() as u64;
    let mut state = 7u64;
    let mut random = |bound: u64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (state >> 33) % bound
    };
    let mut last = 0;
    (0..frames)
        .map(|frame| {
            let held = random(30) == 0;
            let delay = if held { usual + random(most - usual + 1) } else { usual };
            last = last.max(frame * 1_000_000_000 / fps + delay);
            last
        })
        .collect()
}

/// SC-003 of the reliability spec: frames that reach the recorder late, each by its own time, are all
/// in the file, each in its own slot.
#[test]
fn sixty_seconds_of_late_frames_are_all_in_the_file() {
    const SECONDS: u64 = 60;
    const FPS: u64 = 60;
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 360, FPS as u32, &[("System", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    let (video, audio) = sources(&plan);
    let (recorder, events) = start_simulated(plan);
    let zero = recorder.zero();
    let input = recorder.video();
    let arrivals = held_back(SECONDS * FPS, FPS, 90 * MS);
    // The sound is on time: each frame comes after the packets captured before its arrival.
    let mut packets = 0;
    let push_sound = |until: u64, packets: &mut u64| {
        while *packets * PACKET_NS < until.min(SECONDS * 1_000_000_000) {
            push_packet(&recorder.audio(0).unwrap(), &audio[0], *packets * PACKET_NS);
            *packets += 1;
        }
    };
    for (frame, &arrival) in arrivals.iter().enumerate() {
        push_sound(arrival, &mut packets);
        let captured = frame as u64 * 1_000_000_000 / FPS;
        input.push_arriving(
            video.pull(),
            zero + Duration::from_nanos(captured),
            zero + Duration::from_nanos(arrival),
        );
    }
    push_sound(u64::MAX, &mut packets);
    recorder.stop();
    finished(&events, LIMIT);
    let counts = recorder.stats().video;
    drop(recorder);
    assert_eq!((counts.pushed, counts.repeated, counts.dropped), (SECONDS * FPS, 0, 0));

    let (mut times, _) = played(&path, "video");
    times.sort_unstable();
    assert_eq!(times.len() as u64, SECONDS * FPS);
    // The file's clock may round a time.
    for (frame, &time) in times.iter().enumerate() {
        let slot = frame as u64 * 1_000_000_000 / FPS;
        assert!(time.abs_diff(slot) < MS, "frame {frame} plays at {time} ns, not {slot}");
    }
    assert_ends_at(&read_back(&path), SECONDS as f64);
}

/// The times of every decoded buffer of the first `video` or `audio` track of `path`, in the
/// order a player gets them, and the track's end; ns.
fn played(path: &Path, track: &str) -> (Vec<u64>, u64) {
    let decoder = match track {
        "video" => "h264parse ! avdec_h264",
        _ => "aacparse ! avdec_aac",
    };
    let pulled = Pulled::new(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.{track}_0 ! queue ! {decoder}",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ));
    let (mut times, mut end) = (Vec::new(), 0);
    while let Ok(sample) = pulled.sink.pull_sample() {
        let buffer = sample.buffer().unwrap();
        let time = buffer.pts().unwrap().nseconds();
        times.push(time);
        end = end.max(time + buffer.duration().map_or(0, |d| d.nseconds()));
    }
    (times, end)
}

/// The one test of a whole recording on the wall clock: it checks only what holds on a machine of
/// any speed. What the file holds to the frame is checked on simulated time.
#[test]
fn a_recording_in_real_time_plays_with_both_tracks() {
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 360, 30, &[("System", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    let (recorder, events) = record(plan, 2.0);
    recorder.stop();
    // The source ran until here; the last frame's slot may end one frame later.
    let source = recorder.zero().elapsed().as_nanos() as u64 + 1_000_000_000 / 30;
    finished(&events, LIMIT);
    drop(recorder);
    for track in ["video", "audio"] {
        let (times, end) = played(&path, track);
        assert!(!times.is_empty(), "no {track}");
        assert!(times.windows(2).all(|w| w[0] < w[1]), "{track} goes back: {times:?}");
        assert!(end <= source, "{track} ends at {end} ns, its source at {source} ns");
    }
}

#[test]
fn a_dropped_copy_leaves_the_recording() {
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 720, 30, &[("System", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    let (recorder, events) = record(plan, 2.0);
    recorder.stop();
    finished(&events, Duration::from_secs(2));
    drop(recorder);

    assert_eq!(
        pipeline::copy_to_plain(&path, Some(1000), |_| {}).err(),
        Some(RecordError::DiskFull)
    );
    no_part_file(&path);

    let called = Arc::new(AtomicBool::new(false));
    let handle = {
        let called = called.clone();
        pipeline::copy_to_plain(&path, None, move |_| called.store(true, Ordering::Relaxed)).unwrap()
    };
    drop(handle);
    no_part_file(&path);
    let tracks = read_back(&path);
    assert_eq!(tracks.len(), 3);
    assert_ends_near(&tracks, 2.0);
}

#[test]
fn a_jittered_59_94_capture_copies_with_one_sample_description() {
    // A capture card's frames: 59.94 fps, each up to half a millisecond late. Before the fix the
    // copy had a sample description per frame rate switch (16 in 10 s, 7215 in an hour).
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 360, 60, &[("Card", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    const LATE_NS: [u64; 7] = [0, 170_000, 0, 340_000, 0, 170_000, 500_000];
    let (recorder, events) = record_paced(plan, 10.0, |_| {}, &|frame| {
        frame * 1_001_000_000 / 60 + LATE_NS[(frame % 7) as usize]
    });
    recorder.stop();
    finished(&events, Duration::from_secs(2));
    drop(recorder);

    copy(&path).unwrap();
    assert_eq!(video_sample_descriptions(&path), 1);
    assert_ends_near(&read_back(&path), 10.0);
}

#[test]
fn a_killed_recording_keeps_what_was_written() {
    let dir = tempfile::tempdir().unwrap();
    let plan = plan(dir.path(), 720, 30, &[("System", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    let (recorder, _events) = record(plan, 5.0);
    // No stop and no end of stream (F22).
    drop(recorder);
    let tracks = read_back(&path);
    assert_eq!(tracks.len(), 3, "{tracks:?}");
    // Every fragment before the last second, within the 100 ms the other checks allow.
    for track in &tracks {
        assert!(
            track.seconds() >= 3.9,
            "{} ends at {:.3} s",
            track.kind,
            track.seconds()
        );
    }
}

#[test]
fn a_muted_source_is_silent_and_leaves_the_mix() {
    let dir = tempfile::tempdir().unwrap();
    // 360p: the BT.601 path.
    let plan = plan(dir.path(), 360, 30, &[("Loud", 1.0), ("Muted", 1.0)]);
    let path = plan.output.file().unwrap().to_path_buf();
    // The volume changes before the first packet (FR-022).
    let (recorder, events) = record_with(plan, 3.0, |recorder| recorder.set_volume(1, 0.0));
    recorder.stop();
    finished(&events, Duration::from_secs(2));
    drop(recorder);

    let tracks = read_back(&path);
    let titles: Vec<_> = tracks.iter().map(|t| t.title.clone().unwrap_or_default()).collect();
    assert_eq!(titles, ["", "Mix", "Loud", "Muted"]);
    let (mix, loud, muted) = (tracks[1].rms(), tracks[2].rms(), tracks[3].rms());
    println!("rms: mix {mix:.4}, loud {loud:.4}, muted {muted:.6}");
    assert!(loud > 0.1, "the loud source is heard");
    assert!(muted < 1e-3, "the muted source is silent");
    // Both at full volume would give √2 × loud.
    assert!((mix / loud - 1.0).abs() < 0.15, "the mix holds the loud source only");
    let colorimetry: gst_video::VideoColorimetry = tracks[0].colorimetry.as_deref().unwrap().parse().unwrap();
    assert_eq!(colorimetry.matrix(), gst_video::VideoColorMatrix::Bt601);
    assert_eq!(colorimetry.range(), gst_video::VideoColorRange::Range16_235);
}

/// A 0.3 sine at 440 Hz in packets of [`PACKET_NS`] from `start`, stereo, with the phase of its
/// time since the recording's zero.
fn tone(start_ns: u64) -> Vec<f32> {
    let frames = PACKET_NS * u64::from(AUDIO_RATE) / 1_000_000_000;
    let first = start_ns * u64::from(AUDIO_RATE) / 1_000_000_000;
    (first..first + frames)
        .flat_map(|n| {
            let s = 0.3 * (2.0 * std::f64::consts::PI * 440.0 * n as f64 / f64::from(AUDIO_RATE)).sin();
            [s as f32; AUDIO_CHANNELS as usize]
        })
        .collect()
}

#[test]
fn parts_join_and_leave_while_recording() {
    // System summed from parts (task T051): part 1 sounds from 1 s to 3 s; part 2 is added as part 1
    // leaves (its input released at once if the mixer had drained it), sounds from 3.5 s to 5 s.
    const SECONDS: u64 = 6;
    const LOUD: [(u64, u64); 2] = [(1000, 3000), (3500, 5000)];
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 360, 30, &[("System", 1.0)]);
    plan.sources[0].parts = true;
    let path = plan.output.file().unwrap().to_path_buf();
    let video = Pulled::new("videotestsrc pattern=ball ! video/x-raw,format=NV12,width=640,height=360,framerate=30/1");
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let recorder = Recorder::start(plan, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    let (zero, input, system) = (recorder.zero(), recorder.video(), recorder.audio(0).unwrap());
    // A plain push into parts is ignored.
    system.push(&tone(0), 0);

    let (frames, packets) = (SECONDS * 30, SECONDS * 1_000_000_000 / PACKET_NS);
    let (mut frame, mut packet) = (0u64, 0u64);
    while frame < frames || packet < packets {
        let next_frame = (frame < frames).then_some(frame * 1_000_000_000 / 30);
        let next_packet = (packet < packets).then_some(packet * PACKET_NS);
        let next = next_frame.into_iter().chain(next_packet).min().unwrap();
        let at = zero + Duration::from_nanos(next);
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if Some(next) == next_frame {
            input.push(video.pull(), at);
            frame += 1;
            continue;
        }
        match next / MS {
            1000 => system.add_part(1),
            3000 => {
                system.remove_part(1);
                system.add_part(2);
                system.add_part(2);
            }
            5000 => system.remove_part(2),
            _ => {}
        }
        for (part, (start, end)) in (1u64..).zip(LOUD) {
            if (start * MS..end * MS).contains(&next) {
                system.push_part(part, &tone(next), next);
            }
        }
        // Part 1 after it left: ignored.
        if next / MS >= 3000 {
            system.push_part(1, &tone(next), next);
        }
        packet += 1;
    }
    recorder.stop();
    finished(&events, Duration::from_secs(2));
    drop(recorder);

    let tracks = read_back(&path);
    let titles: Vec<_> = tracks.iter().map(|t| t.title.clone().unwrap_or_default()).collect();
    assert_eq!(titles, ["", "Mix", "System"]);
    assert_ends_near(&tracks, SECONDS as f64);
    let expected = SECONDS * u64::from(AUDIO_RATE) * u64::from(AUDIO_CHANNELS);
    for track in &tracks[1..] {
        assert!(
            track.samples as f64 >= expected as f64 * 0.99,
            "{:?} has {} of {expected} samples: not continuous",
            track.title,
            track.samples
        );
        // Each window clear of a change by one window: loud inside a part's sound, silent elsewhere.
        let window_ms = WINDOW_NS / MS;
        let loudness: Vec<String> = (0..track.windows.len())
            .map(|w| format!("{:.2}", track.window_rms(w)))
            .collect();
        println!("{:?}: {}", track.title, loudness.join(" "));
        for window in 0..(SECONDS * 1000 / window_ms) {
            let (from, to) = (window * window_ms, (window + 1) * window_ms);
            let near = |at: u64| from < at + window_ms && at < to + window_ms;
            if LOUD.iter().any(|&(start, end)| near(start) || near(end)) {
                continue;
            }
            let rms = track.window_rms(window as usize);
            if LOUD.iter().any(|&(start, end)| start <= from && to <= end) {
                assert!(rms > 0.15, "{:?} at {from} ms: {rms:.3}, a part sounds", track.title);
            } else {
                assert!(rms < 0.01, "{:?} at {from} ms: {rms:.3}, no part sounds", track.title);
            }
        }
    }
}

#[test]
fn openh264_records_from_nv12() {
    gst::init().unwrap();
    if gst::ElementFactory::find("openh264enc").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 30, &[]);
    plan.encoder = software("openh264enc");
    let path = plan.output.file().unwrap().to_path_buf();
    let (recorder, events) = record(plan, 1.0);
    recorder.stop();
    finished(&events, Duration::from_secs(2));
    drop(recorder);
    let tracks = read_back(&path);
    assert_eq!(kinds_and_titles(&tracks), [("video/x-h264".to_string(), None)]);
    assert_ends_near(&tracks, 1.0);
}

#[test]
fn an_unwritable_folder_is_refused_at_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 30, &[]);
    plan.output = Output::File(PathBuf::from(dir.path()).join("missing").join("file.mp4"));
    let result = Recorder::start(plan, |_| {});
    assert_eq!(result.err(), Some(RecordError::NotWritable));
}

/// The luma's lowest and highest values of the first decoded frame of `path`.
fn first_luma_range(path: &Path) -> (u8, u8) {
    gst::init().unwrap();
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.video_0 ! h264parse ! avdec_h264 ! \
         video/x-raw,format=I420 ! appsink name=out sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let sample = sink.pull_sample().unwrap();
    let info = gst_video::VideoInfo::from_caps(sample.caps().unwrap()).unwrap();
    let buffer = sample.buffer().unwrap().map_readable().unwrap();
    let luma = &buffer[..(info.width() * info.height()) as usize];
    let range = (*luma.iter().min().unwrap(), *luma.iter().max().unwrap());
    pipeline.set_state(gst::State::Null).unwrap();
    range
}

/// A picture of `low` above and `high` below in an input declared `range`, recorded through
/// `encoder` (`change` runs on the recorder before the frames); the first decoded frame's
/// lowest and highest luma. None without the encoder.
fn levels(
    encoder: &'static str,
    vendor: Vendor,
    range: capture::Range,
    (low, high): (u8, u8),
    change: impl FnOnce(&Recorder),
) -> Option<(u8, u8)> {
    gst::init().unwrap();
    gst::ElementFactory::find(encoder)?;
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 30, &[]);
    plan.input_range = range;
    plan.encoder = Encoder::new(Codec::H264, encoder, vendor);
    let path = plan.output.file().unwrap().to_path_buf();
    let (width, height) = (plan.width as usize, plan.height as usize);
    let mut frame = vec![low; width * height * 3 / 2];
    frame[width * height / 2..width * height].fill(high);
    frame[width * height..].fill(128);
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let recorder = Recorder::start(plan, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    change(&recorder);
    let input = recorder.video();
    for n in 0..30u64 {
        let at = recorder.zero() + Duration::from_millis(n * 33);
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        input.push(gst::Buffer::from_slice(frame.clone()), at);
    }
    recorder.stop();
    finished(&events, Duration::from_secs(10));
    drop(recorder);
    Some(first_luma_range(&path))
}

fn limited((low, high): (u8, u8)) -> bool {
    (14..=18).contains(&low) && (233..=237).contains(&high)
}

#[test]
fn a_full_range_input_is_recorded_in_limited_range() {
    // Research R6: `videoconvert` alone keeps 0..255 between YUV formats.
    let got = levels("x264enc", Vendor::Software, capture::Range::Full, (0, 255), |_| {}).unwrap();
    assert!(limited(got), "{got:?}");
}

#[test]
fn a_limited_range_input_is_kept() {
    let got = levels("x264enc", Vendor::Software, capture::Range::Limited, (16, 235), |_| {}).unwrap();
    assert!(limited(got), "{got:?}");
}

#[test]
fn the_input_range_follows_the_source_while_recording() {
    // Auto's inferred range comes after Start (FR-027).
    let got = levels(
        "x264enc",
        Vendor::Software,
        capture::Range::Limited,
        (0, 255),
        |recorder| {
            recorder.set_input_color(None, capture::Range::Full);
        },
    )
    .unwrap();
    assert!(limited(got), "{got:?}");
}

#[test]
#[ignore = "needs an NVIDIA GPU"]
fn a_full_range_input_is_recorded_in_limited_range_by_nvenc() {
    let Some(got) = levels("nvh264enc", Vendor::Nvidia, capture::Range::Full, (0, 255), |_| {}) else {
        return;
    };
    assert!(limited(got), "{got:?}");
}

/// Records 3 s of a white bar on black, 1280 × 720 at 30 fps, pushed as NV12 in D3D12 memory in
/// limited range as a screen session gives (task T036: `d3d12convert` in another pipeline), through
/// `encoder`, on simulated time; the frames pushed, the video's end in seconds and the first frame's lowest and
/// highest luma. None without the encoder or the D3D12 elements (Windows).
fn record_d3d12(encoder: &'static str, vendor: Vendor) -> Option<(u64, f64, (u8, u8))> {
    gst::init().unwrap();
    gst::ElementFactory::find(encoder)?;
    gst::ElementFactory::find("d3d12upload")?;
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 30, &[]);
    plan.input_memory = InputMemory::D3d12;
    plan.input_range = capture::Range::Limited;
    plan.encoder = Encoder::new(Codec::H264, encoder, vendor);
    let path = plan.output.file().unwrap().to_path_buf();
    let frames = Pulled::new(&format!(
        "videotestsrc pattern=bar ! video/x-raw,format=BGRA,width=640,height=480,framerate=30/1 !          d3d12upload ! d3d12convert add-borders=true ! {}",
        capture::screen::output_caps(1280, 720)
    ));
    let (recorder, events) = start_simulated(plan);
    let input = recorder.video();
    for n in 0..90u64 {
        let at = recorder.zero() + Duration::from_nanos(n * 1_000_000_000 / 30);
        input.push(frames.pull(), at);
    }
    recorder.stop();
    finished(&events, Duration::from_secs(10));
    let pushed = recorder.stats().video.pushed;
    drop(recorder);
    let end = read_back(&path)[0].seconds();
    Some((pushed, end, first_luma_range(&path)))
}

#[test]
fn d3d12_frames_are_downloaded_for_a_software_encoder() {
    let Some((pushed, end, levels)) = record_d3d12("x264enc", Vendor::Software) else {
        return;
    };
    assert_eq!(pushed, 90);
    assert!((end - 3.0).abs() < 0.1, "ends at {end} s");
    assert!(limited(levels), "{levels:?}");
}

#[test]
fn d3d12_frames_are_copied_to_d3d11_for_amds_encoder() {
    // Compatibility FR-006; skipped where there is none.
    let Some((pushed, end, levels)) = record_d3d12("amfh264enc", Vendor::Amd) else {
        return;
    };
    assert_eq!(pushed, 90);
    assert!((end - 3.0).abs() < 0.1, "ends at {end} s");
    // Limited range, not full (0 and 255). At this bitrate AMD's encoder makes 13 beside the bar's
    // edge, the same from system memory.
    let (low, high) = levels;
    assert!((12..=18).contains(&low) && (233..=239).contains(&high), "{levels:?}");
}

#[test]
#[ignore = "needs an NVIDIA GPU"]
fn d3d12_frames_go_straight_into_nvenc() {
    let Some((pushed, end, levels)) = record_d3d12("nvh264enc", Vendor::Nvidia) else {
        return;
    };
    assert_eq!(pushed, 90);
    assert!((end - 3.0).abs() < 0.1, "ends at {end} s");
    assert!(limited(levels), "{levels:?}");
}

#[test]
#[ignore = "needs a GPU with a D3D12 video encoder"]
fn d3d12_frames_go_straight_into_the_d3d12_encoder() {
    let Some((pushed, end, levels)) = record_d3d12("d3d12h264enc", Vendor::Nvidia) else {
        return;
    };
    assert_eq!(pushed, 90);
    assert!((end - 3.0).abs() < 0.1, "ends at {end} s");
    assert!(limited(levels), "{levels:?}");
}

/// The wide screens of compatibility SC-001.
const WIDE: [(u32, u32); 2] = [(5120, 1440), (7680, 2160)];
/// Frames of each of their recordings.
const WIDE_FRAMES: u64 = 15;

/// `plan` for a picture of `size` as the app makes it: the size `fit` gives, scaled in the
/// pipeline when it is another.
fn fitted(mut plan: Plan, size: (u32, u32), encoder: &Encoder) -> Plan {
    (plan.width, plan.height) = capturax_record::fit::fit(size, encoder.limit, plan.live);
    plan.input_size = ((plan.width, plan.height) != size).then_some(size);
    plan.encoder = encoder.clone();
    plan.bitrate_kbps = 20_000;
    plan
}

/// The video's size and number of frames in the file at `path`, any format.
fn size_and_frames(path: &Path) -> ((i32, i32), u64) {
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.video_0 ! appsink name=out sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let (mut size, mut frames) = ((0, 0), 0);
    while let Ok(sample) = sink.pull_sample() {
        let structure = sample.caps().unwrap().structure(0).unwrap();
        size = (structure.get("width").unwrap(), structure.get("height").unwrap());
        frames += 1;
    }
    pipeline.set_state(gst::State::Null).unwrap();
    (size, frames)
}

/// Records [`WIDE_FRAMES`] of `plan` on simulated time, from D3D12 memory when it says so; the
/// size and the frames made.
fn wide_made(plan: Plan) -> ((i32, i32), u64) {
    let (width, height) = plan.input_size.unwrap_or((plan.width, plan.height));
    let path = plan.output.file().unwrap().to_path_buf();
    let fps = u64::from(plan.fps);
    let frames = if plan.input_memory == InputMemory::D3d12 {
        Pulled::new(&format!(
            "videotestsrc pattern=ball ! video/x-raw,format=BGRA,width=640,height=480,framerate=30/1 ! \
             d3d12upload ! d3d12convert add-borders=true ! {}",
            capture::screen::output_caps(width, height)
        ))
    } else {
        Pulled::new(&format!(
            "videotestsrc pattern=ball ! video/x-raw,format=NV12,width={width},height={height},framerate={fps}/1"
        ))
    };
    let (recorder, events) = start_simulated(plan);
    let frame_time = |frame| frame * 1_000_000_000 / fps;
    let seconds = WIDE_FRAMES as f64 / fps as f64;
    push(&recorder, &frames, &[], fps as u32, seconds, &frame_time, false);
    recorder.stop();
    finished(&events, LIMIT);
    drop(recorder);
    let recorded = size_and_frames(&path);
    copy(&path).unwrap();
    assert_eq!(size_and_frames(&path), recorded, "the plain copy");
    recorded
}

#[test]
fn a_wide_picture_is_recorded_at_the_size_its_encoder_takes() {
    gst::init().unwrap();
    // A software encoder with the hardware ones' limit.
    let mut encoder = software("x264enc");
    encoder.limit = (4096, 4096);
    let dir = tempfile::tempdir().unwrap();
    let plan = fitted(plan(dir.path(), 720, 30, &[]), WIDE[0], &encoder);
    let (size, frames) = wide_made(plan);
    assert_eq!(size, (4096, 1152));
    assert_eq!(frames, WIDE_FRAMES);
}

#[test]
#[ignore = "needs hardware encoders"]
fn wide_screens_are_made_in_h264_five_times() {
    wide_screens_five_times(Codec::H264);
}

#[test]
#[ignore = "needs hardware encoders"]
fn wide_screens_are_made_in_hevc_five_times() {
    wide_screens_five_times(Codec::Hevc);
}

#[test]
#[ignore = "needs a hardware AV1 encoder"]
fn wide_screens_are_made_in_av1_five_times() {
    wide_screens_five_times(Codec::Av1);
}

/// SC-001: 5 recordings of each wide screen with every hardware encoder of `codec` this computer
/// has, and with the live's settings in H.264.
fn wide_screens_five_times(codec: Codec) {
    gst::init().unwrap();
    let (sender, ready) = mpsc::channel();
    capturax_record::encoders::probe_encoders(
        None,
        |_| None,
        move |found| {
            let _ = sender.send(found);
        },
    );
    let encoders = ready.recv_timeout(LIMIT).unwrap();
    let memories: &[InputMemory] = if cfg!(windows) {
        &[InputMemory::System, InputMemory::D3d12]
    } else {
        &[InputMemory::System]
    };
    let mut made = 0;
    for encoder in encoders
        .iter()
        .filter(|e| e.codec == codec && e.vendor != Vendor::Software)
    {
        for size in WIDE {
            for &memory in memories {
                for live in [false, true] {
                    if live && codec != Codec::H264 {
                        continue;
                    }
                    for _ in 0..5 {
                        let dir = tempfile::tempdir().unwrap();
                        let mut plan = plan(dir.path(), 720, 30, &[]);
                        plan.live = live;
                        plan.input_memory = memory;
                        plan.input_range = capture::Range::Limited;
                        let plan = fitted(plan, size, encoder);
                        let want = (plan.width as i32, plan.height as i32);
                        let case = format!("{} from {size:?} {memory:?}, live {live}", encoder.element);
                        assert_eq!(wide_made(plan), (want, WIDE_FRAMES), "{case}");
                        made += 1;
                    }
                }
            }
            println!("{} from {size:?}: made", encoder.element);
        }
    }
    println!("{made} recordings");
    assert!(made > 0, "no hardware encoder");
}

/// One flash and one beep a second, both at half past: the first 21 ms of a recording's sound
/// fade in (the AAC priming dropped, research R4).
const FLASH_SECONDS: u64 = 4;
/// The beep: 1 kHz for 50 ms.
const BEEP_HZ: f64 = 1000.0;
const BEEP_SECONDS: f64 = 0.05;

/// Records [`FLASH_SECONDS`] of a white frame and a beep each second, both pushed with identical
/// times, through `plan` (720p60, one source; task T032a) on simulated time, and stops it.
fn record_flash_and_beep(plan: Plan) {
    gst::init().unwrap();
    let (width, height) = (plan.width as usize, plan.height as usize);
    let frame = |white: bool| {
        let mut data = vec![if white { 255u8 } else { 0 }; width * height];
        data.extend(std::iter::repeat_n(128u8, width * height / 2));
        gst::Buffer::from_mut_slice(data)
    };
    let (recorder, events) = start_simulated(plan);
    let zero = recorder.zero();
    let (video, audio) = (recorder.video(), recorder.audio(0).unwrap());
    let per_packet = (PACKET_NS * u64::from(AUDIO_RATE) / 1_000_000_000) as usize;
    let (frames, packets) = (FLASH_SECONDS * 60, FLASH_SECONDS * 1_000_000_000 / PACKET_NS);
    // The source's first frame comes 83 ms after the recording's zero, as a device's does (the
    // ezcap's on Linux: 75 ms); the sound starts at zero.
    let (mut frame_index, mut packet) = (5u64, 0u64);
    while frame_index < frames || packet < packets {
        let next_frame = (frame_index < frames).then_some(frame_index * 1_000_000_000 / 60);
        let next_packet = (packet < packets).then_some(packet * PACKET_NS);
        let next = next_frame.into_iter().chain(next_packet).min().unwrap();
        let at = zero + Duration::from_nanos(next);
        if Some(next) == next_frame {
            video.push(frame((30..33).contains(&(frame_index % 60))), at);
            frame_index += 1;
        } else {
            let mut samples = Vec::with_capacity(per_packet * 2);
            for i in 0..per_packet {
                let t = (packet as usize * per_packet + i) as f64 / f64::from(AUDIO_RATE);
                let s = if (t + 0.5) % 1.0 < BEEP_SECONDS && t >= 0.5 {
                    0.5 * (2.0 * std::f64::consts::PI * BEEP_HZ * t).sin()
                } else {
                    0.0
                };
                samples.extend([s as f32, s as f32]);
            }
            audio.push(&samples, next);
            packet += 1;
        }
    }
    recorder.stop();
    finished(&events, LIMIT);
    drop(recorder);
}

/// Onsets found in one stream: their running times, and whether the stream is loud now.
type Onsets = Arc<Mutex<(Vec<u64>, bool)>>;

/// Collects into the returned list the running time (as a player presents it, edit lists
/// applied) of each buffer of appsink `name` where `loud` first finds a loud sample after a quiet
/// buffer; `rate` turns the sample's index into time (none: the buffer's start).
fn onsets(pipeline: &gst::Pipeline, name: &str, loud: fn(&[u8]) -> Option<usize>, rate: Option<u64>) -> Onsets {
    let found = Onsets::default();
    let sink = pipeline.by_name(name).unwrap().downcast::<gst_app::AppSink>().unwrap();
    let state = found.clone();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let buffer = sample.buffer().unwrap();
                let segment = sample.segment().unwrap().downcast_ref::<gst::ClockTime>().unwrap();
                let Some(running) = segment.to_running_time(buffer.pts().unwrap()) else {
                    return Ok(gst::FlowSuccess::Ok);
                };
                let map = buffer.map_readable().unwrap();
                let mut state = state.lock().unwrap();
                match loud(map.as_slice()) {
                    Some(index) if !state.1 => {
                        let into = rate.map_or(0, |rate| index as u64 * 1_000_000_000 / rate);
                        state.0.push(running.nseconds() + into);
                        state.1 = true;
                    }
                    None => state.1 = false,
                    _ => {}
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    found
}

/// Each flash's first frame and each beep's first loud sample in `path`'s video and first audio
/// track (the mix), as running times.
fn flash_and_beep_onsets(path: &Path) -> (Vec<u64>, Vec<u64>) {
    gst::init().unwrap();
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d \
         d.video_0 ! queue ! h264parse ! avdec_h264 ! videoconvert ! video/x-raw,format=GRAY8 ! \
         appsink name=video sync=false \
         d.audio_0 ! queue ! aacparse ! avdec_aac ! audioconvert ! \
         audio/x-raw,format=F32LE,channels=1 ! appsink name=audio sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let video = onsets(&pipeline, "video", |luma| (luma[0] > 128).then_some(0), None);
    let audio = onsets(
        &pipeline,
        "audio",
        |bytes| {
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .position(|b| f32::from_le_bytes(*b).abs() > 0.1)
        },
        Some(u64::from(AUDIO_RATE)),
    );
    pipeline.set_state(gst::State::Playing).unwrap();
    let message = pipeline
        .bus()
        .unwrap()
        .timed_pop_filtered(
            gst::ClockTime::from_seconds(LIMIT.as_secs()),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .expect("the read-back ends");
    if let gst::MessageView::Error(e) = message.view() {
        panic!("read-back of {}: {} {:?}", path.display(), e.error(), e.debug());
    }
    pipeline.set_state(gst::State::Null).unwrap();
    let take = |found: Onsets| found.lock().unwrap().0.clone();
    (take(video), take(audio))
}

/// Each flash and beep within ±2 ms of its half second (SC-003).
fn assert_in_step(path: &Path) {
    let (flashes, beeps) = flash_and_beep_onsets(path);
    assert_eq!(flashes.len() as u64, FLASH_SECONDS, "flashes {flashes:?}");
    assert_eq!(beeps.len() as u64, FLASH_SECONDS, "beeps {beeps:?}");
    let ms = |ns: u64, second: usize| (ns as f64 - (second as f64 + 0.5) * 1e9) / 1e6;
    for (second, (flash, beep)) in flashes.iter().zip(&beeps).enumerate() {
        let (flash, beep) = (ms(*flash, second), ms(*beep, second));
        println!(
            "{}: second {second}: flash {flash:+.2} ms, beep {beep:+.2} ms",
            path.display()
        );
        assert!(
            flash.abs() <= 2.0 && beep.abs() <= 2.0,
            "{}: second {second}: flash {flash:+.1} ms, beep {beep:+.1} ms",
            path.display()
        );
    }
}

/// The recording (fragmented, as a killed one stays) and its plain copy both start every track at
/// the recording's zero: no AAC priming, no B-frames' composition offset (task T032a).
fn flash_and_beep_in_step(encoder: Encoder) {
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 60, &[("Beep", 1.0)]);
    plan.encoder = encoder;
    let path = plan.output.file().unwrap().to_path_buf();
    record_flash_and_beep(plan);
    let fragmented = dir.path().join("fragmented.mp4");
    std::fs::copy(&path, &fragmented).unwrap();
    assert_in_step(&fragmented);
    copy(&path).unwrap();
    assert_in_step(&path);
}

#[test]
fn a_flash_and_a_beep_pushed_together_stay_together() {
    flash_and_beep_in_step(software("x264enc"));
}

#[test]
#[ignore = "needs an NVIDIA GPU"]
fn a_flash_and_a_beep_pushed_together_stay_together_with_nvenc() {
    flash_and_beep_in_step(Encoder::new(Codec::H264, "nvh264enc", Vendor::Nvidia));
}

/// Starts a recording of `plan`, pushes `frame()` for 10 frames, asks a still, pushes 10 more and
/// returns the still; then a still asked after the end gives none.
fn still_of(plan: Plan, frame: &dyn Fn() -> gst::Buffer) -> Option<capture::Still> {
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let fps = plan.fps;
    let recorder = Recorder::start(plan, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    let input = recorder.video();
    let (still_sender, still) = mpsc::channel();
    for n in 0..20u64 {
        if n == 10 {
            let still_sender = still_sender.clone();
            recorder.still(move |still| {
                let _ = still_sender.send(still);
            });
        }
        let at = recorder.zero() + Duration::from_nanos(n * 1_000_000_000 / u64::from(fps));
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        input.push(frame(), at);
    }
    let got = still.recv_timeout(Duration::from_secs(5)).expect("an answer");
    recorder.stop();
    finished(&events, Duration::from_secs(10));
    // Nothing goes into the encoder any more: none, after the wait.
    let (late_sender, late) = mpsc::channel();
    recorder.still(move |still| {
        let _ = late_sender.send(still);
    });
    let late = late
        .recv_timeout(Duration::from_secs(5))
        .expect("an answer after the wait");
    assert!(late.is_none(), "a still after the end");
    got
}

/// The RGB pixel at `(x, y)`.
fn pixel(still: &capture::Still, x: u32, y: u32) -> [u8; 3] {
    let at = (y as usize * still.width as usize + x as usize) * 3;
    [still.rgb[at], still.rgb[at + 1], still.rgb[at + 2]]
}

fn near(got: [u8; 3], want: u8) -> bool {
    got.iter().all(|c| c.abs_diff(want) <= 4)
}

#[test]
fn a_still_is_the_frame_going_into_the_encoder_in_srgb() {
    // FR-036, research R18: a full-range card's black and white, at the recording's size.
    gst::init().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 360, 30, &[]);
    plan.input_range = capture::Range::Full;
    let (width, height) = (plan.width as usize, plan.height as usize);
    let mut frame = vec![0u8; width * height * 3 / 2];
    frame[width * height / 2..width * height].fill(255);
    frame[width * height..].fill(128);
    let still = still_of(plan, &|| gst::Buffer::from_slice(frame.clone())).expect("a still");
    assert_eq!((still.width, still.height), (640, 360));
    assert_eq!(still.rgb.len(), 640 * 360 * 3);
    assert!(near(pixel(&still, 10, 10), 0), "{:?}", pixel(&still, 10, 10));
    assert!(near(pixel(&still, 10, 350), 255), "{:?}", pixel(&still, 10, 350));
}

/// A pure green picture as a device that declares `matrix` sends it, 1080p NV12 in limited range;
/// its color in the still of `plan`.
fn green_through(mut plan: Plan, matrix: capture::Matrix) -> [u8; 3] {
    gst::init().unwrap();
    plan.input_size = Some((1920, 1080));
    plan.input_range = capture::Range::Limited;
    plan.input_matrix = Some(matrix);
    let [y, u, v] = match matrix {
        capture::Matrix::Bt601 => [145, 54, 34],
        capture::Matrix::Bt709 => [173, 42, 26],
    };
    let mut frame = vec![y; 1920 * 1080];
    frame.extend([u, v].repeat(1920 * 1080 / 4));
    let still = still_of(plan, &|| gst::Buffer::from_slice(frame.clone())).expect("a still");
    pixel(&still, still.width / 2, still.height / 2)
}

#[test]
fn the_input_is_read_in_the_matrix_its_device_declares() {
    // FR-027: the C920 declares BT.601 at 1080p; the output is BT.709 from 720p up, BT.601 below.
    // 8-bit rounding twice: within 6 (read in the wrong matrix, the green is 211).
    for height in [720, 360] {
        for matrix in [capture::Matrix::Bt601, capture::Matrix::Bt709] {
            let Some((plan, _received)) = stream_plan(height, 30, &[]) else {
                return;
            };
            let [r, g, b] = green_through(plan, matrix);
            assert!(r <= 6 && g >= 249 && b <= 6, "{matrix:?} to {height}p: {r} {g} {b}");
        }
    }
}

/// The Y, U and V in the middle of every decoded frame of `path`.
fn middles(path: &Path) -> Vec<[u8; 3]> {
    let (_, (width, height)) = video_frames(path);
    let middle = (width as usize / 2, height as usize / 2);
    colors_at(path, &[middle]).into_iter().map(|colors| colors[0]).collect()
}

/// The Y, U and V at each of `points` in every decoded frame of `path`.
fn colors_at(path: &Path, points: &[(usize, usize)]) -> Vec<Vec<[u8; 3]>> {
    use gst_video::prelude::*;
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.video_0 ! h264parse ! avdec_h264 ! \
         video/x-raw,format=I420 ! appsink name=out sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let mut colors = Vec::new();
    while let Ok(sample) = sink.pull_sample() {
        let info = gst_video::VideoInfo::from_caps(sample.caps().unwrap()).unwrap();
        let frame = gst_video::VideoFrameRef::from_buffer_ref_readable(sample.buffer().unwrap(), &info).unwrap();
        let at = |plane: u32, x: usize, y: usize| {
            let stride = frame.plane_stride()[plane as usize] as usize;
            frame.plane_data(plane).unwrap()[y * stride + x]
        };
        let color = |&(x, y): &(usize, usize)| [at(0, x, y), at(1, x / 2, y / 2), at(2, x / 2, y / 2)];
        colors.push(points.iter().map(color).collect());
    }
    pipeline.set_state(gst::State::Null).unwrap();
    colors
}

/// What a recording of one flat picture holds: every frame's color, its time and whether it is a
/// key frame, and the video's sample descriptions.
struct Flat {
    middles: Vec<[u8; 3]>,
    frames: Vec<(u64, bool)>,
    descriptions: u32,
}

/// 90 frames of a flat NV12 1080p picture (BT.709's green), read in `first` and, from frame 45 on,
/// in `then`; recorded by `encoder` at `height`, on simulated time.
fn flat_read_in(
    encoder: &Encoder,
    height: u32,
    range: capture::Range,
    first: capture::Matrix,
    then: Option<capture::Matrix>,
) -> Flat {
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), height, 30, &[]);
    plan.input_size = Some((1920, 1080));
    plan.input_range = range;
    plan.input_matrix = Some(first);
    plan.encoder = encoder.clone();
    let path = plan.output.file().unwrap().to_path_buf();
    let mut picture = vec![173; 1920 * 1080];
    picture.extend([42, 26].repeat(1920 * 1080 / 4));
    let picture = gst::Buffer::from_slice(picture);
    let (recorder, events) = start_simulated(plan);
    let input = recorder.video();
    for n in 0..90u64 {
        if let (45, Some(then)) = (n, then) {
            recorder.set_input_color(Some(then), range);
        }
        input.push(
            picture.clone(),
            recorder.zero() + Duration::from_nanos(n * 1_000_000_000 / 30),
        );
    }
    recorder.stop();
    finished(&events, LIMIT);
    copy(&path).unwrap();
    drop(recorder);
    Flat {
        middles: middles(&path),
        frames: video_frames(&path).0,
        descriptions: video_sample_descriptions(&path),
    }
}

/// A matrix changed during a recording changes the picture from the next frame on, into what a
/// recording made in it from the start holds, and leaves the encoder running: the frames, their
/// times and the key frames are those of a recording with no change.
fn the_matrix_changes_while_recording(encoder: Encoder) {
    use capture::{Matrix, Range};
    gst::init().unwrap();
    if gst::ElementFactory::find(&encoder.element).is_none() {
        return;
    }
    let same = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
    // The input's own size, and scaled down to a size whose matrix is the other one.
    for (height, range) in [(1080, Range::Limited), (1080, Range::Full), (360, Range::Limited)] {
        let whole = |matrix| flat_read_in(&encoder, height, range, matrix, None);
        let (bt601, bt709) = (whole(Matrix::Bt601), whole(Matrix::Bt709));
        assert!(
            !same(bt601.middles[60], bt709.middles[60]),
            "the matrices look the same"
        );
        for (first, then) in [(Matrix::Bt601, Matrix::Bt709), (Matrix::Bt709, Matrix::Bt601)] {
            let (before, after) = match first {
                Matrix::Bt601 => (&bt601, &bt709),
                Matrix::Bt709 => (&bt709, &bt601),
            };
            let case = format!("{} {height}p {range:?} {first:?} to {then:?}", encoder.element);
            let got = flat_read_in(&encoder, height, range, first, Some(then));
            // GStreamer 1.24 (Ubuntu 24.04) writes `openh264enc`'s file with all 90 frames and a duration one
            // frame short, so its reader leaves the last one out, with a change or without.
            assert_eq!(got.middles.len(), before.middles.len(), "{case}");
            assert!(got.middles.len() >= 89, "{case}: {} frames", got.middles.len());
            for (n, middle) in got.middles.iter().enumerate() {
                let want = if n < 45 { before } else { after }.middles[n];
                assert!(same(*middle, want), "{case}: frame {n} is {middle:?}, not {want:?}");
            }
            let times = |flat: &Flat| flat.frames.iter().map(|(time, _)| *time).collect::<Vec<_>>();
            assert_eq!(times(&got), times(before), "{case}");
            // x264 takes the new color for a new scene and may start it with a key frame: that its
            // caps do not change is `the_encoder_sees_no_new_caps_when_the_matrix_changes`'s.
            if encoder.element != "x264enc" {
                assert_eq!(got.frames, before.frames, "{case}: the encoder restarted");
            }
            assert_eq!(got.descriptions, 1, "{case}");
        }
    }
}

/// Color bars at 75 %, as RGB (as the capture crate's tests).
const BARS: [[u8; 3]; 8] = [
    [191, 191, 191],
    [191, 191, 0],
    [0, 191, 191],
    [0, 191, 0],
    [191, 0, 191],
    [191, 0, 0],
    [0, 0, 191],
    [16, 16, 16],
];

/// The weights of red and blue in `matrix`'s luma, by the standards.
fn weights(matrix: capture::Matrix) -> (f64, f64) {
    match matrix {
        capture::Matrix::Bt601 => (0.299, 0.114),
        capture::Matrix::Bt709 => (0.2126, 0.0722),
    }
}

/// `rgb` in `matrix`, limited range.
fn to_yuv(rgb: [u8; 3], matrix: capture::Matrix) -> [u8; 3] {
    let (kr, kb) = weights(matrix);
    let [r, g, b] = rgb.map(|v| f64::from(v) / 255.0);
    let y = kr * r + (1.0 - kr - kb) * g + kb * b;
    let (u, v) = ((b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr)));
    [16.0 + 219.0 * y, 128.0 + 224.0 * u, 128.0 + 224.0 * v].map(|v| v.round() as u8)
}

/// `yuv` of `matrix`, limited range, as RGB.
fn to_rgb([y, u, v]: [u8; 3], matrix: capture::Matrix) -> [u8; 3] {
    let (kr, kb) = weights(matrix);
    let y = (f64::from(y) - 16.0) / 219.0;
    let [u, v] = [u, v].map(|c| (f64::from(c) - 128.0) / 224.0);
    let (r, b) = (y + 2.0 * (1.0 - kr) * v, y + 2.0 * (1.0 - kb) * u);
    let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
    [r, g, b].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// How far the furthest bar of frame `n` of the 720p H.264 in `path` is from its true color, read in
/// BT.709, the matrix a 720p output is made in.
fn bars_off_by(path: &Path, n: usize) -> u8 {
    let points = BARS
        .iter()
        .enumerate()
        .map(|(bar, _)| (160 * bar + 80, 360))
        .collect::<Vec<_>>();
    let frames = colors_at(path, &points);
    let bars = frames[n].iter().map(|yuv| to_rgb(*yuv, capture::Matrix::Bt709));
    bars.zip(BARS)
        .flat_map(|(got, want)| {
            got.into_iter()
                .zip(want)
                .map(|(a, b)| a.abs_diff(b))
                .collect::<Vec<_>>()
        })
        .max()
        .unwrap()
}

/// Compatibility SC-006, recording and live: a card whose declared standard is wrong gives the bars
/// their true colors from the moment the right one is chosen, in a file and in a live's stream.
#[test]
fn the_right_standard_gives_the_bars_their_true_colors_in_a_file_and_a_live() {
    use capture::{Matrix, Range};
    gst::init().unwrap();
    for (painted, declared) in [(Matrix::Bt601, Matrix::Bt709), (Matrix::Bt709, Matrix::Bt601)] {
        let bars = BARS.map(|bar| to_yuv(bar, painted));
        let mut picture = (0..1280).map(|x| bars[x / 160][0]).collect::<Vec<_>>().repeat(720);
        picture.extend(
            (0..1280)
                .map(|x| bars[x / 160][1 + x % 2])
                .collect::<Vec<_>>()
                .repeat(360),
        );
        let picture = gst::Buffer::from_slice(picture);
        let dir = tempfile::tempdir().unwrap();
        for live in [false, true] {
            let (mut plan, received) = if live {
                let Some((plan, received)) = stream_plan(720, 30, &[]) else {
                    continue;
                };
                (plan, Some(received))
            } else {
                (plan(dir.path(), 720, 30, &[]), None)
            };
            plan.input_range = Range::Limited;
            plan.input_matrix = Some(declared);
            let path = match &plan.output {
                Output::File(path) => path.clone(),
                Output::Stream { .. } => dir.path().join("live.mp4"),
            };
            let (recorder, events) = start_simulated(plan);
            let input = recorder.video();
            for n in 0..60u64 {
                if n == 30 {
                    recorder.set_input_color(Some(painted), Range::Limited);
                }
                input.push(
                    picture.clone(),
                    recorder.zero() + Duration::from_nanos(n * 1_000_000_000 / 30),
                );
            }
            recorder.stop();
            finished(&events, LIMIT);
            match &received {
                Some(received) => std::fs::write(&path, joined(received)).unwrap(),
                None => copy(&path).unwrap(),
            }
            drop(recorder);
            let case = format!("{painted:?} declared {declared:?}, live: {live}");
            let (before, after) = (bars_off_by(&path, 20), bars_off_by(&path, 50));
            assert!(before > 15, "{case}: the matrices look the same, {before}");
            assert!(after <= 3, "{case}: off by {after}");
        }
    }
}

#[test]
fn the_matrix_changes_while_recording_with_x264() {
    the_matrix_changes_while_recording(software("x264enc"));
}

#[test]
fn the_matrix_changes_while_recording_with_openh264() {
    the_matrix_changes_while_recording(software("openh264enc"));
}

#[test]
#[ignore = "needs an NVIDIA GPU"]
fn the_matrix_changes_while_recording_with_nvenc() {
    the_matrix_changes_while_recording(Encoder::new(Codec::H264, "nvh264enc", Vendor::Nvidia));
}

#[test]
#[ignore = "needs an AMD GPU"]
fn the_matrix_changes_while_recording_with_amf() {
    the_matrix_changes_while_recording(Encoder::new(Codec::H264, "amfh264enc", Vendor::Amd));
}

#[test]
fn a_still_of_a_live_has_the_lives_size() {
    // Direct link FR-036: a 1080p source sent at 360p gives a 360p still.
    gst::init().unwrap();
    let Some((mut plan, _received)) = stream_plan(360, 30, &[]) else {
        return;
    };
    plan.input_size = Some((1920, 1080));
    plan.input_range = capture::Range::Full;
    let luma = 1920 * 1080;
    let mut frame = vec![0u8; luma * 3 / 2];
    frame[luma / 2..luma].fill(255);
    frame[luma..].fill(128);
    let still = still_of(plan, &|| gst::Buffer::from_slice(frame.clone())).expect("a still");
    assert_eq!((still.width, still.height), (640, 360));
    assert!(near(pixel(&still, 320, 10), 0), "{:?}", pixel(&still, 320, 10));
    assert!(near(pixel(&still, 320, 350), 255), "{:?}", pixel(&still, 320, 350));
}

/// A still of white D3D12 frames recorded by `encoder` is white and whole; nothing without the
/// encoder or the D3D12 elements.
fn a_still_of_d3d12_frames_is_downloaded(encoder: &'static str, vendor: Vendor) {
    gst::init().unwrap();
    if gst::ElementFactory::find(encoder).is_none() || gst::ElementFactory::find("d3d12upload").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut plan = plan(dir.path(), 720, 30, &[]);
    plan.input_memory = InputMemory::D3d12;
    plan.input_range = capture::Range::Limited;
    plan.encoder = Encoder::new(Codec::H264, encoder, vendor);
    let frames = Pulled::new(&format!(
        "videotestsrc pattern=white ! video/x-raw,format=BGRA,width=1280,height=720,framerate=30/1 ! \
         d3d12upload ! d3d12convert ! {}",
        capture::screen::output_caps(1280, 720)
    ));
    let still = still_of(plan, &|| frames.pull()).expect("a still");
    assert_eq!((still.width, still.height), (1280, 720));
    assert!(near(pixel(&still, 640, 360), 255), "{:?}", pixel(&still, 640, 360));
}

#[test]
#[ignore = "needs an NVIDIA GPU"]
fn a_still_of_d3d12_frames_going_straight_into_nvenc_is_downloaded() {
    a_still_of_d3d12_frames_is_downloaded("nvh264enc", Vendor::Nvidia);
}

#[test]
fn a_still_of_frames_copied_to_d3d11_for_amds_encoder_is_downloaded() {
    a_still_of_d3d12_frames_is_downloaded("amfh264enc", Vendor::Amd);
}

/// The bytes a stream gave: each `on_bytes` call's arrival and bytes.
type Received = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;

/// [`plan`] as the live makes it (live task T015): a stream, the mix only at 128 kb/s, the
/// low-delay settings; and what the stream gives. `None` without `isofmp4mux` (gst-plugins-rs,
/// not packaged on the CI's Ubuntu): the test is skipped, as `openh264enc`'s.
fn stream_plan(height: u32, fps: u32, sources: &[(&str, f32)]) -> Option<(Plan, Received)> {
    gst::init().unwrap();
    gst::ElementFactory::find("isofmp4mux")?;
    let received = Received::default();
    let sink = received.clone();
    let mut plan = plan(Path::new("unused"), height, fps, sources);
    plan.output = Output::Stream {
        on_bytes: Arc::new(move |bytes: &[u8]| sink.lock().unwrap().push((Instant::now(), bytes.to_vec()))),
    };
    plan.tracks = Tracks::MixOnly;
    plan.audio_kbps = LIVE_AUDIO_KBPS;
    plan.live = true;
    Some((plan, received))
}

/// Every byte the stream gave, in order.
fn joined(received: &Received) -> Vec<u8> {
    received.lock().unwrap().iter().flat_map(|(_, b)| b.clone()).collect()
}

/// The handler types (`vide`, `soun`) of the tracks in the `moov` at `at`.
fn handlers(data: &[u8], at: usize) -> Vec<String> {
    let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let moov = &data[at..at + size];
    moov.windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"hdlr")
        .map(|(p, _)| String::from_utf8_lossy(&moov[p + 12..p + 16]).into_owned())
        .filter(|h| h == "vide" || h == "soun")
        .collect()
}

/// The video's frames in `path` (each one's time and whether it is a key frame) and its size.
fn video_frames(path: &Path) -> (Vec<(u64, bool)>, (i32, i32)) {
    gst::init().unwrap();
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.video_0 ! h264parse ! appsink name=out sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let (mut frames, mut size) = (Vec::new(), (0, 0));
    while let Ok(sample) = sink.pull_sample() {
        let structure = sample.caps().unwrap().structure(0).unwrap();
        size = (structure.get("width").unwrap(), structure.get("height").unwrap());
        let buffer = sample.buffer().unwrap();
        frames.push((
            buffer.pts().unwrap().nseconds(),
            !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT),
        ));
    }
    pipeline.set_state(gst::State::Null).unwrap();
    (frames, size)
}

/// The first decoded frame of `path` in gray: its width and its pixels.
fn first_gray_frame(path: &Path) -> (usize, Vec<u8>) {
    gst::init().unwrap();
    let pipeline = gst::parse::launch(&format!(
        "filesrc location=\"{}\" ! qtdemux name=d d.video_0 ! h264parse ! avdec_h264 ! videoconvert ! \
         video/x-raw,format=GRAY8 ! appsink name=out sync=false",
        path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    let sink = pipeline.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    pipeline.set_state(gst::State::Playing).unwrap();
    let sample = sink.pull_sample().unwrap();
    let info = gst_video::VideoInfo::from_caps(sample.caps().unwrap()).unwrap();
    let map = sample.buffer().unwrap().map_readable().unwrap();
    let stride = info.stride()[0] as usize;
    let (width, height) = (info.width() as usize, info.height() as usize);
    let pixels = (0..height)
        .flat_map(|y| map[y * stride..y * stride + width].to_vec())
        .collect();
    drop(map);
    pipeline.set_state(gst::State::Null).unwrap();
    (width, pixels)
}

#[test]
fn a_live_stream_of_a_4_3_input_at_1080p() {
    // A 960 × 720 input (4:3) streamed at 1920 × 1080: scaled with black side borders (live
    // research R10); two sources in one mixed track.
    const SECONDS: u64 = 4;
    gst::init().unwrap();
    let Some((mut plan, received)) = stream_plan(1080, 30, &[("System", 1.0), ("Card", 0.8)]) else {
        return;
    };
    plan.input_size = Some((960, 720));
    let (width, height) = (960usize, 720usize);
    let mut white = vec![255u8; width * height];
    white.extend(std::iter::repeat_n(128u8, width * height / 2));
    let (sender, events) = mpsc::channel();
    let sender = Mutex::new(sender);
    let recorder = Recorder::start(plan, move |event| {
        let _ = sender.lock().unwrap().send(event);
    })
    .unwrap();
    let zero = recorder.zero();
    let (video, audio) = (
        recorder.video(),
        [recorder.audio(0).unwrap(), recorder.audio(1).unwrap()],
    );
    let (frames, packets) = (SECONDS * 30, SECONDS * 1_000_000_000 / PACKET_NS);
    let (mut frame, mut packet) = (0u64, 0u64);
    while frame < frames || packet < packets {
        let next_frame = (frame < frames).then_some(frame * 1_000_000_000 / 30);
        let next_packet = (packet < packets).then_some(packet * PACKET_NS);
        let next = next_frame.into_iter().chain(next_packet).min().unwrap();
        let at = zero + Duration::from_nanos(next);
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        if Some(next) == next_frame {
            video.push(gst::Buffer::from_slice(white.clone()), at);
            frame += 1;
        } else {
            for source in &audio {
                source.push(&tone(next), next);
            }
            packet += 1;
        }
    }
    recorder.stop();
    let took = finished(&events, Duration::from_secs(1));
    let stats = recorder.stats();
    drop(recorder);
    let data = joined(&received);
    println!("Finished {} ms after stop; {stats:?}", took.as_millis());
    assert_eq!(stats.size, data.len() as u64);

    // The init segment first, with one video and one audio track.
    let top = boxes(&data);
    let kinds: Vec<&str> = top.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(&kinds[..2], ["ftyp", "moov"], "{kinds:?}");
    assert_eq!(handlers(&data, top[1].0), ["vide", "soun"]);
    assert!(
        kinds[2..].iter().all(|k| ["styp", "moof", "mdat", "prft"].contains(k)),
        "{kinds:?}"
    );

    // A chunk about every 100 ms, as the bytes came.
    let arrivals: Vec<Instant> = {
        let received = received.lock().unwrap();
        let mut ends = Vec::new();
        let mut end = 0usize;
        for (at, bytes) in received.iter() {
            end += bytes.len();
            ends.push((end, *at));
        }
        top.iter()
            .filter(|(_, k)| k == "moof")
            .map(|(offset, _)| ends.iter().find(|(end, _)| end > offset).unwrap().1)
            .collect()
    };
    let expected = SECONDS as usize * 10;
    assert!(
        (expected - 3..=expected + 3).contains(&arrivals.len()),
        "{} chunks in {SECONDS} s",
        arrivals.len()
    );
    let mut gaps: Vec<u128> = arrivals.windows(2).map(|w| (w[1] - w[0]).as_millis()).collect();
    gaps.sort_unstable();
    let (median, longest) = (gaps[gaps.len() / 2], *gaps.last().unwrap());
    println!("chunk gaps: median {median} ms, longest {longest} ms");
    assert!((70..=130).contains(&median), "median gap {median} ms");
    assert!(longest <= 400, "longest gap {longest} ms");

    // Read back: the tracks, a key frame at least every second, the size, the borders.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.mp4");
    std::fs::write(&path, &data).unwrap();
    let tracks = read_back(&path);
    assert_eq!(
        kinds_and_titles(&tracks),
        [("video/x-h264".to_string(), None), ("audio/mpeg".to_string(), None)]
    );
    assert_ends_near(&tracks, SECONDS as f64);
    assert!(tracks[1].rms() > 0.1, "the mix is heard");
    let (frames, size) = video_frames(&path);
    assert_eq!(size, (1920, 1080));
    // A picture that waits over 250 ms is left out of a live and counted: on a busy PC, the first ones while the
    // encoder starts.
    assert_eq!(frames.len() as u64 + stats.encoder.lost, SECONDS * 30);
    assert!(stats.encoder.lost <= 30, "{stats:?}");
    let keys: Vec<u64> = frames.iter().filter(|(_, key)| *key).map(|(pts, _)| *pts).collect();
    assert_eq!(keys.first(), Some(&frames[0].0), "the stream starts on a key frame");
    let mut times = keys.clone();
    times.push(frames.last().unwrap().0);
    assert!(
        times.windows(2).all(|w| w[1] - w[0] <= 1_000_000_000 + 2 * MS),
        "key frames {keys:?}"
    );
    // 960 × 720 into 1920 × 1080: 1440 wide, 240 black on each side.
    let (width, gray) = first_gray_frame(&path);
    let at = |x: usize, y: usize| gray[y * width + x];
    for y in [100, 540, 1000] {
        for x in [10, 200, 1710, 1910] {
            assert!(at(x, y) < 20, "border at ({x}, {y}): {}", at(x, y));
        }
        for x in [260, 960, 1660] {
            assert!(at(x, y) > 235, "picture at ({x}, {y}): {}", at(x, y));
        }
    }
}

#[test]
fn a_flash_and_a_beep_stay_together_in_a_live_stream() {
    let Some((plan, received)) = stream_plan(720, 60, &[("Beep", 1.0)]) else {
        return;
    };
    record_flash_and_beep(plan);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.mp4");
    std::fs::write(&path, joined(&received)).unwrap();
    assert_in_step(&path);
}

#[test]
#[ignore = "writes crates/live/tests/data/stream-x264.mp4"]
fn write_the_live_test_stream() {
    // 10 s of the live's output, 640 × 360 at 30 fps, for the chunker, HLS and server tests.
    let (mut plan, received) = stream_plan(360, 30, &[("System", 1.0)]).expect("isofmp4mux");
    plan.bitrate_kbps = 400;
    let (recorder, events) = record(plan, 10.0);
    recorder.stop();
    finished(&events, Duration::from_secs(1));
    drop(recorder);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../live/tests/data/stream-x264.mp4");
    std::fs::write(&path, joined(&received)).unwrap();
}
