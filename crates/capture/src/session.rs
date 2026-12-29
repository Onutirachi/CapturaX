//! The capture pipeline of one open device (research R4), ported from the stack spike's
//! `capture/src/video.rs`: `source ! capsfilter(mode) [! decoder] [! videoconvert] ! tee !
//! appsink`, handing the device's own planes to the video thread. Other consumers (the recording)
//! add taps on the tee (recording spec, research R1).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gst::prelude::*;
use gst_video::prelude::*;

use crate::analysis::{self, ColorChoice, RangeDetector, StandardChoice};
use crate::device::Device;
use crate::frame::{self, Frame, Matrix, PixelFormat, Plane, PlanePool, Range};
use crate::mode::{Format, Mode};
use crate::monitor::{self, DEPARTED};
use crate::tap::{Tap, Taps};

/// Why a device cannot play (research R6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// Another app has it open.
    InUse,
    /// The system blocks access; on Linux the node that could not be opened.
    Blocked { node: Option<String> },
    /// The device left.
    Gone,
    /// No frame within 5 s of playing.
    NoSignal,
    /// Anything else, with GStreamer's text.
    Failed(String),
}

/// Whether the system lets the app use cameras, as `platform::camera_access()` reads it; the app
/// passes it in, this crate makes no OS calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Allowed,
    Denied,
    Unknown,
}

/// What the app tells a session about the system, for mapping its errors (research R6); this
/// crate makes no OS calls and has no platform conditions.
pub struct ErrorContext {
    /// Built for Windows (`platform::IS_WINDOWS`): Media Foundation's errors are generic.
    pub windows: bool,
    /// Reads the camera privacy switch (`platform::camera_access()`) when the device fails.
    pub access: Box<dyn Fn() -> Access + Send + Sync>,
    /// Asks the system whether another program uses the device with this id
    /// (`platform::camera_used_by_others()`); asked on Windows only, where the error does not say.
    pub used_by_others: Box<dyn Fn(&str) -> bool + Send + Sync>,
}

impl ErrorContext {
    /// No platform knowledge: the test video, and tests.
    pub fn none() -> Self {
        Self {
            windows: false,
            access: Box::new(|| Access::Unknown),
            used_by_others: Box::new(|_| false),
        }
    }
}

/// The GStreamer errors the mapping tells apart (research R6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ResourceBusy,
    ResourceOpenReadWrite,
    ResourceNotFound,
    ResourceRead,
    StreamFailed,
    Other,
}

impl ErrorCode {
    fn of(error: &gst::glib::Error) -> Self {
        if let Some(code) = error.kind::<gst::ResourceError>() {
            match code {
                gst::ResourceError::Busy => Self::ResourceBusy,
                gst::ResourceError::OpenReadWrite => Self::ResourceOpenReadWrite,
                gst::ResourceError::NotFound => Self::ResourceNotFound,
                gst::ResourceError::Read => Self::ResourceRead,
                _ => Self::Other,
            }
        } else if error.kind::<gst::StreamError>() == Some(gst::StreamError::Failed) {
            Self::StreamFailed
        } else {
            Self::Other
        }
    }
}

/// The longest an error after Playing was asked for waits on Windows for the device's removal: the
/// system reports an unplugged device a moment after its error, which read as Failed before
/// Disconnected (T044, research R6; reliability FR-006).
const REMOVED_WITHIN: Duration = Duration::from_secs(1);

/// No frame this long after Playing → [`DeviceError::NoSignal`].
pub const NO_SIGNAL_AFTER: Duration = Duration::from_secs(5);

/// No frame this long after frames flowed → [`DeviceError::NoSignal`] (hardening FR-001,
/// research R1): the signal stopped (a cable pulled, the source off).
pub const STALL_AFTER: Duration = Duration::from_secs(3);

/// How often the open worker looks at the last frame's time once frames flowed.
const STALL_CHECK: Duration = Duration::from_millis(250);

/// Maps a pipeline error to why the device cannot play (research R6). `message` is GStreamer's
/// error text, `debug` its debug text; `still_listed` whether the device is listed now; `access`
/// the camera privacy switch and `used_by_others` whether another program uses the device (both
/// Windows).
pub fn map_error(
    windows: bool,
    code: ErrorCode,
    message: &str,
    debug: &str,
    still_listed: bool,
    access: Access,
    used_by_others: impl FnOnce() -> bool,
) -> DeviceError {
    if windows {
        if access == Access::Denied {
            DeviceError::Blocked { node: None }
        } else if !still_listed {
            DeviceError::Gone
        } else if used_by_others() {
            DeviceError::InUse
        } else {
            DeviceError::Failed(message.to_string())
        }
    } else {
        match code {
            ErrorCode::ResourceBusy => DeviceError::InUse,
            ErrorCode::ResourceOpenReadWrite
                if message.contains("Permission denied") || debug.contains("Permission denied") =>
            {
                DeviceError::Blocked {
                    node: node_in(message).or_else(|| node_in(debug)),
                }
            }
            ErrorCode::ResourceNotFound => DeviceError::Gone,
            ErrorCode::ResourceRead if !still_listed => DeviceError::Gone,
            _ => DeviceError::Failed(message.to_string()),
        }
    }
}

/// The first `/dev/...` path in a text, as v4l2src writes it ("Could not open device
/// '/dev/video0' for reading and writing.").
fn node_in(text: &str) -> Option<String> {
    let start = text.find("/dev/")?;
    let node: String = text[start..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '\'' | '"' | ':' | ')' | ','))
        .collect();
    let node = node.trim_end_matches('.');
    (node.len() > "/dev/".len()).then(|| node.to_string())
}

/// A session's end, as [`SessionEvent::Error`] reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub error: DeviceError,
    /// When the device failed; the report may come later (the wait for its removal).
    pub at: Instant,
    /// Whether the session had delivered a frame by then: only such a device is tried again
    /// (reliability FR-001, FR-005).
    pub played: bool,
}

impl Failure {
    /// A failure at this moment.
    pub fn now(error: DeviceError, played: bool) -> Self {
        Self {
            error,
            at: Instant::now(),
            played,
        }
    }
}

/// What a session reports, on a GStreamer thread.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// The device accepted the format; frames follow.
    Playing {
        format: PixelFormat,
        matrix: Matrix,
    },
    /// The first frame was handed over.
    FirstFrame,
    /// The range in use changed.
    Range(Range),
    /// The matrix in use changed after [`SessionEvent::Playing`] (another color standard chosen).
    Matrix(Matrix),
    Error(Failure),
}

type FrameSink = dyn Fn(Frame) + Send + Sync;
type EventSink = dyn Fn(SessionEvent) + Send + Sync;

/// The matrix frames are read with: the chosen standard's, else the declared one, else the
/// height's (compatibility research R8).
#[derive(Debug, Clone, Copy, Default)]
struct Standard {
    choice: StandardChoice,
    /// The source's colors are RGB: a matrix in its frames is our own conversion's, and no choice
    /// changes it.
    rgb: bool,
    /// The declared matrix and the height, once the format is known.
    video: Option<(Option<Matrix>, u32)>,
}

impl Standard {
    /// None before the format is known.
    fn in_use(&self) -> Option<Matrix> {
        let (declared, height) = self.video?;
        let chosen = self.choice.matrix().filter(|_| !self.rgb);
        Some(frame::matrix_for(chosen.or(declared), height))
    }
}

/// What the streaming thread and the session share.
struct Shared {
    /// The pipeline once built, and the taps on its tee.
    taps: Arc<Taps>,
    closed: AtomicBool,
    errored: AtomicBool,
    /// An error is being mapped (the first one; later ones are only logged).
    mapping: AtomicBool,
    first_frame: AtomicBool,
    /// When the session opened: the base of [`Shared::last_frame_ms`].
    opened: Instant,
    /// Milliseconds from [`Shared::opened`] to the last frame (the watchdog, research R1).
    last_frame_ms: AtomicU64,
    detector: Mutex<RangeDetector>,
    standard: Mutex<Standard>,
    /// When the luma was last sampled for the range detector.
    sampled: Mutex<Option<Instant>>,
    session: u64,
    /// The open device's id, to check whether it is still listed when it fails; None for the
    /// test video.
    device_id: Option<String>,
    context: ErrorContext,
    /// When Playing was asked for.
    play_requested: Mutex<Option<Instant>>,
    /// The preview branch hands frames over (recording spec, research R1).
    presenting: AtomicBool,
    on_frame: Box<FrameSink>,
    on_event: Box<EventSink>,
}

impl Shared {
    fn event(&self, event: SessionEvent) {
        if !self.closed.load(Ordering::SeqCst) {
            (self.on_event)(event);
        }
    }

    /// Reports one error per session: the first one is what went wrong.
    fn fail(&self, failure: Failure) {
        if !self.errored.swap(true, Ordering::SeqCst) {
            self.event(SessionEvent::Error(failure));
        }
    }

    /// [`Shared::fail`] with a failure at this moment.
    fn fail_now(&self, error: DeviceError) {
        self.fail(Failure::now(error, self.first_frame.load(Ordering::SeqCst)));
    }
}

/// One open device (or the test video). Closes on [`Session::close`] or drop.
pub struct Session {
    shared: Arc<Shared>,
}

/// The most threads the preview's conversion takes: all of them busy would delay it.
const CONVERT_THREADS: u32 = 4;
/// The formats the video thread uploads, as GStreamer names.
const UPLOADED: [&str; 6] = ["NV12", "YUY2", "UYVY", "I420", "BGRx", "RGBA"];

/// JPEG decoders to try, best first, for a JPEG's chroma subsampling as `jpegparse` names it
/// (research R4): `nvjpegdec` rejects anything but 4:2:0, and an unknown sampling goes to the
/// decoder that takes every JPEG.
fn jpeg_decoders(sampling: Option<&str>) -> &'static [&'static str] {
    match sampling {
        Some("YCbCr-4:2:0") => &["nvjpegdec", "d3d12mjpegdec", "jpegdec"],
        Some(_) => &["d3d12mjpegdec", "jpegdec"],
        None => &["jpegdec"],
    }
}

/// How the pipeline's source is made.
enum Source {
    Device {
        device: gst::Device,
        mode: Mode,
    },
    /// An element in the device's place (tests).
    Element {
        element: gst::Element,
        mode: Mode,
    },
    /// `frames`: stop after this many (Some(0) never produces one, for the no-signal test).
    Test {
        width: u32,
        height: u32,
        fps: u32,
        frames: Option<u32>,
    },
}

impl Session {
    /// Opens a device in a mode. Returns at once: the pipeline is built and set to Playing on a
    /// short-lived worker (that can block on Windows), and the outcome arrives as events.
    /// `context` maps the device's errors (research R6).
    pub fn open(
        device: &Device,
        mode: &Mode,
        color: ColorChoice,
        session: u64,
        context: ErrorContext,
        on_frame: impl Fn(Frame) + Send + Sync + 'static,
        on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
    ) -> Self {
        let this = Self::new(
            color,
            session,
            Some(device.id.clone()),
            context,
            Box::new(on_frame),
            Box::new(on_event),
        );
        match &device.gst {
            Some(gst_device) => this.start(Source::Device {
                device: gst_device.clone(),
                mode: mode.clone(),
            }),
            None => this
                .shared
                .fail_now(DeviceError::Failed(format!("{} has no GStreamer device", device.name))),
        }
        log::info!(
            "session {session}: opening {} ({}) in {} {}",
            device.name,
            device.id,
            mode.text(),
            mode.format.name()
        );
        this
    }

    /// The test video: `videotestsrc is-live=true pattern=ball` in NV12 through the same appsink
    /// path (test_source.rs).
    pub(crate) fn open_test(
        width: u32,
        height: u32,
        fps: u32,
        frames: Option<u32>,
        session: u64,
        on_frame: Box<FrameSink>,
        on_event: Box<EventSink>,
    ) -> Self {
        let this = Self::new(
            ColorChoice::default(),
            session,
            None,
            ErrorContext::none(),
            on_frame,
            on_event,
        );
        this.start(Source::Test {
            width,
            height,
            fps,
            frames,
        });
        this
    }

    /// `element` in a device's place, through the pipeline a device in `mode` gets.
    #[doc(hidden)]
    pub fn open_element(
        element: gst::Element,
        mode: &Mode,
        color: ColorChoice,
        session: u64,
        on_frame: impl Fn(Frame) + Send + Sync + 'static,
        on_event: impl Fn(SessionEvent) + Send + Sync + 'static,
    ) -> Self {
        let this = Self::new(
            color,
            session,
            None,
            ErrorContext::none(),
            Box::new(on_frame),
            Box::new(on_event),
        );
        this.start(Source::Element {
            element,
            mode: mode.clone(),
        });
        this
    }

    fn new(
        color: ColorChoice,
        session: u64,
        device_id: Option<String>,
        context: ErrorContext,
        on_frame: Box<FrameSink>,
        on_event: Box<EventSink>,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                taps: Taps::new(session),
                closed: AtomicBool::new(false),
                errored: AtomicBool::new(false),
                mapping: AtomicBool::new(false),
                first_frame: AtomicBool::new(false),
                opened: Instant::now(),
                last_frame_ms: AtomicU64::new(0),
                detector: Mutex::new(RangeDetector::new(color.range, None)),
                standard: Mutex::new(Standard {
                    choice: color.standard,
                    ..Standard::default()
                }),
                sampled: Mutex::new(None),
                session,
                device_id,
                context,
                play_requested: Mutex::new(None),
                presenting: AtomicBool::new(true),
                on_frame,
                on_event,
            }),
        }
    }

    fn start(&self, source: Source) {
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name(format!("session-{}-open", shared.session))
            .spawn(move || {
                let started = Instant::now();
                let pipeline = match build(&source, &shared) {
                    Ok(pipeline) => pipeline,
                    Err(text) => {
                        log::error!("session {}: {text}", shared.session);
                        shared.fail_now(DeviceError::Failed(text));
                        return;
                    }
                };
                // Taps asked for before the pipeline existed join it before it plays.
                if !shared.taps.install(&pipeline, || shared.closed.load(Ordering::SeqCst)) {
                    return;
                }
                if let Ok(mut requested) = shared.play_requested.lock() {
                    *requested = Some(Instant::now());
                }
                if let Err(err) = pipeline.set_state(gst::State::Playing) {
                    log::error!("session {}: cannot play: {err}", shared.session);
                    // The bus error, posted before this returns, is being mapped (on Windows up
                    // to a second later, after the wait for the removal): it decides.
                    if !shared.mapping.load(Ordering::SeqCst) {
                        shared.fail_now(DeviceError::Failed(err.to_string()));
                    }
                }
                if shared.closed.load(Ordering::SeqCst) {
                    let _ = pipeline.set_state(gst::State::Null);
                }
                log::info!(
                    "session {}: set to Playing in {} ms",
                    shared.session,
                    started.elapsed().as_millis()
                );
                drop(pipeline);
                wait_for_signal(&shared);
            });
        if let Err(err) = spawned {
            self.shared
                .fail_now(DeviceError::Failed(format!("cannot start a thread: {err}")));
        }
    }

    /// Changes the color choice; the next frame is converted with it, without a restart (FR-010,
    /// compatibility FR-013). A change of the range or matrix in use is reported as
    /// [`SessionEvent::Range`] or [`SessionEvent::Matrix`].
    pub fn set_color(&self, choice: ColorChoice) {
        let range = {
            let Ok(mut detector) = self.shared.detector.lock() else {
                return;
            };
            let before = detector.in_use();
            detector.set_choice(choice.range);
            (detector.in_use() != before).then(|| detector.in_use())
        };
        let matrix = {
            let Ok(mut standard) = self.shared.standard.lock() else {
                return;
            };
            let before = standard.in_use();
            standard.choice = choice.standard;
            standard.in_use().filter(|matrix| Some(*matrix) != before)
        };
        log::info!(
            "session {}: color range {:?}, standard {:?}",
            self.shared.session,
            choice.range,
            choice.standard
        );
        if let Some(range) = range {
            self.shared.event(SessionEvent::Range(range));
        }
        if let Some(matrix) = matrix {
            self.shared.event(SessionEvent::Matrix(matrix));
        }
    }

    /// Adds a branch after the decoder (research R1): `queue leaky=downstream
    /// max-size-buffers=<depth> ! appsink`, whose buffers (the same `gst::Buffer`, no copy) reach
    /// `on_buffer` with their capture time on the branch's own streaming thread, so a slow
    /// consumer loses its own buffers (counted by [`Tap::dropped`]) and never slows the preview.
    /// Works before the pipeline exists and while it plays; on a closed session the tap gets
    /// nothing. Removed by dropping the [`Tap`].
    pub fn tap(&self, depth: u32, on_buffer: impl Fn(gst::Buffer, Instant) + Send + Sync + 'static) -> Tap {
        self.shared
            .taps
            .add(depth, self.shared.closed.load(Ordering::SeqCst), on_buffer)
    }

    /// Whether the preview branch hands frames over (research R1). Off, the pipeline keeps
    /// running for the taps, frames are not copied and `on_frame` is not called; the range in
    /// use is still followed.
    pub fn set_presenting(&self, presenting: bool) {
        if self.shared.presenting.swap(presenting, Ordering::SeqCst) != presenting {
            log::info!("session {}: presenting {presenting}", self.shared.session);
        }
    }

    /// The session number carried by its frames.
    pub fn id(&self) -> u64 {
        self.shared.session
    }

    /// Sets the pipeline to Null; idempotent. No event is sent after it.
    pub fn close(&self) {
        if self.shared.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let pipeline = self.shared.taps.take();
        if let Some(pipeline) = pipeline {
            let started = Instant::now();
            if let Err(err) = pipeline.set_state(gst::State::Null) {
                log::warn!("session {}: closing failed: {err}", self.shared.session);
            }
            log::info!(
                "session {}: closed in {} ms",
                self.shared.session,
                started.elapsed().as_millis()
            );
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

/// Builds the pipeline for a source; the text says what is missing.
fn build(source: &Source, shared: &Arc<Shared>) -> Result<gst::Pipeline, String> {
    let pipeline = gst::Pipeline::with_name(&format!("session-{}", shared.session));
    let (src, caps, format) = match source {
        Source::Device { device, mode } => {
            let src = device
                .create_element(Some("source"))
                .map_err(|e| format!("cannot create the device's source: {e}"))?;
            (src, mode.caps(), mode.format.clone())
        }
        Source::Element { element, mode } => (element.clone(), mode.caps(), mode.format.clone()),
        Source::Test {
            width,
            height,
            fps,
            frames,
        } => {
            let src = gst::ElementFactory::make("videotestsrc")
                .name("source")
                .property("is-live", true)
                .property_from_str("pattern", "ball")
                .property("num-buffers", frames.map_or(-1, to_i32))
                .build()
                .map_err(|_| "the GStreamer element videotestsrc is missing".to_string())?;
            let caps = gst_video::VideoCapsBuilder::new()
                .format(gst_video::VideoFormat::Nv12)
                .width(to_i32(*width))
                .height(to_i32(*height))
                .framerate(gst::Fraction::new(to_i32(*fps), 1))
                .build();
            (src, caps, Format::Nv12)
        }
    };
    let filter = make("capsfilter")?;
    filter.set_property("caps", &caps);
    pipeline
        .add_many([&src, &filter])
        .and_then(|()| src.link(&filter))
        .map_err(|e| format!("pipeline: {e}"))?;

    let mut chain: Vec<gst::Element> = Vec::new();
    // MJPG: the decoder goes between `jpegparse` and `videoconvert` once the sampling is known.
    let mut parser: Option<gst::Element> = None;
    let sink_formats: Vec<&str> = match &format {
        Format::Mjpg => {
            let parse = make("jpegparse")?;
            pipeline
                .add(&parse)
                .and_then(|()| filter.link(&parse))
                .map_err(|e| format!("pipeline: {e}"))?;
            parser = Some(parse);
            // Passthrough when the decoder already gives an uploaded format.
            chain.push(convert()?);
            UPLOADED.to_vec()
        }
        Format::Other(name) => {
            log::info!("session {}: {name} converted to NV12", shared.session);
            if let Ok(mut standard) = shared.standard.lock() {
                standard.rgb = is_rgb(name);
            }
            chain.push(convert()?);
            vec!["NV12"]
        }
        raw => vec![raw.name()],
    };
    // The taps' branch point (research R1); the preview's appsink stays on its thread, no queue.
    let tee = gst::ElementFactory::make("tee")
        .name("tee")
        .property("allow-not-linked", true)
        .build()
        .map_err(|_| "the GStreamer element tee is missing".to_string())?;
    let sink = appsink(&sink_formats, shared);
    let mut previous: Option<gst::Element> = parser.is_none().then(|| filter.clone());
    for element in chain.iter().chain([&tee, sink.upcast_ref()]) {
        pipeline.add(element).map_err(|e| format!("pipeline: {e}"))?;
        if let Some(previous) = &previous {
            previous.link(element).map_err(|e| format!("pipeline: {e}"))?;
        }
        previous = Some(element.clone());
    }
    if let Some(parse) = &parser {
        link_jpeg_decoder(parse, &chain[0], shared.session);
    }

    let weak = Arc::downgrade(shared);
    if let Some(bus) = pipeline.bus() {
        bus.set_sync_handler(move |_, message| {
            if let Some(shared) = weak.upgrade() {
                on_message(&shared, message);
            }
            gst::BusSyncReply::Drop
        });
    }
    Ok(pipeline)
}

/// The preview's `videoconvert`, on up to [`CONVERT_THREADS`] threads (compatibility FR-015).
fn convert() -> Result<gst::Element, String> {
    let convert = make("videoconvert")?;
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
    convert.set_property("n-threads", cores.min(CONVERT_THREADS));
    Ok(convert)
}

/// Picks the JPEG decoder when `jpegparse` announces its caps (their `sampling`), and links it
/// between the parser and `next` before the caps go on (research R4).
fn link_jpeg_decoder(parse: &gst::Element, next: &gst::Element, session: u64) {
    let Some(src) = parse.static_pad("src") else {
        return;
    };
    let parse = parse.downgrade();
    let next = next.downgrade();
    src.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |pad, info| {
        let Some(gst::PadProbeData::Event(event)) = &info.data else {
            return gst::PadProbeReturn::Ok;
        };
        let gst::EventView::Caps(caps) = event.view() else {
            return gst::PadProbeReturn::Ok;
        };
        let (Some(parse), Some(next)) = (parse.upgrade(), next.upgrade()) else {
            return gst::PadProbeReturn::Remove;
        };
        let sampling = caps.caps().structure(0).and_then(|s| s.get::<String>("sampling").ok());
        let decoder = jpeg_decoders(sampling.as_deref())
            .iter()
            .find_map(|name| gst::ElementFactory::make(name).build().ok());
        let Some(decoder) = decoder else {
            gst::element_error!(
                parse,
                gst::CoreError::MissingPlugin,
                ["no JPEG decoder for sampling {sampling:?}"]
            );
            return gst::PadProbeReturn::Remove;
        };
        let name = decoder.factory().map(|f| f.name().to_string()).unwrap_or_default();
        let linked = parse
            .parent()
            .and_then(|p| p.downcast::<gst::Bin>().ok())
            .ok_or_else(|| "no pipeline".to_string())
            .and_then(|bin| bin.add(&decoder).map_err(|e| e.to_string()))
            .and_then(|()| decoder.link(&next).map_err(|e| e.to_string()))
            .and_then(|()| decoder.sync_state_with_parent().map_err(|e| e.to_string()))
            .and_then(|()| {
                let sink = decoder.static_pad("sink").ok_or("decoder has no sink pad")?;
                pad.link(&sink).map(|_| ()).map_err(|e| e.to_string())
            });
        match linked {
            Ok(()) => log::info!(
                "session {session}: JPEG decoder {name} (sampling {})",
                sampling.as_deref().unwrap_or("unknown")
            ),
            Err(e) => gst::element_error!(
                parse,
                gst::CoreError::Negotiation,
                ["cannot link the JPEG decoder {name}: {e}"]
            ),
        }
        gst::PadProbeReturn::Remove
    });
}

fn make(name: &str) -> Result<gst::Element, String> {
    gst::ElementFactory::make(name)
        .build()
        .map_err(|_| format!("the GStreamer element {name} is missing"))
}

fn to_i32(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Waits on the open worker until the first frame, an error or the close; no frame within
/// [`NO_SIGNAL_AFTER`] → [`DeviceError::NoSignal`]. Once frames flowed, watches them until the
/// session closes or errs: none for [`STALL_AFTER`] → [`DeviceError::NoSignal`] (research R1).
fn wait_for_signal(shared: &Shared) {
    const STEP: Duration = Duration::from_millis(50);
    let deadline = Instant::now() + NO_SIGNAL_AFTER;
    let settled = || {
        shared.closed.load(Ordering::SeqCst)
            || shared.errored.load(Ordering::SeqCst)
            || shared.first_frame.load(Ordering::SeqCst)
    };
    while !settled() && Instant::now() < deadline {
        std::thread::sleep(STEP);
    }
    if !settled() {
        log::warn!(
            "session {}: no frame within {} s",
            shared.session,
            NO_SIGNAL_AFTER.as_secs()
        );
        shared.fail_now(DeviceError::NoSignal);
        return;
    }
    let ended = || shared.closed.load(Ordering::SeqCst) || shared.errored.load(Ordering::SeqCst);
    while !ended() {
        std::thread::sleep(STALL_CHECK);
        let now = shared.opened.elapsed();
        let last = Duration::from_millis(shared.last_frame_ms.load(Ordering::Relaxed));
        if stalled(now, last) && !ended() {
            log::warn!(
                "session {}: no frame for {:.1} s after frames flowed",
                shared.session,
                now.saturating_sub(last).as_secs_f64()
            );
            shared.fail_now(DeviceError::NoSignal);
            return;
        }
    }
}

/// Whether the last frame, `last` after the session opened, is [`STALL_AFTER`] old at `now`.
fn stalled(now: Duration, last: Duration) -> bool {
    now.saturating_sub(last) >= STALL_AFTER
}

/// Whether the failed device `id` is still there: a removal reported by then, or within the `wait`,
/// wins over what `listed` says. No device of its own (the test video) counts as there.
fn still_listed(id: Option<&str>, wait: bool, listed: impl FnOnce(&str) -> bool) -> bool {
    id.is_none_or(|id| !(wait && DEPARTED.wait(id, REMOVED_WITHIN)) && listed(id))
}

/// Logs every error and warning with its debug text; the first error ends the session, mapped
/// to why the device cannot play (research R6).
fn on_message(shared: &Arc<Shared>, message: &gst::Message) {
    match message.view() {
        gst::MessageView::Error(err) => {
            let debug = err.debug().map(|d| d.to_string()).unwrap_or_default();
            log::error!(
                "session {}: {} ({debug}) from {:?}",
                shared.session,
                err.error(),
                err.src().map(|s| s.path_string())
            );
            if shared.errored.load(Ordering::SeqCst)
                || shared.closed.load(Ordering::SeqCst)
                || shared.mapping.swap(true, Ordering::SeqCst)
            {
                return;
            }
            let since_playing = shared
                .play_requested
                .lock()
                .ok()
                .and_then(|requested| *requested)
                .map(|at| at.elapsed());
            let code = ErrorCode::of(&err.error());
            let message = err.error().to_string();
            // The tries count from here, not from the end of the wait (reliability research R2).
            let at = Instant::now();
            let played = shared.first_frame.load(Ordering::SeqCst);
            // On Windows a device asked to play may be leaving: its removal is waited for, on a
            // thread of its own (a close meanwhile must not wait for it).
            let wait = shared.context.windows && since_playing.is_some();
            let shared = Arc::clone(shared);
            let decide = move || {
                // Read again from the providers: the monitor's own list may lag the device leaving.
                let still_listed = still_listed(shared.device_id.as_deref(), wait, |id| {
                    // A close during the wait needs no list.
                    !shared.closed.load(Ordering::SeqCst) && monitor::listed_now().iter().any(|device| device.id == id)
                });
                if wait && shared.closed.load(Ordering::SeqCst) {
                    return;
                }
                let access = (shared.context.access)();
                let error = map_error(
                    shared.context.windows,
                    code,
                    &message,
                    &debug,
                    still_listed,
                    access,
                    || {
                        shared
                            .device_id
                            .as_ref()
                            .is_some_and(|id| (shared.context.used_by_others)(id))
                    },
                );
                log::info!(
                    "session {}: mapped to {error:?} (since playing {since_playing:?}, listed {still_listed}, access {access:?})",
                    shared.session
                );
                shared.fail(Failure { error, at, played });
            };
            if !wait {
                decide();
            } else if let Err(err) = std::thread::Builder::new().name("session-error".into()).spawn(decide) {
                log::error!("session error thread: {err}");
            }
        }
        gst::MessageView::Warning(warning) => {
            // v4l2src warns here when it judges the driver's timestamps bad (research R11).
            log::warn!(
                "session {}: {} ({})",
                shared.session,
                warning.error(),
                warning.debug().map(|d| d.to_string()).unwrap_or_default()
            );
        }
        _ => {}
    }
}

/// An appsink that never waits (`sync=false max-buffers=1 drop=true`), accepting the given raw
/// formats in system memory, that copies each frame's planes into pooled buffers.
fn appsink(formats: &[&str], shared: &Arc<Shared>) -> gst_app::AppSink {
    let caps = gst::Caps::builder("video/x-raw")
        .field("format", gst::List::new(formats.iter().copied()))
        .build();
    let sink = gst_app::AppSink::builder()
        .caps(&caps)
        .sync(false)
        .max_buffers(1)
        .drop(true)
        .build();

    // Playing: the device accepted a format and frames follow.
    if let Some(pad) = sink.static_pad("sink") {
        let weak = Arc::downgrade(shared);
        pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
            if let Some(gst::PadProbeData::Event(event)) = &info.data
                && let gst::EventView::Caps(caps) = event.view()
                && let Some(shared) = weak.upgrade()
                && let Ok(video) = gst_video::VideoInfo::from_caps(caps.caps())
                && let Some(format) = pixel_format(video.format())
            {
                let declared = matrix_of(&video);
                let matrix = shared.standard.lock().ok().and_then(|mut standard| {
                    standard.rgb |= video.is_rgb();
                    standard.video = Some((declared, video.height()));
                    standard.in_use()
                });
                let matrix = matrix.unwrap_or_else(|| frame::matrix_for(declared, video.height()));
                let range = range_of(caps.caps(), &video);
                let in_use = shared.detector.lock().ok().map(|mut detector| {
                    detector.reset(range);
                    detector.in_use()
                });
                log::info!(
                    "session {}: playing {}x{} {} {:?} declared range {:?}",
                    shared.session,
                    video.width(),
                    video.height(),
                    format.name(),
                    matrix,
                    range
                );
                shared.event(SessionEvent::Playing { format, matrix });
                // The range in use from the start; later changes follow.
                if let Some(range) = in_use {
                    shared.event(SessionEvent::Range(range));
                }
            }
            gst::PadProbeReturn::Ok
        });
    }

    let weak = Arc::downgrade(shared);
    let pool = PlanePool::new();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let shared = weak.upgrade().ok_or(gst::FlowError::Flushing)?;
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let frame = if shared.presenting.load(Ordering::SeqCst) {
                    let frame = copy_frame(sink, &sample, &pool, &shared)?;
                    if let Some(plane) = frame.planes().first() {
                        detect_range(&shared, plane.bytes.as_slice(), plane.stride, &frame);
                    }
                    Some(frame)
                } else {
                    // Not presenting: no copy, but the range in use is still followed (the
                    // recording's input range).
                    detect_range_in_place(&sample, &shared);
                    None
                };
                let since = u64::try_from(shared.opened.elapsed().as_millis()).unwrap_or(u64::MAX);
                shared.last_frame_ms.store(since, Ordering::Relaxed);
                if !shared.first_frame.swap(true, Ordering::SeqCst) {
                    shared.event(SessionEvent::FirstFrame);
                }
                if let Some(frame) = frame
                    && !shared.closed.load(Ordering::SeqCst)
                {
                    (shared.on_frame)(frame);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    sink
}

/// How often the luma is sampled for the range detector (research R5).
const SAMPLE_EVERY: Duration = Duration::from_millis(500);

/// Whether the luma is due for sampling: the detector wants samples and [`SAMPLE_EVERY`] has
/// passed (then it counts as sampled now).
fn sampling_due(shared: &Shared) -> bool {
    if !shared.detector.lock().is_ok_and(|detector| detector.wants_samples()) {
        return false;
    }
    let now = Instant::now();
    let Ok(mut sampled) = shared.sampled.lock() else {
        return false;
    };
    if sampled.is_some_and(|at| now < at + SAMPLE_EVERY) {
        return false;
    }
    *sampled = Some(now);
    true
}

/// [`detect_range`] on a sample that is not copied (the preview not presenting), mapped only
/// when due.
fn detect_range_in_place(sample: &gst::Sample, shared: &Shared) {
    if !sampling_due(shared) {
        return;
    }
    let (Some(buffer), Some(info)) = (
        sample.buffer(),
        sample.caps().and_then(|c| gst_video::VideoInfo::from_caps(c).ok()),
    ) else {
        return;
    };
    let Some(format) = pixel_format(info.format()) else {
        return;
    };
    let Ok(video) = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info) else {
        return;
    };
    let (Ok(plane), Ok(stride)) = (video.plane_data(0), usize::try_from(video.plane_stride()[0])) else {
        return;
    };
    observe_luma(
        shared,
        &analysis::sample_luma(plane, stride, video.width(), video.height(), format),
    );
}

/// Samples a frame's luma at most every [`SAMPLE_EVERY`], on the streaming thread (never on the
/// video thread, FR-015), and reports a change of the range in use; the next frame carries it.
fn detect_range(shared: &Shared, plane: &[u8], stride: usize, frame: &Frame) {
    if !sampling_due(shared) {
        return;
    }
    observe_luma(
        shared,
        &analysis::sample_luma(plane, stride, frame.width, frame.height, frame.format),
    );
}

fn observe_luma(shared: &Shared, samples: &[u8]) {
    let Ok(mut detector) = shared.detector.lock() else {
        return;
    };
    if detector.observe(samples) {
        let range = detector.in_use();
        drop(detector);
        log::info!("session {}: range in use {range:?} (inferred)", shared.session);
        shared.event(SessionEvent::Range(range));
    }
}

/// Copies a sample's planes, rows packed, into a pooled frame stamped with its capture time.
fn copy_frame(
    sink: &gst_app::AppSink,
    sample: &gst::Sample,
    pool: &PlanePool,
    shared: &Shared,
) -> Result<Frame, gst::FlowError> {
    let now = Instant::now();
    let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
    let info = sample
        .caps()
        .and_then(|c| gst_video::VideoInfo::from_caps(c).ok())
        .ok_or(gst::FlowError::NotNegotiated)?;
    let format = pixel_format(info.format()).ok_or(gst::FlowError::NotNegotiated)?;
    let video = gst_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).map_err(|_| gst::FlowError::Error)?;
    let (width, height) = (video.width(), video.height());

    let mut planes = Vec::with_capacity(3);
    for (index, (row, rows)) in format.plane_sizes(width, height).into_iter().enumerate() {
        let src = video.plane_data(index as u32).map_err(|_| gst::FlowError::Error)?;
        let stride = usize::try_from(video.plane_stride()[index]).map_err(|_| gst::FlowError::Error)?;
        let mut bytes = pool.take(row * rows);
        for (y, dst) in bytes.as_mut_slice().chunks_exact_mut(row).enumerate() {
            let start = y * stride;
            let line = src.get(start..start + row).ok_or(gst::FlowError::Error)?;
            dst.copy_from_slice(line);
        }
        planes.push(Plane { bytes, stride: row });
    }

    let captured = match (sink.clock(), buffer.pts(), sink.base_time()) {
        (Some(clock), Some(pts), Some(base)) => {
            frame::captured_at(now, clock.time().nseconds(), pts.nseconds(), base.nseconds())
        }
        _ => now,
    };
    let range = shared.detector.lock().map(|d| d.in_use()).unwrap_or(Range::Limited);
    let matrix = shared.standard.lock().ok().and_then(|standard| standard.in_use());
    Ok(Frame::new(
        width,
        height,
        format,
        planes,
        matrix.unwrap_or_else(|| frame::matrix_for(matrix_of(&info), height)),
        range,
        captured,
        Instant::now(),
        shared.session,
    ))
}

fn pixel_format(format: gst_video::VideoFormat) -> Option<PixelFormat> {
    use gst_video::VideoFormat as V;
    Some(match format {
        V::Nv12 => PixelFormat::Nv12,
        V::Yuy2 => PixelFormat::Yuy2,
        V::Uyvy => PixelFormat::Uyvy,
        V::I420 => PixelFormat::I420,
        V::Bgrx => PixelFormat::Bgrx,
        V::Rgba => PixelFormat::Rgba,
        _ => return None,
    })
}

/// Whether GStreamer's raw format `name` is an RGB one.
fn is_rgb(name: &str) -> bool {
    let format = gst_video::VideoFormat::from_string(name);
    format != gst_video::VideoFormat::Unknown && gst_video::VideoFormatInfo::from_format(format).is_rgb()
}

fn matrix_of(info: &gst_video::VideoInfo) -> Option<Matrix> {
    match info.colorimetry().matrix() {
        gst_video::VideoColorMatrix::Bt709 => Some(Matrix::Bt709),
        gst_video::VideoColorMatrix::Bt601 => Some(Matrix::Bt601),
        _ => None,
    }
}

/// The range that `caps` declare. Read from their own text first: for YUV with no matrix, as Media Foundation gives
/// a device that declares only its range, `info` has the default of all three (compatibility research R13, CAP-1).
fn range_of(caps: &gst::CapsRef, info: &gst_video::VideoInfo) -> Option<Range> {
    let declared = caps
        .structure(0)
        .and_then(|s| s.get::<&str>("colorimetry").ok())
        .and_then(|text| text.parse::<gst_video::VideoColorimetry>().ok())
        .map(|colorimetry| colorimetry.range())
        .filter(|range| *range != gst_video::VideoColorRange::Unknown);
    match declared.unwrap_or_else(|| info.colorimetry().range()) {
        gst_video::VideoColorRange::Range0_255 => Some(Range::Full),
        gst_video::VideoColorRange::Range16_235 => Some(Range::Limited),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    /// Not GStreamer's one (compatibility FR-015).
    #[test]
    fn the_preview_s_conversion_uses_up_to_four_threads() {
        gst::init().unwrap();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let threads = convert().unwrap().property::<u32>("n-threads");
        assert_eq!(threads, cores.min(4));
    }

    fn windows(code: ErrorCode, listed: bool, access: Access, used: bool) -> DeviceError {
        map_error(true, code, "Internal data stream error.", "", listed, access, || used)
    }

    fn linux(code: ErrorCode, message: &str, debug: &str, listed: bool) -> DeviceError {
        map_error(false, code, message, debug, listed, Access::Unknown, || {
            unreachable!("Linux says it in the error")
        })
    }

    #[test]
    fn a_range_declared_without_a_matrix_is_kept() {
        gst::init().unwrap();
        let range = |colorimetry: &str| {
            let caps = gst::Caps::builder("video/x-raw")
                .field("format", "NV12")
                .field("width", 1920i32)
                .field("height", 1080i32)
                .field("framerate", gst::Fraction::new(60, 1));
            let caps = if colorimetry.is_empty() {
                caps.build()
            } else {
                caps.field("colorimetry", colorimetry).build()
            };
            range_of(&caps, &gst_video::VideoInfo::from_caps(&caps).unwrap())
        };
        // Range, matrix, transfer, primaries; 0 is not declared.
        assert_eq!(range("1:0:0:0"), Some(Range::Full));
        assert_eq!(range("2:0:0:0"), Some(Range::Limited));
        assert_eq!(range("1:3:5:1"), Some(Range::Full));
        // Nothing declared: GStreamer's default, as before.
        assert_eq!(range("0:3:5:1"), None);
        assert_eq!(range(""), Some(Range::Limited));
    }

    #[test]
    fn a_stall_is_three_seconds_without_a_frame() {
        let at = |s: f64| Duration::from_secs_f64(s);
        assert!(!stalled(at(10.0), at(9.0)));
        assert!(!stalled(at(10.0), at(7.001)));
        assert!(stalled(at(10.0), at(7.0)));
        assert!(stalled(at(30.0), at(1.0)));
        // A frame stamped after the check read the clock.
        assert!(!stalled(at(10.0), at(10.1)));
    }

    #[test]
    fn jpeg_decoder_follows_the_sampling() {
        assert_eq!(jpeg_decoders(Some("YCbCr-4:2:0"))[0], "nvjpegdec");
        for sampling in [Some("YCbCr-4:2:2"), Some("YCbCr-4:4:4"), Some("GRAYSCALE"), None] {
            let decoders = jpeg_decoders(sampling);
            assert!(!decoders.contains(&"nvjpegdec"), "{sampling:?}");
            assert_eq!(decoders.last(), Some(&"jpegdec"), "{sampling:?}");
        }
    }

    #[test]
    fn windows_denied_access_is_blocked_before_anything_else() {
        let error = windows(ErrorCode::StreamFailed, false, Access::Denied, true);
        assert_eq!(error, DeviceError::Blocked { node: None });
    }

    #[test]
    fn windows_device_not_listed_is_gone() {
        for access in [Access::Allowed, Access::Unknown] {
            assert_eq!(windows(ErrorCode::StreamFailed, false, access, true), DeviceError::Gone);
        }
    }

    #[test]
    fn windows_in_use_is_what_the_system_says() {
        for code in [ErrorCode::StreamFailed, ErrorCode::Other] {
            assert_eq!(windows(code, true, Access::Allowed, true), DeviceError::InUse);
        }
    }

    #[test]
    fn windows_other_errors_fail_with_the_text() {
        let failed = DeviceError::Failed("Internal data stream error.".into());
        // A stuck card gives the same error as one in use: nobody uses it, so it failed.
        assert_eq!(windows(ErrorCode::StreamFailed, true, Access::Allowed, false), failed);
        assert_eq!(windows(ErrorCode::Other, true, Access::Allowed, false), failed);
        // Linux codes mean nothing special on Windows.
        assert_eq!(windows(ErrorCode::ResourceBusy, true, Access::Unknown, false), failed);
    }

    #[test]
    fn linux_busy_is_in_use() {
        assert_eq!(
            linux(ErrorCode::ResourceBusy, "Device is busy", "", true),
            DeviceError::InUse
        );
    }

    #[test]
    fn linux_permission_denied_is_blocked_naming_the_node() {
        let error = linux(
            ErrorCode::ResourceOpenReadWrite,
            "Could not open device '/dev/video2' for reading and writing.",
            "../sys/v4l2/v4l2_calls.c(637): gst_v4l2_open (): system error: Permission denied",
            true,
        );
        assert_eq!(
            error,
            DeviceError::Blocked {
                node: Some("/dev/video2".into())
            }
        );
        // The node from the debug text when the message lacks it.
        let error = linux(
            ErrorCode::ResourceOpenReadWrite,
            "Could not open device.",
            "Cannot open /dev/video0: Permission denied",
            true,
        );
        assert_eq!(
            error,
            DeviceError::Blocked {
                node: Some("/dev/video0".into())
            }
        );
    }

    #[test]
    fn linux_open_failure_without_permission_text_fails() {
        let error = linux(
            ErrorCode::ResourceOpenReadWrite,
            "Could not open device.",
            "No such device",
            true,
        );
        assert_eq!(error, DeviceError::Failed("Could not open device.".into()));
    }

    #[test]
    fn linux_not_found_is_gone() {
        assert_eq!(
            linux(ErrorCode::ResourceNotFound, "Cannot identify device", "", true),
            DeviceError::Gone
        );
    }

    #[test]
    fn linux_read_error_is_gone_only_when_no_longer_listed() {
        assert_eq!(
            linux(ErrorCode::ResourceRead, "Failed to read", "", false),
            DeviceError::Gone
        );
        assert_eq!(
            linux(ErrorCode::ResourceRead, "Failed to read", "", true),
            DeviceError::Failed("Failed to read".into())
        );
    }

    #[test]
    fn linux_other_errors_fail_and_ignore_access() {
        let error = map_error(false, ErrorCode::StreamFailed, "boom", "", true, Access::Denied, || {
            true
        });
        assert_eq!(error, DeviceError::Failed("boom".into()));
    }

    #[test]
    fn node_in_texts() {
        assert_eq!(node_in("device '/dev/video10' busy").as_deref(), Some("/dev/video10"));
        assert_eq!(node_in("at /dev/video3.").as_deref(), Some("/dev/video3"));
        assert_eq!(node_in("(/dev/video1)").as_deref(), Some("/dev/video1"));
        assert_eq!(node_in("no node here"), None);
        assert_eq!(node_in("just /dev/ alone"), None);
    }

    #[test]
    fn error_codes_from_gstreamer_errors() {
        let of = |e: gst::glib::Error| ErrorCode::of(&e);
        assert_eq!(
            of(gst::glib::Error::new(gst::ResourceError::Busy, "x")),
            ErrorCode::ResourceBusy
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::ResourceError::OpenReadWrite, "x")),
            ErrorCode::ResourceOpenReadWrite
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::ResourceError::NotFound, "x")),
            ErrorCode::ResourceNotFound
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::ResourceError::Read, "x")),
            ErrorCode::ResourceRead
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::StreamError::Failed, "x")),
            ErrorCode::StreamFailed
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::CoreError::StateChange, "x")),
            ErrorCode::Other
        );
        assert_eq!(
            of(gst::glib::Error::new(gst::ResourceError::Write, "x")),
            ErrorCode::Other
        );
    }

    /// A Windows session of the device `id`, asked to play, and what it reports.
    fn asked_to_play(id: &str, played: bool) -> (Session, mpsc::Receiver<SessionEvent>) {
        gst::init().expect("GStreamer");
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let context = ErrorContext {
            windows: true,
            ..ErrorContext::none()
        };
        let session = Session::new(
            ColorChoice::default(),
            1,
            Some(id.to_string()),
            context,
            Box::new(|_| {}),
            Box::new(move |event| {
                let _ = tx.lock().unwrap().send(event);
            }),
        );
        *session.shared.play_requested.lock().unwrap() = Some(Instant::now());
        session.shared.first_frame.store(played, Ordering::SeqCst);
        (session, rx)
    }

    fn device_fails(session: &Session) {
        let message = gst::message::Error::new(gst::StreamError::Failed, "Internal data stream error.");
        on_message(&session.shared, &message);
    }

    fn failure(rx: &mpsc::Receiver<SessionEvent>) -> Failure {
        match rx.recv_timeout(Duration::from_secs(20)).expect("an error") {
            SessionEvent::Error(failure) => failure,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_failure_tells_its_own_moment_and_whether_it_played() {
        for played in [true, false] {
            // Never reported removed: the whole wait, then the list, which does not have it.
            let (session, rx) = asked_to_play("never-removed", played);
            let before = Instant::now();
            device_fails(&session);
            let after = Instant::now();
            // A frame still on its way does not change what had come by the failure.
            session.shared.first_frame.store(true, Ordering::SeqCst);
            let failure = failure(&rx);
            assert!(before.elapsed() >= REMOVED_WITHIN);
            assert!(failure.at >= before && failure.at <= after, "not the report's moment");
            assert_eq!((failure.error, failure.played), (DeviceError::Gone, played));
        }
    }

    #[test]
    fn a_removal_before_or_during_the_wait_is_gone() {
        DEPARTED.removed("removed-before");
        let (session, rx) = asked_to_play("removed-before", true);
        device_fails(&session);
        assert_eq!(failure(&rx).error, DeviceError::Gone);

        let (session, rx) = asked_to_play("removed-during", true);
        device_fails(&session);
        DEPARTED.removed("removed-during");
        assert_eq!(failure(&rx).error, DeviceError::Gone);
    }

    #[test]
    fn a_reported_removal_wins_over_a_list_that_still_has_the_device() {
        DEPARTED.removed("still-listed-before");
        assert!(!still_listed(Some("still-listed-before"), true, |_| true));

        let removal = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            DEPARTED.removed("still-listed-during");
        });
        assert!(!still_listed(Some("still-listed-during"), true, |_| true));
        removal.join().unwrap();

        // With no removal reported, the list decides.
        assert!(still_listed(Some("still-listed"), true, |_| true));
        assert!(!still_listed(Some("not-listed"), false, |_| false));
        assert!(still_listed(None, true, |_| false));
    }

    #[test]
    fn a_close_during_the_wait_reports_nothing() {
        let (session, rx) = asked_to_play("closed", true);
        device_fails(&session);
        session.close();
        DEPARTED.removed("closed");
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    }
}
